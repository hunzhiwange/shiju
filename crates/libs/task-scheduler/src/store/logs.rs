//! 实现 SQLite 任务日志和运行工作区上下文的追加、读取与关联一致性检查。

use anyhow::{Context, Result, bail};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use vw_api_agent_scheduler::{
    AgentSchedulerScope, AgentSchedulerTaskChangeField as Field,
    AgentSchedulerTaskChangeValue as Value, AgentSchedulerTaskDetailActivity as Activity,
    AgentSchedulerTaskFieldChangeDto as Change, AgentSchedulerTaskFieldChangesDto,
    AgentSchedulerTaskTitleChangeDto,
};
use vw_api_transport::common::TimestampMs;

use crate::domain::{RunId, TaskId};
use crate::state_machine::AgentTaskStatus;
use crate::task_board::{detail::parent_task_id, task_board_status_key, task_is_archived};

use super::tasks::StoredAgentTask;
use super::{
    AgentSchedulerStorageContext, AgentSchedulerStore, open_initialized_connection,
    open_locked_initialized_connection, postgres_provider, scope_params,
};

pub(super) const LOG_COLUMNS: &str = "task_id, run_id, seq_no, timestamp_ms, status_from, status_to, \
status_from_key, status_to_key, message, title_change_json, field_changes_json";
const WORKSPACE_COLUMNS: &str = "task_id, run_id, slot_id, path, branch, recorded_at_ms";
pub(super) const STATUS_HISTORY_COLUMNS: &str = "task_id, timestamp_ms, +    COALESCE(status_from_key, status_from), status_from";
pub(super) const STATUS_HISTORY_PREDICATE: &str = "
    AND COALESCE(status_from_key, status_from) <> COALESCE(status_to_key, status_to)
    ORDER BY timestamp_ms, seq_no";

