//! 实现 PostgreSQL 运行记录的原子认领、心跳与收尾，并检查任务依赖和活动租约。
//! 认领先锁定项目，再锁定任务，串行复核编排、工作流与依赖。

use ::postgres::{GenericClient, Row};
use anyhow::{Context, Result};
use vw_api_agent_scheduler::AgentSchedulerScope;
use vw_api_transport::common::TimestampMs;

use super::PostgresAgentSchedulerStore;
use super::tasks::{load_task_for_update, load_workflow_with_client};
use crate::domain::{AgentRunStatus, RunId, TaskId};
use crate::engine::dispatch::{effective_dispatch_workflow, task_lifecycle_allows_dispatch};
use crate::state_machine::{AgentTaskKind, AgentTaskStatus};
use crate::store::AgentSchedulerStorageContext;
use crate::store::runs::{
    AgentRunFinishStatus, ClaimReadyTaskRunRequest, ClaimTaskRunRequest,
    FINITE_EXECUTION_SLOT_COUNT_SQL, StoredAgentRun,
    finish_status_key, parse_run_status, run_status_key, task_status_allows_run,
};

const RUN_COLUMNS: &str = "id, task_id, status, attempt, lease_acquired_at_ms, \
lease_expires_at_ms, started_at_ms, finished_at_ms, last_heartbeat_at_ms, error_message";

