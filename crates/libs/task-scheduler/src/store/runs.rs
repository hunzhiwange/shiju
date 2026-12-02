//! 实现 SQLite 运行记录的认领、心跳和完成流程，确保任务状态与依赖均允许执行。

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use vw_api_transport::common::TimestampMs;

use crate::domain::{AgentRunStatus, RunId, TaskId};
use crate::engine::dispatch::{effective_dispatch_workflow, task_lifecycle_allows_dispatch};
use crate::state_machine::{AgentTaskKind, AgentTaskStatus};

use super::tasks::{load_task_with_conn, load_workflow_with_conn};
use super::{
    AgentSchedulerStorageContext, AgentSchedulerStore, open_initialized_connection,
    open_locked_initialized_connection, postgres_provider, scope_params,
};

const RUN_COLUMNS: &str = "id, task_id, status, attempt, lease_acquired_at_ms, \
lease_expires_at_ms, started_at_ms, finished_at_ms, last_heartbeat_at_ms, error_message";

#[derive(Debug, Clone, PartialEq, Eq)]
/// 直接认领指定任务运行的请求；调用者负责提供租约边界。
pub struct ClaimTaskRunRequest {
    pub run_id: RunId,
    pub task_id: TaskId,
    pub lease_acquired_at_ms: TimestampMs,
    pub lease_expires_at_ms: Option<TimestampMs>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// 仅在任务仍就绪且依赖满足时认领运行的请求。
pub struct ClaimReadyTaskRunRequest {
    pub run_id: RunId,
    pub task_id: TaskId,
    pub lease_acquired_at_ms: TimestampMs,
    pub lease_expires_at_ms: Option<TimestampMs>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// 已持久化的运行、租约、心跳和终止结果快照。
pub struct StoredAgentRun {
    pub id: RunId,
    pub task_id: TaskId,
    pub status: AgentRunStatus,
    pub attempt: u32,
    pub lease_acquired_at_ms: Option<TimestampMs>,
    pub lease_expires_at_ms: Option<TimestampMs>,
    pub started_at_ms: Option<TimestampMs>,
    pub finished_at_ms: Option<TimestampMs>,
    pub last_heartbeat_at_ms: Option<TimestampMs>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// 运行收尾时允许写入的终止状态。
pub enum AgentRunFinishStatus {
    Succeeded,
    Failed,
    TimedOut,
    Cancelled,
}

impl AgentSchedulerStore {
    pub fn load_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        run_id: &RunId,
    ) -> Result<Option<StoredAgentRun>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.load_run(context, run_id);
        }
        let conn = open_initialized_connection(self, context)?;
        load_run_with_conn(&conn, context, run_id)
    }