pub struct StoredTaskStatusChange {
    pub task_id: String,
    pub timestamp_ms: TimestampMs,
    pub from_status_key: String,
    pub from_runtime_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// 追加任务日志所需的运行关联和可选状态变化。
pub struct AppendAgentTaskLogRequest {
    pub task_id: TaskId,
    pub run_id: Option<RunId>,
    pub timestamp_ms: TimestampMs,
    pub from_status: Option<AgentTaskStatus>,
    pub to_status: Option<AgentTaskStatus>,
    pub from_status_key: Option<String>,
    pub to_status_key: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// 带任务内单调序号的已持久化日志行。
pub struct StoredAgentTaskLog {
    pub task_id: TaskId,
    pub run_id: Option<RunId>,
    pub seq_no: i64,
    pub timestamp_ms: TimestampMs,
    pub from_status: Option<AgentTaskStatus>,
    pub to_status: Option<AgentTaskStatus>,
    pub from_status_key: Option<String>,
    pub to_status_key: Option<String>,
    pub message: String,
    pub title_change: Option<AgentSchedulerTaskTitleChangeDto>,
    pub field_changes: Option<AgentSchedulerTaskFieldChangesDto>,
}

pub(super) fn task_field_changes_log(
    current: &StoredAgentTask,
    updated: &StoredAgentTask,
    scope: &AgentSchedulerScope,
    load_directory: impl FnMut(&str) -> Result<Option<String>>,
) -> Result<Option<TaskFieldChangesLog>> {
    let changes = super::tasks::field_changes::task_field_changes(current, updated, load_directory)?;
    Ok((!changes.is_empty()).then(|| {
        (
            task_change_log(updated.id.clone(), updated.updated_at_ms, "Task fields changed"),
            AgentSchedulerTaskFieldChangesDto {
                author: scope.project_scope().user_id().as_ref().to_owned(),
                changes,
                activity: None,
            },
        )
    }))
}

pub(crate) type TaskFieldChangesLog = (AppendAgentTaskLogRequest, AgentSchedulerTaskFieldChangesDto);

pub(crate) fn task_detail_activity_log(
    author: &str,
    task_id: TaskId,
    timestamp_ms: TimestampMs,
    activity: Activity,
) -> TaskFieldChangesLog {
    (
        task_change_log(task_id, timestamp_ms, "Task detail changed"),
        AgentSchedulerTaskFieldChangesDto {
            author: author.to_owned(),
            changes: Vec::new(),
            activity: Some(activity),
        },
    )
}

pub(super) fn subtask_relation_logs(
    scope: &AgentSchedulerScope,
    child_id: &TaskId,
    previous_parent: Option<&str>,
    next_parent: Option<&str>,
    now: TimestampMs,
) -> Result<Vec<TaskFieldChangesLog>> {
    if previous_parent == next_parent {
        return Ok(Vec::new());
    }
    [(previous_parent, false), (next_parent, true)]
        .into_iter()
        .filter_map(|(parent, added)| parent.map(|parent| (parent, added)))
        .map(|(parent, added)| {
            let task_id = child_id.as_str().to_owned();
            let activity = if added {
                Activity::SubtaskAdded { task_id }
            } else {
                Activity::SubtaskRemoved { task_id }
            };
            Ok(task_detail_activity_log(
                scope.project_scope().user_id().as_ref(), TaskId::new(parent)?, now, activity,
            ))
        })
        .collect()
}

pub(super) fn subtask_update_logs(
    scope: &AgentSchedulerScope,
    before: &StoredAgentTask,
    after: &StoredAgentTask,
    changes: &[Change],
) -> Result<Vec<TaskFieldChangesLog>> {
    let previous = parent_task_id(&before.metadata);
    let next = parent_task_id(&after.metadata);
    if previous != next {
        return subtask_relation_logs(scope, &after.id, previous, next, after.updated_at_ms);
    }
    let Some(parent) = next else {
        return Ok(Vec::new());
    };
    let task_id = after.id.as_str().to_owned();
    let deleted = |task: &StoredAgentTask| {
        task.metadata["task_board.deleted"].as_bool().unwrap_or(false)
    };
    let inline_changes = changes
        .iter()
        .filter(|change| matches!(
            &change.field,
            Field::TaskType | Field::Priority | Field::Assignee | Field::Resolution | Field::Labels
                | Field::Modules | Field::AffectedVersions | Field::Releases | Field::StartDate
                | Field::DueDate | Field::SubtaskPhase | Field::CustomProperty(_)
        ))
        .cloned()
        .collect::<Vec<_>>();
    let lifecycle = (deleted(before), deleted(after), task_is_archived(before), task_is_archived(after));
    let activity = match lifecycle {
        (false, true, _, _) => Activity::SubtaskDeleted { task_id },
        (true, false, _, _) | (false, false, true, false) => Activity::SubtaskRestored { task_id },
        (false, false, false, true) => Activity::SubtaskArchived { task_id },
        _ if task_board_status_key(before) != task_board_status_key(after) => {
            Activity::SubtaskStatusChanged { task_id }
        }
        _ if !inline_changes.is_empty() || before.title != after.title => {
            Activity::SubtaskUpdated { task_id }
        }
        _ => return Ok(Vec::new()),
    };
    let (log, mut details) = task_detail_activity_log(
        scope.project_scope().user_id().as_ref(),
        TaskId::new(parent)?,
        after.updated_at_ms,
        activity,
    );
    details.changes = inline_changes;
    Ok(vec![(log, details)])
}

pub(super) fn copied_task_log(
    scope: &AgentSchedulerScope,
    source: &StoredAgentTask,
    copy: &StoredAgentTask,
) -> TaskFieldChangesLog {
    let (log, mut details) = task_detail_activity_log(
        scope.project_scope().user_id().as_ref(), source.id.clone(), source.updated_at_ms,
        Activity::TaskCopied { task_id: copy.id.as_str().to_owned() },
    );
    details.changes.push(Change { field: Field::IssueLinks, from: None, to: Some(Value::Content) });
    (log, details)
}

pub(super) fn attachment_change_log(
    scope: &AgentSchedulerScope,
    task_id: &TaskId,
    now: TimestampMs,
    added: bool,
) -> TaskFieldChangesLog {
    let activity = if added { Activity::AttachmentAdded } else { Activity::AttachmentRemoved };
    task_detail_activity_log(scope.project_scope().user_id().as_ref(), task_id.clone(), now, activity)
}

pub(super) fn title_change_log(
    current: &StoredAgentTask,
    updated: &StoredAgentTask,
) -> Option<(AppendAgentTaskLogRequest, AgentSchedulerTaskTitleChangeDto)> {
    if current.title == updated.title {
        return None;
    }
    Some((
        task_change_log(updated.id.clone(), updated.updated_at_ms, "Task title changed"),
        AgentSchedulerTaskTitleChangeDto { from: current.title.clone(), to: updated.title.clone() },
    ))
}

fn task_change_log(
    task_id: TaskId,
    timestamp_ms: TimestampMs,
    message: &str,
) -> AppendAgentTaskLogRequest {
    AppendAgentTaskLogRequest {
        task_id,
        run_id: None,
        timestamp_ms,
        from_status: None,
        to_status: None,
        from_status_key: None,
        to_status_key: None,
        message: message.to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// 执行器分配给运行的工作树槽位、路径和分支。
pub struct AgentSchedulerWorkspaceContext {
    pub slot_id: String,
    pub path: String,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// 与任务和运行绑定的已持久化工作区上下文。
pub struct StoredAgentRunWorkspaceContext {
    pub task_id: TaskId,
    pub run_id: RunId,
    pub workspace: AgentSchedulerWorkspaceContext,
    pub recorded_at_ms: TimestampMs,
}

impl AgentSchedulerStore {
    /// 校验运行归属后追加日志，并分配任务作用域内的下一个序号。
    pub fn append_task_log(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        request: AppendAgentTaskLogRequest,
    ) -> Result<StoredAgentTaskLog> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.append_task_log(context, request);
        }
        let scope = context.storage_scope()?;
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_run_matches_task(
            &tx,
            context,
            request.run_id.as_ref(),
            &request.task_id,
            "task log",
        )?;
        let seq_no = insert_task_log_with_conn(&tx, &scope, &request, None, None)?;
        let stored =
            load_log_with_conn(&tx, context, &request.task_id, seq_no)?.with_context(|| {
                format!("task log disappeared after append: {}#{seq_no}", request.task_id.as_str())
            })?;
        tx.commit()?;
        Ok(stored)
    }

    pub fn list_task_logs(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
    ) -> Result<Vec<StoredAgentTaskLog>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.list_task_logs(context, task_id);
        }
        let conn = open_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let mut stmt = conn.prepare(&format!(
            "SELECT {LOG_COLUMNS}
             FROM scheduler_task_logs
             WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND task_id = ?4
             ORDER BY seq_no"
        ))?;
        let rows = stmt.query_map(
            params![platform_id, company_id, project_id, task_id.as_str()],
            map_log_row,
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>().context("list agent scheduler task logs")
    }

    pub fn list_task_status_changes_since(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        since: TimestampMs,
    ) -> Result<Vec<StoredTaskStatusChange>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.list_task_status_changes_since(context, since);
        }
        let conn = open_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let mut stmt = conn.prepare(&format!(
            "SELECT {STATUS_HISTORY_COLUMNS} FROM scheduler_task_logs
             WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3
               AND timestamp_ms >= ?4 {STATUS_HISTORY_PREDICATE}"
        ))?;
        let rows = stmt.query_map(params![platform_id, company_id, project_id, since.0], |row| {
            Ok(StoredTaskStatusChange {
                task_id: row.get(0)?,
                timestamp_ms: TimestampMs(row.get(1)?),
                from_status_key: row.get(2)?,
                from_runtime_status: row.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>().context("list task status changes")
    }

    pub fn record_run_workspace_context(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        task_id: &TaskId,
        run_id: &RunId,
        workspace: AgentSchedulerWorkspaceContext,
        recorded_at_ms: TimestampMs,
    ) -> Result<Option<StoredAgentRunWorkspaceContext>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.record_run_workspace_context(
                context,
                task_id,
                run_id,
                workspace,
                recorded_at_ms,
            );
        }
        let scope = context.storage_scope()?;
        let (platform_id, company_id, project_id) = scope_params(&scope);
        let (_guard, mut conn) = open_locked_initialized_connection(self, context)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(run_task_id) = load_run_task_id(&tx, context, run_id)? else {
            return Ok(None);
        };
        if run_task_id.as_str() != task_id.as_str() {
            bail!("run {} does not belong to task {}", run_id.as_str(), task_id.as_str());
        }

        tx.execute(
            "INSERT INTO scheduler_run_workspaces (
                platform_id, company_id, project_id, task_id, run_id, slot_id, path, branch,
                recorded_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(platform_id, company_id, project_id, run_id) DO UPDATE SET
                task_id = excluded.task_id,
                slot_id = excluded.slot_id,
                path = excluded.path,
                branch = excluded.branch,
                recorded_at_ms = excluded.recorded_at_ms",
            params![
                platform_id,
                company_id,
                project_id,
                task_id.as_str(),
                run_id.as_str(),
                workspace.slot_id,
                workspace.path,
                workspace.branch,
                recorded_at_ms.0,
            ],
        )?;
        let stored = load_workspace_with_conn(&tx, context, run_id)?.with_context(|| {
            format!("workspace context disappeared after record: {}", run_id.as_str())
        })?;
        tx.commit()?;
        Ok(Some(stored))
    }

    pub fn load_run_workspace_context(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        run_id: &RunId,
    ) -> Result<Option<StoredAgentRunWorkspaceContext>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.load_run_workspace_context(context, run_id);
        }
        let conn = open_initialized_connection(self, context)?;
        load_workspace_with_conn(&conn, context, run_id)
    }
}