impl PostgresAgentSchedulerStore {
    pub(in crate::store) fn load_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        run_id: &RunId,
    ) -> Result<Option<StoredAgentRun>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            load_run_with_client(&mut *self.database.connect_postgres()?, &scope, run_id)
        })
    }

    pub(in crate::store) fn load_latest_run_for_task(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
    ) -> Result<Option<StoredAgentRun>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            self.database
                .connect_postgres()?
                .query_opt(
                    &format!(
                        "SELECT {RUN_COLUMNS} FROM scheduler_runs
                     WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
                       AND task_id = $4
                     ORDER BY attempt DESC,
                              COALESCE(finished_at_ms, last_heartbeat_at_ms, started_at_ms,
                                       lease_acquired_at_ms, 0) DESC,
                              id DESC
                     LIMIT 1"
                    ),
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &task_id.as_str(),
                    ],
                )
                .with_context(|| {
                    format!("load latest scoped PostgreSQL run for task: {}", task_id.as_str())
                })?
                .as_ref()
                .map(map_run_row)
                .transpose()
        })
    }

    pub(in crate::store) fn claim_task_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request: ClaimTaskRunRequest,
    ) -> Result<Option<StoredAgentRun>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction = connection.transaction().context("begin PostgreSQL run claim")?;
            super::lock_project_for_task_update(&mut transaction, &scope)?;
            let task_status = transaction
                .query_opt(
                    "SELECT status, metadata_json FROM scheduler_tasks
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND id = $4
                 FOR UPDATE SKIP LOCKED",
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &request.task_id.as_str(),
                    ],
                )
                .with_context(|| {
                    format!("lock PostgreSQL task for run claim: {}", request.task_id.as_str())
                })?;
            let Some(task_status) = task_status else {
                return Ok(None);
            };
            let status_key: String =
                task_status.try_get(0).context("read PostgreSQL task status")?;
            let status = AgentTaskStatus::parse(&status_key)
                .context("parse PostgreSQL task claim status")?;
            if !task_status_allows_run(status) {
                return Ok(None);
            }

            let active_runs: i64 = transaction
                .query_one(
                    "SELECT COUNT(*) FROM scheduler_runs
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND task_id = $4
                   AND finished_at_ms IS NULL AND status IN ('leased', 'running')",
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &request.task_id.as_str(),
                    ],
                )
                .context("inspect active PostgreSQL task runs")?
                .try_get(0)?;
            if active_runs > 0 {
                return Ok(None);
            }

            if has_unsatisfied_dependencies(&mut transaction, &scope, &request.task_id)? {
                return Ok(None);
            }

            let mut metadata: serde_json::Value = serde_json::from_str(&task_status.try_get::<_, String>(1)?)?;
            if crate::store::tasks::bool_metadata_field(&metadata, "task_board.archived")
                || crate::store::phases::postgres_phase_blocked(&mut transaction, &scope, &metadata)?
            {
                return Ok(None);
            }
            metadata["task_board.active_run_id"] = serde_json::json!(request.run_id.as_str());
            transaction.execute("UPDATE scheduler_tasks SET metadata_json = $1 WHERE platform_id = $2 AND company_id = $3 AND project_id = $4 AND id = $5",
                &[&serde_json::to_string(&metadata)?, &project.platform_id().as_ref(), &project.company_id().as_ref(),
                  &project.project_id().as_ref(), &request.task_id.as_str()])?;
            let attempt: i64 = transaction
                .query_one(
                    "SELECT COALESCE(MAX(attempt), 0) + 1 FROM scheduler_runs
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND task_id = $4",
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &request.task_id.as_str(),
                    ],
                )
                .context("select next PostgreSQL run attempt")?
                .try_get(0)?;
            u32::try_from(attempt).with_context(|| {
                format!("run attempt out of range for task {}: {attempt}", request.task_id.as_str())
            })?;

            transaction
                .execute(
                    "INSERT INTO scheduler_runs (
                     platform_id, company_id, project_id, id, task_id, status, attempt,
                     lease_acquired_at_ms, lease_expires_at_ms, started_at_ms
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &request.run_id.as_str(),
                        &request.task_id.as_str(),
                        &run_status_key(AgentRunStatus::Leased),
                        &attempt,
                        &request.lease_acquired_at_ms.0,
                        &request.lease_expires_at_ms.map(|value| value.0),
                        &request.lease_acquired_at_ms.0,
                    ],
                )
                .with_context(|| {
                    format!("insert scoped PostgreSQL run claim: {}", request.run_id.as_str())
                })?;
            let stored = load_run_with_client(&mut transaction, &scope, &request.run_id)?
                .with_context(|| {
                    format!("PostgreSQL run disappeared after claim: {}", request.run_id.as_str())
                })?;
            transaction.commit().context("commit PostgreSQL run claim")?;
            Ok(Some(stored))
        })
    }

    pub(in crate::store) fn claim_ready_task_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request: ClaimReadyTaskRunRequest,
        max_concurrent: Option<usize>,
    ) -> Result<Option<StoredAgentRun>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL ready task run claim")?;
            super::lock_project_for_task_update(&mut transaction, &scope)?;
            if let Some(limit) = max_concurrent {
                let active: i64 = transaction.query_one(
                    &format!("{FINITE_EXECUTION_SLOT_COUNT_SQL} AND t.platform_id = $1
                              AND t.company_id = $2 AND t.project_id = $3"),
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                    ],
                )?.try_get(0)?;
                if active as usize >= limit {
                    return Ok(None);
                }
            }
            let Some(task) = load_task_for_update(&mut transaction, &scope, &request.task_id)? else {
                return Ok(None);
            };
            if task.kind != AgentTaskKind::Finite
                || task.status != AgentTaskStatus::Queued
                || active_run_exists(&mut transaction, &scope, &request.task_id)?
                || has_unsatisfied_dependencies(&mut transaction, &scope, &request.task_id)?
            {
                return Ok(None);
            }
            if crate::store::phases::postgres_phase_blocked(&mut transaction, &scope, &task.metadata)? {
                return Ok(None);
            }
            let workflow =
                effective_dispatch_workflow(load_workflow_with_client(&mut transaction, &scope)?)?;
            if !task_lifecycle_allows_dispatch(context, &task, &workflow)
            {
                return Ok(None);
            }

            let next_scheduled_at = if crate::scheduler::one_shot::scheduled_at(&task).is_some() {
                None
            } else {
                task.next_scheduled_at.as_deref()
            };
            let assigned = transaction
                .execute(
                    "UPDATE scheduler_tasks
                     SET status = $1, updated_at_ms = $2, next_scheduled_at = $3
                     WHERE platform_id = $4 AND company_id = $5 AND project_id = $6 AND id = $7
                       AND kind = 'finite' AND status = 'queued'",
                    &[
                        &AgentTaskStatus::Assigned.as_str(),
                        &request.lease_acquired_at_ms.0,
                        &next_scheduled_at,
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &request.task_id.as_str(),
                    ],
                )
                .context("assign PostgreSQL ready task before run claim")?;
            if assigned != 1 {
                return Ok(None);
            }

            let mut metadata = task.metadata.clone();
            metadata["task_board.active_run_id"] = serde_json::json!(request.run_id.as_str());
            transaction.execute("UPDATE scheduler_tasks SET metadata_json = $1 WHERE platform_id = $2 AND company_id = $3 AND project_id = $4 AND id = $5",
                &[&serde_json::to_string(&metadata)?, &project.platform_id().as_ref(), &project.company_id().as_ref(),
                  &project.project_id().as_ref(), &request.task_id.as_str()])?;
            let attempt: i64 = transaction
                .query_one(
                    "SELECT COALESCE(MAX(attempt), 0) + 1 FROM scheduler_runs
                     WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND task_id = $4",
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &request.task_id.as_str(),
                    ],
                )
                .context("select next PostgreSQL ready claim run attempt")?
                .try_get(0)?;
            u32::try_from(attempt).with_context(|| {
                format!(
                    "run attempt out of range for ready task {}: {attempt}",
                    request.task_id.as_str()
                )
            })?;
            transaction
                .execute(
                    "INSERT INTO scheduler_runs (
                         platform_id, company_id, project_id, id, task_id, status, attempt,
                         lease_acquired_at_ms, lease_expires_at_ms, started_at_ms
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &request.run_id.as_str(),
                        &request.task_id.as_str(),
                        &run_status_key(AgentRunStatus::Leased),
                        &attempt,
                        &request.lease_acquired_at_ms.0,
                        &request.lease_expires_at_ms.map(|value| value.0),
                        &request.lease_acquired_at_ms.0,
                    ],
                )
                .with_context(|| {
                    format!("insert scoped PostgreSQL ready run claim: {}", request.run_id.as_str())
                })?;
            let stored = load_run_with_client(&mut transaction, &scope, &request.run_id)?
                .with_context(|| {
                    format!(
                        "PostgreSQL run disappeared after ready claim: {}",
                        request.run_id.as_str()
                    )
                })?;
            transaction.commit().context("commit PostgreSQL ready task run claim")?;
            Ok(Some(stored))
        })
    }

    pub(in crate::store) fn heartbeat_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        run_id: &RunId,
        heartbeat_at_ms: TimestampMs,
        lease_expires_at_ms: TimestampMs,
    ) -> Result<Option<StoredAgentRun>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL run heartbeat")?;
            let changed = transaction
                .execute(
                    "UPDATE scheduler_runs
                 SET status = $1, lease_expires_at_ms = $2, last_heartbeat_at_ms = $3
                 WHERE platform_id = $4 AND company_id = $5 AND project_id = $6 AND id = $7
                   AND finished_at_ms IS NULL AND status IN ('leased', 'running')",
                    &[
                        &run_status_key(AgentRunStatus::Running),
                        &lease_expires_at_ms.0,
                        &heartbeat_at_ms.0,
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &run_id.as_str(),
                    ],
                )
                .context("heartbeat scoped PostgreSQL run")?;
            match changed {
                0 => return Ok(None),
                1 => {}
                _ => anyhow::bail!(
                    "PostgreSQL run heartbeat affected {changed} rows: {}",
                    run_id.as_str()
                ),
            }
            let stored =
                load_run_with_client(&mut transaction, &scope, run_id)?.with_context(|| {
                    format!("PostgreSQL run disappeared after heartbeat: {}", run_id.as_str())
                })?;
            transaction.commit().context("commit PostgreSQL run heartbeat")?;
            Ok(Some(stored))
        })
    }

    pub(in crate::store) fn finish_run(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        run_id: &RunId,
        status: AgentRunFinishStatus,
        finished_at_ms: TimestampMs,
        error_message: Option<String>,
    ) -> Result<Option<StoredAgentRun>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            let mut connection = self.database.connect_postgres()?;
            let mut transaction =
                connection.transaction().context("begin PostgreSQL run finish")?;
            let changed = transaction
                .execute(
                    "UPDATE scheduler_runs
                 SET status = $1, finished_at_ms = $2, error_message = $3
                 WHERE platform_id = $4 AND company_id = $5 AND project_id = $6 AND id = $7
                   AND finished_at_ms IS NULL AND status IN ('leased', 'running')",
                    &[
                        &finish_status_key(status),
                        &finished_at_ms.0,
                        &error_message,
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &run_id.as_str(),
                    ],
                )
                .context("finish scoped PostgreSQL run")?;
            match changed {
                0 => return Ok(None),
                1 => {}
                _ => anyhow::bail!(
                    "PostgreSQL run finish affected {changed} rows: {}",
                    run_id.as_str()
                ),
            }
            let stored =
                load_run_with_client(&mut transaction, &scope, run_id)?.with_context(|| {
                    format!("PostgreSQL run disappeared after finish: {}", run_id.as_str())
                })?;
            transaction.commit().context("commit PostgreSQL run finish")?;
            Ok(Some(stored))
        })
    }

    pub(in crate::store) fn list_stale_runs(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        now_ms: TimestampMs,
    ) -> Result<Vec<StoredAgentRun>> {
        agent_database::run_sync_database(|| {
            let scope = context.storage_scope()?;
            let project = scope.project_scope();
            self.database
                .connect_postgres()?
                .query(
                    &format!(
                        "SELECT {RUN_COLUMNS} FROM scheduler_runs
                     WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
                       AND finished_at_ms IS NULL AND status IN ('leased', 'running')
                       AND lease_expires_at_ms IS NOT NULL AND lease_expires_at_ms <= $4
                     ORDER BY lease_expires_at_ms, id"
                    ),
                    &[
                        &project.platform_id().as_ref(),
                        &project.company_id().as_ref(),
                        &project.project_id().as_ref(),
                        &now_ms.0,
                    ],
                )
                .context("list scoped stale PostgreSQL runs")?
                .iter()
                .map(map_run_row)
                .collect()
        })
    }
}