    pub fn load_latest_run_for_task(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
    ) -> Result<Option<StoredAgentRun>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.load_latest_run_for_task(context, task_id);
        }
        let conn = open_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let mut stmt = conn.prepare(&format!(
            "SELECT {RUN_COLUMNS}
             FROM scheduler_runs
             WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND task_id = ?4
             ORDER BY attempt DESC,
                      COALESCE(finished_at_ms, last_heartbeat_at_ms, started_at_ms, lease_acquired_at_ms, 0) DESC,
                      id DESC
             LIMIT 1"
        ))?;
        stmt.query_row(params![platform_id, company_id, project_id, task_id.as_str()], map_run_row)
            .optional()
            .with_context(|| format!("load latest run for task: {}", task_id.as_str()))
    }

    /// 原子创建或认领运行；已有活动运行时拒绝重复认领。
    pub fn claim_task_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request: ClaimTaskRunRequest,
    ) -> Result<Option<StoredAgentRun>> {
        validate_claim_request(&request)?;
        if let Some(store) = postgres_provider(self, context)? {
            return store.claim_task_run(context, request);
        }

        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(task_status) = load_task_status(&tx, context, &request.task_id)? else {
            return Ok(None);
        };
        if !task_status_allows_run(task_status)
            || active_run_exists(&tx, context, &request.task_id)?
            || has_unsatisfied_dependencies(&tx, context, &request.task_id)?
        {
            return Ok(None);
        }


        let mut metadata = load_task_with_conn(&tx, context, &request.task_id)?.context("claimed task disappeared")?.metadata;
        metadata["task_board.active_run_id"] = serde_json::json!(request.run_id.as_str());
        tx.execute("UPDATE scheduler_tasks SET metadata_json = ?1 WHERE platform_id = ?2 AND company_id = ?3 AND project_id = ?4 AND id = ?5",
            params![serde_json::to_string(&metadata)?, platform_id, company_id, project_id, request.task_id.as_str()])?;
        let attempt = next_attempt(&tx, context, &request.task_id)?;
        tx.execute(
            "INSERT INTO scheduler_runs (
                 platform_id, company_id, project_id, id, task_id, status, attempt,
                 lease_acquired_at_ms, lease_expires_at_ms, started_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                platform_id,
                company_id,
                project_id,
                request.run_id.as_str(),
                request.task_id.as_str(),
                run_status_key(AgentRunStatus::Leased),
                i64::from(attempt),
                request.lease_acquired_at_ms.0,
                request.lease_expires_at_ms.map(|value| value.0),
                request.lease_acquired_at_ms.0,
            ],
        )?;

        let stored = load_run_with_conn(&tx, context, &request.run_id)?
            .with_context(|| format!("run disappeared after claim: {}", request.run_id.as_str()))?;
        tx.commit()?;
        Ok(Some(stored))
    }

    /// 在同一事务内复核任务状态、依赖和活动运行后完成认领。
    pub fn claim_ready_task_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request: ClaimReadyTaskRunRequest,
    ) -> Result<Option<StoredAgentRun>> {
        self.claim_ready_task_run_with_limit(context, request, None)
    }

    pub fn claim_ready_task_run_with_limit(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request: ClaimReadyTaskRunRequest,
        max_concurrent: Option<usize>,
    ) -> Result<Option<StoredAgentRun>> {
        validate_ready_claim_request(&request)?;
        if let Some(store) = postgres_provider(self, context)? {
            return store.claim_ready_task_run(context, request, max_concurrent);
        }

        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(limit) = max_concurrent {
            let active: i64 = tx.query_row(
                &format!("{FINITE_EXECUTION_SLOT_COUNT_SQL} AND t.platform_id = ?1
                         AND t.company_id = ?2 AND t.project_id = ?3"),
                params![platform_id, company_id, project_id],
                |row| row.get(0),
            )?;
            if active as usize >= limit {
                return Ok(None);
            }
        }
        let Some(task) = load_task_with_conn(&tx, context, &request.task_id)? else {
            return Ok(None);
        };
        if task.kind != AgentTaskKind::Finite
            || task.status != AgentTaskStatus::Queued
            || active_run_exists(&tx, context, &request.task_id)?
            || has_unsatisfied_dependencies(&tx, context, &request.task_id)?
        {
            return Ok(None);
        }
        let workflow = effective_dispatch_workflow(load_workflow_with_conn(&tx, &scope)?)?;
        if !task_lifecycle_allows_dispatch(context, &task, &workflow)
        {
            return Ok(None);
        }

        let next_scheduled_at = if crate::scheduler::one_shot::scheduled_at(&task).is_some() {
            None
        } else {
            task.next_scheduled_at.as_deref()
        };
        let assigned = tx.execute(
            "UPDATE scheduler_tasks
             SET status = ?1, updated_at_ms = ?2, next_scheduled_at = ?3
             WHERE platform_id = ?4 AND company_id = ?5 AND project_id = ?6 AND id = ?7
               AND kind = 'finite' AND status = 'queued'",
            params![
                AgentTaskStatus::Assigned.as_str(),
                request.lease_acquired_at_ms.0,
                next_scheduled_at,
                platform_id,
                company_id,
                project_id,
                request.task_id.as_str(),
            ],
        )?;
        if assigned != 1 {
            return Ok(None);
        }

        let mut metadata = task.metadata.clone();
        metadata["task_board.active_run_id"] = serde_json::json!(request.run_id.as_str());
        tx.execute("UPDATE scheduler_tasks SET metadata_json = ?1 WHERE platform_id = ?2 AND company_id = ?3 AND project_id = ?4 AND id = ?5",
            params![serde_json::to_string(&metadata)?, platform_id, company_id, project_id, request.task_id.as_str()])?;
        let attempt = next_attempt(&tx, context, &request.task_id)?;
        tx.execute(
            "INSERT INTO scheduler_runs (
                 platform_id, company_id, project_id, id, task_id, status, attempt,
                 lease_acquired_at_ms, lease_expires_at_ms, started_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                platform_id,
                company_id,
                project_id,
                request.run_id.as_str(),
                request.task_id.as_str(),
                run_status_key(AgentRunStatus::Leased),
                i64::from(attempt),
                request.lease_acquired_at_ms.0,
                request.lease_expires_at_ms.map(|value| value.0),
                request.lease_acquired_at_ms.0,
            ],
        )?;

        let stored = load_run_with_conn(&tx, context, &request.run_id)?.with_context(|| {
            format!("run disappeared after ready claim: {}", request.run_id.as_str())
        })?;
        tx.commit()?;
        Ok(Some(stored))
    }

    /// 续写运行心跳并按需延长租约；终止运行不能再续租。
    pub fn heartbeat_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        run_id: &RunId,
        heartbeat_at_ms: TimestampMs,
        lease_expires_at_ms: TimestampMs,
    ) -> Result<Option<StoredAgentRun>> {
        if lease_expires_at_ms < heartbeat_at_ms {
            bail!("run lease expiry must not be before heartbeat time");
        }
        if let Some(store) = postgres_provider(self, context)? {
            return store.heartbeat_run(context, run_id, heartbeat_at_ms, lease_expires_at_ms);
        }

        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let updated = tx.execute(
            "UPDATE scheduler_runs
             SET status = ?1,
                 lease_expires_at_ms = ?2,
                 last_heartbeat_at_ms = ?3
             WHERE platform_id = ?4 AND company_id = ?5 AND project_id = ?6 AND id = ?7
               AND finished_at_ms IS NULL
               AND status IN ('leased', 'running')",
            params![
                run_status_key(AgentRunStatus::Running),
                lease_expires_at_ms.0,
                heartbeat_at_ms.0,
                platform_id,
                company_id,
                project_id,
                run_id.as_str(),
            ],
        )?;
        if updated == 0 {
            return Ok(None);
        }

        let stored = load_run_with_conn(&tx, context, run_id)?
            .with_context(|| format!("run disappeared after heartbeat: {}", run_id.as_str()))?;
        tx.commit()?;
        Ok(Some(stored))
    }

    /// 将活动运行收敛为终止状态，并记录完成时间或错误信息。
    pub fn finish_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        run_id: &RunId,
        status: AgentRunFinishStatus,
        finished_at_ms: TimestampMs,
        error_message: Option<String>,
    ) -> Result<Option<StoredAgentRun>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.finish_run(context, run_id, status, finished_at_ms, error_message);
        }
        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let updated = tx.execute(
            "UPDATE scheduler_runs
             SET status = ?1,
                 finished_at_ms = ?2,
                 error_message = ?3
             WHERE platform_id = ?4 AND company_id = ?5 AND project_id = ?6 AND id = ?7
               AND finished_at_ms IS NULL
               AND status IN ('leased', 'running')",
            params![
                finish_status_key(status),
                finished_at_ms.0,
                error_message,
                platform_id,
                company_id,
                project_id,
                run_id.as_str(),
            ],
        )?;
        if updated == 0 {
            return Ok(None);
        }

        let stored = load_run_with_conn(&tx, context, run_id)?
            .with_context(|| format!("run disappeared after finish: {}", run_id.as_str()))?;
        tx.commit()?;
        Ok(Some(stored))
    }

    /// 列出租约或心跳早于截止时间的未终止运行，供恢复引擎处理。
    pub fn list_stale_runs(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        now_ms: TimestampMs,
    ) -> Result<Vec<StoredAgentRun>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.list_stale_runs(context, now_ms);
        }
        let conn = open_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let mut stmt = conn.prepare(&format!(
            "SELECT {RUN_COLUMNS}
             FROM scheduler_runs
             WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3
               AND finished_at_ms IS NULL
               AND status IN ('leased', 'running')
               AND lease_expires_at_ms IS NOT NULL
               AND lease_expires_at_ms <= ?4
             ORDER BY lease_expires_at_ms, id"
        ))?;
        let rows =
            stmt.query_map(params![platform_id, company_id, project_id, now_ms.0], map_run_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().context("list stale agent runs")
    }
}