fn ensure_run_matches_task(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    run_id: Option<&RunId>,
    task_id: &TaskId,
    record_kind: &str,
) -> Result<()> {
    let Some(run_id) = run_id else {
        return Ok(());
    };
    let Some(run_task_id) = load_run_task_id(conn, context, run_id)? else {
        bail!("{record_kind} run not found: {}", run_id.as_str());
    };
    if run_task_id.as_str() != task_id.as_str() {
        bail!("{record_kind} run {} does not belong to task {}", run_id.as_str(), task_id.as_str());
    }
    Ok(())
}

fn load_run_task_id(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    run_id: &RunId,
) -> Result<Option<TaskId>> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    conn.query_row(
        "SELECT task_id FROM scheduler_runs
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND id = ?4",
        params![platform_id, company_id, project_id, run_id.as_str()],
        |row| row.get::<_, String>(0),
    )
    .optional()?
    .map(TaskId::new)
    .transpose()
}

pub(super) fn insert_task_log_with_conn(
    conn: &Connection,
    scope: &AgentSchedulerScope,
    request: &AppendAgentTaskLogRequest,
    title_change: Option<&AgentSchedulerTaskTitleChangeDto>,
    field_changes: Option<&AgentSchedulerTaskFieldChangesDto>,
) -> Result<i64> {
    let (platform_id, company_id, project_id) = scope_params(scope);
    let from_status = request.from_status.map(AgentTaskStatus::as_str);
    let to_status = request.to_status.map(AgentTaskStatus::as_str);
    let title_change_json = title_change.map(serde_json::to_string).transpose()?;
    let field_changes_json = field_changes.map(serde_json::to_string).transpose()?;
    let seq_no = conn.query_row(
        "SELECT COALESCE(MAX(seq_no), -1) + 1 FROM scheduler_task_logs
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND task_id = ?4",
        params![platform_id, company_id, project_id, request.task_id.as_str()],
        |row| row.get::<_, i64>(0),
    )?;
    conn.execute(
        "INSERT INTO scheduler_task_logs (
            platform_id, company_id, project_id, task_id, run_id, seq_no,
            timestamp_ms, status_from, status_to,
            status_from_key, status_to_key, message, title_change_json, field_changes_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            platform_id,
            company_id,
            project_id,
            request.task_id.as_str(),
            request.run_id.as_ref().map(RunId::as_str),
            seq_no,
            request.timestamp_ms.0,
            from_status,
            to_status,
            request.from_status_key.as_deref().or(from_status),
            request.to_status_key.as_deref().or(to_status),
            &request.message,
            title_change_json,
            field_changes_json,
        ],
    )?;
    Ok(seq_no)
}