fn active_run_exists(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    task_id: &TaskId,
) -> Result<bool> {
    let project = scope.project_scope();
    let count: i64 = client
        .query_one(
            "SELECT COUNT(*) FROM scheduler_runs
             WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND task_id = $4
               AND finished_at_ms IS NULL AND status IN ('leased', 'running')",
            &[
                &project.platform_id().as_ref(),
                &project.company_id().as_ref(),
                &project.project_id().as_ref(),
                &task_id.as_str(),
            ],
        )
        .context("inspect active PostgreSQL task runs for ready claim")?
        .try_get(0)?;
    Ok(count > 0)
}

fn has_unsatisfied_dependencies(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    task_id: &TaskId,
) -> Result<bool> {
    let project = scope.project_scope();
    let count: i64 = client
        .query_one(
            "SELECT COUNT(*)
             FROM scheduler_task_dependencies AS dependency
             LEFT JOIN scheduler_tasks AS predecessor
               ON predecessor.platform_id = dependency.platform_id
              AND predecessor.company_id = dependency.company_id
              AND predecessor.project_id = dependency.project_id
              AND predecessor.id = dependency.predecessor_task_id
             WHERE dependency.platform_id = $1
               AND dependency.company_id = $2
               AND dependency.project_id = $3
               AND dependency.successor_task_id = $4
               AND (predecessor.id IS NULL OR predecessor.status <> 'completed')",
            &[
                &project.platform_id().as_ref(),
                &project.company_id().as_ref(),
                &project.project_id().as_ref(),
                &task_id.as_str(),
            ],
        )
        .context("inspect PostgreSQL ready task dependencies")?
        .try_get(0)?;
    Ok(count > 0)
}