fn validate_claim_request(request: &ClaimTaskRunRequest) -> Result<()> {
    validate_lease_times(request.lease_acquired_at_ms, request.lease_expires_at_ms)
}

fn validate_ready_claim_request(request: &ClaimReadyTaskRunRequest) -> Result<()> {
    validate_lease_times(request.lease_acquired_at_ms, request.lease_expires_at_ms)
}

fn validate_lease_times(
    lease_acquired_at_ms: TimestampMs,
    lease_expires_at_ms: Option<TimestampMs>,
) -> Result<()> {
    if let Some(lease_expires_at_ms) = lease_expires_at_ms
        && lease_expires_at_ms < lease_acquired_at_ms
    {
        bail!("run lease expiry must not be before lease acquisition time");
    }
    Ok(())
}

fn load_task_status(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    task_id: &TaskId,
) -> Result<Option<AgentTaskStatus>> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    let status_key = conn
        .query_row(
            "SELECT status FROM scheduler_tasks
             WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND id = ?4",
            params![platform_id, company_id, project_id, task_id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .with_context(|| format!("load task status for run claim: {}", task_id.as_str()))?;
    status_key
        .map(|status| AgentTaskStatus::parse(&status))
        .transpose()
        .with_context(|| format!("parse task status for run claim: {}", task_id.as_str()))
}

// Keep the slot occupied until both the execution state and its lease have ended.
pub(super) const FINITE_EXECUTION_SLOT_COUNT_SQL: &str =
    "SELECT COUNT(*) FROM scheduler_tasks t
     WHERE t.kind = 'finite' AND (
         t.status IN ('assigned', 'dispatched', 'acknowledged', 'active', 'running')
         OR EXISTS (
             SELECT 1 FROM scheduler_runs r
             WHERE r.platform_id = t.platform_id AND r.company_id = t.company_id
               AND r.project_id = t.project_id AND r.task_id = t.id
               AND r.finished_at_ms IS NULL AND r.status IN ('leased', 'running')
         )
     )";

pub(crate) fn task_status_allows_run(status: AgentTaskStatus) -> bool {
    matches!(
        status,
        AgentTaskStatus::Assigned
            | AgentTaskStatus::Dispatched
            | AgentTaskStatus::Acknowledged
            | AgentTaskStatus::Active
            | AgentTaskStatus::Running
    )
}

fn active_run_exists(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    task_id: &TaskId,
) -> Result<bool> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    let count: i64 = conn.query_row(
        "SELECT COUNT(*)
         FROM scheduler_runs
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND task_id = ?4
           AND finished_at_ms IS NULL
           AND status IN ('leased', 'running')",
        params![platform_id, company_id, project_id, task_id.as_str()],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn has_unsatisfied_dependencies(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    task_id: &TaskId,
) -> Result<bool> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    let count: i64 = conn.query_row(
        "SELECT COUNT(*)
         FROM scheduler_task_dependencies AS dependency
         LEFT JOIN scheduler_tasks AS predecessor
           ON predecessor.platform_id = dependency.platform_id
          AND predecessor.company_id = dependency.company_id
          AND predecessor.project_id = dependency.project_id
          AND predecessor.id = dependency.predecessor_task_id
         WHERE dependency.platform_id = ?1
           AND dependency.company_id = ?2
           AND dependency.project_id = ?3
           AND dependency.successor_task_id = ?4
           AND (predecessor.id IS NULL OR predecessor.status <> 'completed')",
        params![platform_id, company_id, project_id, task_id.as_str()],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn next_attempt(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    task_id: &TaskId,
) -> Result<u32> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    let attempt: i64 = conn.query_row(
        "SELECT COALESCE(MAX(attempt), 0) + 1 FROM scheduler_runs
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND task_id = ?4",
        params![platform_id, company_id, project_id, task_id.as_str()],
        |row| row.get(0),
    )?;
    u32::try_from(attempt).with_context(|| {
        format!("run attempt out of range for task {}: {attempt}", task_id.as_str())
    })
}

fn load_run_with_conn(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    run_id: &RunId,
) -> Result<Option<StoredAgentRun>> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    let mut stmt = conn.prepare(&format!(
        "SELECT {RUN_COLUMNS} FROM scheduler_runs
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND id = ?4"
    ))?;
    stmt.query_row(params![platform_id, company_id, project_id, run_id.as_str()], map_run_row)
        .optional()
        .with_context(|| format!("load agent run: {}", run_id.as_str()))
}

fn map_run_row(row: &Row<'_>) -> rusqlite::Result<StoredAgentRun> {
    let status_key: String = row.get(2)?;
    let attempt: i64 = row.get(3)?;

    Ok(StoredAgentRun {
        id: parse_run_id(row.get(0)?)?,
        task_id: parse_task_id(row.get(1)?)?,
        status: parse_run_status(&status_key).map_err(|error| conversion_error(2, error))?,
        attempt: i64_to_u32(attempt, 3)?,
        lease_acquired_at_ms: row.get::<_, Option<i64>>(4)?.map(TimestampMs),
        lease_expires_at_ms: row.get::<_, Option<i64>>(5)?.map(TimestampMs),
        started_at_ms: row.get::<_, Option<i64>>(6)?.map(TimestampMs),
        finished_at_ms: row.get::<_, Option<i64>>(7)?.map(TimestampMs),
        last_heartbeat_at_ms: row.get::<_, Option<i64>>(8)?.map(TimestampMs),
        error_message: row.get(9)?,
    })
}

fn parse_run_id(value: String) -> rusqlite::Result<RunId> {
    RunId::new(value).map_err(|error| conversion_error(0, error))
}

fn parse_task_id(value: String) -> rusqlite::Result<TaskId> {
    TaskId::new(value).map_err(|error| conversion_error(1, error))
}

fn i64_to_u32(value: i64, column: usize) -> rusqlite::Result<u32> {
    u32::try_from(value)
        .map_err(|_| conversion_error(column, anyhow!("run attempt out of range: {value}")))
}

pub(super) fn run_status_key(status: AgentRunStatus) -> &'static str {
    match status {
        AgentRunStatus::Pending => "pending",
        AgentRunStatus::Leased => "leased",
        AgentRunStatus::Running => "running",
        AgentRunStatus::Succeeded => "succeeded",
        AgentRunStatus::Failed => "failed",
        AgentRunStatus::Cancelled => "cancelled",
        AgentRunStatus::TimedOut => "timed_out",
        AgentRunStatus::Stale => "stale",
    }
}

