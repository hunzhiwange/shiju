//! Finds due task identities for the gateway clock and releases manual tasks atomically.

use agent_database::config::DatabaseProvider;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::params;
use vw_api_agent_scheduler::AgentSchedulerScope;
use vw_api_transport::id::{ProjectId, ProjectScope, TenantScope, UserId};

use super::{AgentSchedulerStore, open_initialized_connection, scope_params};
use crate::domain::{AgentSchedulerContext, TaskId};
use crate::scheduler::one_shot::{SCHEDULE_KIND, format_timestamp};
use crate::state_machine::AgentTaskStatus;
use crate::task_board::detail::CREATOR_KEY;

pub struct DueOneShotTask {
    pub context: AgentSchedulerContext,
    pub task_id: TaskId,
    pub status: AgentTaskStatus,
}

impl AgentSchedulerStore {
    /// System wake scan selects only task keys and their owner and registered project context.
    /// Each subsequent task operation is scoped to the resulting platform, company and project.
    pub fn due_one_shot_tasks(&self) -> Result<Vec<DueOneShotTask>> {
        let database = self.database()?;
        let now = format_timestamp(Utc::now());
        match database.provider() {
            DatabaseProvider::Sqlite => {
                let connection = database.connect_sqlite()?;
                let initialized = connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master
                                   WHERE type = 'table' AND name = 'scheduler_tasks')",
                    [],
                    |row| row.get::<_, bool>(0),
                )?;
                if !initialized {
                    return Ok(Vec::new());
                }
                let mut query = connection.prepare(&format!(
                    "SELECT t.platform_id, t.company_id, t.project_id, p.worktree, t.id, t.status,
                            json_extract(t.metadata_json, '$.\"{CREATOR_KEY}\"')
                     FROM scheduler_tasks t JOIN projects p USING (platform_id, company_id, project_id)
                     WHERE t.kind = 'finite' AND t.schedule = '{SCHEDULE_KIND}' AND t.next_scheduled_at <= ?1
                       AND t.status IN ('draft', 'queued')
                       AND COALESCE(json_extract(t.metadata_json, '$.\"task_board.archived\"'), 0) != 1
                       AND COALESCE(json_extract(t.metadata_json, '$.\"task_board.deleted\"'), 0) != 1
                     ORDER BY t.next_scheduled_at, t.platform_id, t.company_id, t.project_id, t.id"
                ))?;
                let rows = query.query_and_then([now], |row| {
                    due_task(
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get::<_, String>(5)?.as_str(),
                        row.get(6)?,
                    )
                })?;
                Ok(collect_due_tasks(rows))
            }
            DatabaseProvider::Postgres => agent_database::run_sync_database(|| {
                let mut connection = database.connect_postgres()?;
                let initialized = connection
                    .query_one("SELECT to_regclass('scheduler_tasks') IS NOT NULL", &[])?
                    .try_get::<_, bool>(0)?;
                if !initialized {
                    return Ok(Vec::new());
                }
                let rows = connection.query(&format!(
                    "SELECT t.platform_id, t.company_id, t.project_id, p.worktree, t.id, t.status,
                            t.metadata_json::jsonb ->> '{CREATOR_KEY}'
                     FROM scheduler_tasks t JOIN projects p USING (platform_id, company_id, project_id)
                     WHERE t.kind = 'finite' AND t.schedule = '{SCHEDULE_KIND}' AND t.next_scheduled_at <= $1
                       AND t.status IN ('draft', 'queued')
                       AND COALESCE(t.metadata_json::jsonb ->> 'task_board.archived', '') != 'true'
                       AND COALESCE(t.metadata_json::jsonb ->> 'task_board.deleted', '') != 'true'
                     ORDER BY t.next_scheduled_at, t.platform_id, t.company_id, t.project_id, t.id"
                ), &[&now])?;
                Ok(collect_due_tasks(rows.iter().map(|row| {
                    due_task(
                        row.try_get(0)?,
                        row.try_get(1)?,
                        row.try_get(2)?,
                        row.try_get(3)?,
                        row.try_get(4)?,
                        row.try_get(5)?,
                        row.try_get(6)?,
                    )
                })))
            }),
        }
    }

    /// A due manual task retains its workflow status and loses its scheduled hold.
    pub fn release_due_one_shot_task(
        &self,
        context: &AgentSchedulerContext,
        task_id: &TaskId,
    ) -> Result<()> {
        let timestamp = Utc::now();
        let now = format_timestamp(timestamp);
        let now_ms = timestamp.timestamp_millis();
        let (platform_id, company_id, project_id) = scope_params(context.scope());
        let database = self.database()?;
        match database.provider() {
            DatabaseProvider::Sqlite => {
                open_initialized_connection(self, context)?.execute(
                    "UPDATE scheduler_tasks SET next_scheduled_at = NULL, updated_at_ms = max(updated_at_ms, ?1)
                     WHERE platform_id = ?2 AND company_id = ?3 AND project_id = ?4 AND id = ?5
                       AND kind = 'finite' AND status = 'draft' AND schedule = ?6 AND next_scheduled_at <= ?7
                       AND COALESCE(json_extract(metadata_json, '$.\"task_board.archived\"'), 0) != 1
                       AND COALESCE(json_extract(metadata_json, '$.\"task_board.deleted\"'), 0) != 1",
                    params![now_ms, platform_id, company_id, project_id, task_id.as_str(), SCHEDULE_KIND, now],
                )?;
            }
            DatabaseProvider::Postgres => agent_database::run_sync_database(|| {
                database.connect_postgres()?.execute(
                    "UPDATE scheduler_tasks SET next_scheduled_at = NULL, updated_at_ms = greatest(updated_at_ms, $1)
                     WHERE platform_id = $2 AND company_id = $3 AND project_id = $4 AND id = $5
                       AND kind = 'finite' AND status = 'draft' AND schedule = $6 AND next_scheduled_at <= $7
                       AND COALESCE(metadata_json::jsonb ->> 'task_board.archived', '') != 'true'
                       AND COALESCE(metadata_json::jsonb ->> 'task_board.deleted', '') != 'true'",
                    &[&now_ms, &platform_id, &company_id, &project_id, &task_id.as_str(), &SCHEDULE_KIND, &now],
                )?;
                Ok(())
            })?,
        }
        Ok(())
    }
}

fn collect_due_tasks(rows: impl Iterator<Item = Result<DueOneShotTask>>) -> Vec<DueOneShotTask> {
    rows.filter_map(|row| match row {
        Ok(task) => Some(task),
        Err(error) => {
            tracing::warn!(%error, "skipped invalid scheduled task entry");
            None
        }
    })
    .collect()
}

fn due_task(
    platform: String,
    company: String,
    project: String,
    path: String,
    id: String,
    status: &str,
    creator: Option<String>,
) -> Result<DueOneShotTask> {
    let creator =
        UserId::new(creator.context("scheduled task must have an authenticated creator")?)?;
    let tenant = TenantScope::new(platform, company)?.with_user_id(creator);
    let scope = ProjectScope::new(tenant, ProjectId::from(project))?;
    Ok(DueOneShotTask {
        context: AgentSchedulerContext::new(AgentSchedulerScope::new(scope), path)?,
        task_id: TaskId::new(id)?,
        status: AgentTaskStatus::parse(status)?,
    })
}