fn load_log_with_conn(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    task_id: &TaskId,
    seq_no: i64,
) -> Result<Option<StoredAgentTaskLog>> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    let mut stmt = conn.prepare(&format!(
        "SELECT {LOG_COLUMNS} FROM scheduler_task_logs
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3
           AND task_id = ?4 AND seq_no = ?5"
    ))?;
    stmt.query_row(
        params![platform_id, company_id, project_id, task_id.as_str(), seq_no],
        map_log_row,
    )
    .optional()
    .with_context(|| format!("load agent scheduler task log: {}#{seq_no}", task_id.as_str()))
}

fn load_workspace_with_conn(
    conn: &Connection,
    context: &(impl AgentSchedulerStorageContext + ?Sized),
    run_id: &RunId,
) -> Result<Option<StoredAgentRunWorkspaceContext>> {
    let scope = context.storage_scope()?;
    let (platform_id, company_id, project_id) = scope_params(&scope);
    let mut stmt = conn.prepare(&format!(
        "SELECT {WORKSPACE_COLUMNS} FROM scheduler_run_workspaces
         WHERE platform_id = ?1 AND company_id = ?2 AND project_id = ?3 AND run_id = ?4"
    ))?;
    stmt.query_row(params![platform_id, company_id, project_id, run_id.as_str()], map_workspace_row)
        .optional()
        .with_context(|| format!("load agent scheduler run workspace: {}", run_id.as_str()))
}