pub(super) fn parse_run_status(value: &str) -> Result<AgentRunStatus> {
    match value {
        "pending" => Ok(AgentRunStatus::Pending),
        "leased" => Ok(AgentRunStatus::Leased),
        "running" => Ok(AgentRunStatus::Running),
        "succeeded" => Ok(AgentRunStatus::Succeeded),
        "failed" => Ok(AgentRunStatus::Failed),
        "cancelled" => Ok(AgentRunStatus::Cancelled),
        "timed_out" => Ok(AgentRunStatus::TimedOut),
        "stale" => Ok(AgentRunStatus::Stale),
        other => bail!("unsupported agent run status: {other}"),
    }
}

pub(super) fn finish_status_key(status: AgentRunFinishStatus) -> &'static str {
    match status {
        AgentRunFinishStatus::Succeeded => run_status_key(AgentRunStatus::Succeeded),
        AgentRunFinishStatus::Failed => run_status_key(AgentRunStatus::Failed),
        AgentRunFinishStatus::TimedOut => run_status_key(AgentRunStatus::TimedOut),
        AgentRunFinishStatus::Cancelled => run_status_key(AgentRunStatus::Cancelled),
    }
}

fn conversion_error(column: usize, error: anyhow::Error) -> rusqlite::Error {
    let error = std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string());
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
}