fn load_run_with_client(
    client: &mut impl GenericClient,
    scope: &AgentSchedulerScope,
    run_id: &RunId,
) -> Result<Option<StoredAgentRun>> {
    let project = scope.project_scope();
    client
        .query_opt(
            &format!(
                "SELECT {RUN_COLUMNS} FROM scheduler_runs
                 WHERE platform_id = $1 AND company_id = $2 AND project_id = $3 AND id = $4"
            ),
            &[
                &project.platform_id().as_ref(),
                &project.company_id().as_ref(),
                &project.project_id().as_ref(),
                &run_id.as_str(),
            ],
        )
        .with_context(|| format!("load scoped PostgreSQL agent run: {}", run_id.as_str()))?
        .as_ref()
        .map(map_run_row)
        .transpose()
}

fn map_run_row(row: &Row) -> Result<StoredAgentRun> {
    let run_id: String = row.try_get(0).context("read PostgreSQL run id")?;
    let task_id: String = row.try_get(1).context("read PostgreSQL run task id")?;
    let status_key: String = row.try_get(2).context("read PostgreSQL run status")?;
    let attempt: i64 = row.try_get(3).context("read PostgreSQL run attempt")?;
    Ok(StoredAgentRun {
        id: RunId::new(run_id).context("parse PostgreSQL run id")?,
        task_id: TaskId::new(task_id).context("parse PostgreSQL run task id")?,
        status: parse_run_status(&status_key).context("parse PostgreSQL run status")?,
        attempt: u32::try_from(attempt)
            .with_context(|| format!("PostgreSQL run attempt out of range: {attempt}"))?,
        lease_acquired_at_ms: row.try_get::<_, Option<i64>>(4)?.map(TimestampMs),
        lease_expires_at_ms: row.try_get::<_, Option<i64>>(5)?.map(TimestampMs),
        started_at_ms: row.try_get::<_, Option<i64>>(6)?.map(TimestampMs),
        finished_at_ms: row.try_get::<_, Option<i64>>(7)?.map(TimestampMs),
        last_heartbeat_at_ms: row.try_get::<_, Option<i64>>(8)?.map(TimestampMs),
        error_message: row.try_get(9)?,
    })
}