pub(crate) fn map_log_row(row: &Row<'_>) -> rusqlite::Result<StoredAgentTaskLog> {
    let task_id: String = row.get(0)?;
    let run_id: Option<String> = row.get(1)?;
    let from_status: Option<String> = row.get(4)?;
    let to_status: Option<String> = row.get(5)?;
    let title_change_json: Option<String> = row.get(9)?;
    let field_changes_json: Option<String> = row.get(10)?;

    Ok(StoredAgentTaskLog {
        task_id: TaskId::new(task_id).map_err(|error| conversion_error(0, error))?,
        run_id: run_id.map(RunId::new).transpose().map_err(|error| conversion_error(1, error))?,
        seq_no: row.get(2)?,
        timestamp_ms: TimestampMs(row.get(3)?),
        from_status: from_status
            .map(|status| AgentTaskStatus::parse(&status))
            .transpose()
            .map_err(|error| conversion_error(4, error))?,
        to_status: to_status
            .map(|status| AgentTaskStatus::parse(&status))
            .transpose()
            .map_err(|error| conversion_error(5, error))?,
        from_status_key: row.get(6)?,
        to_status_key: row.get(7)?,
        message: row.get(8)?,
        title_change: title_change_json
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|error| conversion_error(9, error.into()))?,
        field_changes: field_changes_json
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|error| conversion_error(10, error.into()))?,
    })
}

pub(crate) fn map_workspace_row(row: &Row<'_>) -> rusqlite::Result<StoredAgentRunWorkspaceContext> {
    Ok(StoredAgentRunWorkspaceContext {
        task_id: TaskId::new(row.get::<_, String>(0)?)
            .map_err(|error| conversion_error(0, error))?,
        run_id: RunId::new(row.get::<_, String>(1)?).map_err(|error| conversion_error(1, error))?,
        workspace: AgentSchedulerWorkspaceContext {
            slot_id: row.get(2)?,
            path: row.get(3)?,
            branch: row.get(4)?,
        },
        recorded_at_ms: TimestampMs(row.get(5)?),
    })
}

fn conversion_error(column: usize, error: anyhow::Error) -> rusqlite::Error {
    let error = std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string());
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
}
