//! Finds persisted dispatch candidates for the gateway clock.

use agent_database::config::DatabaseProvider;
use anyhow::{Result, bail};
use chrono::Utc;
use rusqlite::params;
use serde_json::Value;
use vw_api_agent_scheduler::AgentSchedulerScope;
use vw_api_transport::id::{ProjectId, ProjectScope, TenantScope, UserId};

use super::{AgentSchedulerStore, open_initialized_connection, scope_params};
use crate::domain::{AgentSchedulerContext, TaskId};
use crate::scheduler::one_shot::{SCHEDULE_KIND, format_timestamp};
use crate::state_machine::AgentTaskStatus;
use crate::task_board::detail::CREATOR_KEY;

#[derive(Clone)]
pub struct AutomaticTaskCandidate {
    pub context: AgentSchedulerContext,
    pub task_id: TaskId,
    pub status: AgentTaskStatus,
}

impl AgentSchedulerStore {
    /// Scan queued tasks and due one-shot tasks using their registered project and creator.
    /// Each subsequent task operation is scoped to the resulting platform, company and project.
    pub fn automatic_task_candidates(&self) -> Result<Vec<AutomaticTaskCandidate>> {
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
                            json_extract(t.metadata_json, '$.\"{CREATOR_KEY}\"'),
                            t.updated_at_ms, json_extract(t.metadata_json, '$.priority'),
                            json_extract(t.metadata_json, '$.order_no')
                     FROM scheduler_tasks t JOIN projects p USING (platform_id, company_id, project_id)
                     WHERE t.kind = 'finite' AND (
                       (t.status = 'queued' AND
                        (COALESCE(t.schedule, '') != '{SCHEDULE_KIND}' OR t.next_scheduled_at IS NULL))
                       OR (t.status IN ('draft', 'queued') AND t.schedule = '{SCHEDULE_KIND}' AND t.next_scheduled_at <= ?1)
                     )
                       AND COALESCE(json_extract(t.metadata_json, '$.\"task_board.archived\"'), 0) != 1
                       AND COALESCE(json_extract(t.metadata_json, '$.\"task_board.deleted\"'), 0) != 1
                     ORDER BY t.platform_id, t.company_id, t.project_id, t.id"
                ))?;
                let rows = query.query_and_then([now], |row| {
                    candidate(
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get::<_, String>(5)?.as_str(),
                        row.get(6)?,
                        row.get(7)?,
                        row.get_ref(8)?.as_i64().ok(),
                        row.get_ref(9)?.as_i64().ok(),
                    )
                })?;
                Ok(collect_candidates(rows))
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
                            t.metadata_json::jsonb ->> '{CREATOR_KEY}',
                            t.updated_at_ms, (t.metadata_json::jsonb -> 'priority')::text,
                            (t.metadata_json::jsonb -> 'order_no')::text
                     FROM scheduler_tasks t JOIN projects p USING (platform_id, company_id, project_id)
                     WHERE t.kind = 'finite' AND (
                       (t.status = 'queued' AND
                        (COALESCE(t.schedule, '') != '{SCHEDULE_KIND}' OR t.next_scheduled_at IS NULL))
                       OR (t.status IN ('draft', 'queued') AND t.schedule = '{SCHEDULE_KIND}' AND t.next_scheduled_at <= $1)
                     )
                       AND COALESCE(t.metadata_json::jsonb ->> 'task_board.archived', '') != 'true'
                       AND COALESCE(t.metadata_json::jsonb ->> 'task_board.deleted', '') != 'true'
                     ORDER BY t.platform_id, t.company_id, t.project_id, t.id"
                ), &[&now])?;
                Ok(collect_candidates(rows.iter().map(|row| {
                    let number = |index: usize| -> Result<Option<i64>> {
                        let text: Option<&str> = row.try_get(index)?;
                        Ok(text.and_then(|text| serde_json::from_str::<Value>(text).ok())
                            .and_then(|value| value.as_i64()))
                    };
                    candidate(
                        row.try_get(0)?,
                        row.try_get(1)?,
                        row.try_get(2)?,
                        row.try_get(3)?,
                        row.try_get(4)?,
                        row.try_get(5)?,
                        row.try_get(6)?,
                        row.try_get(7)?,
                        number(8)?,
                        number(9)?,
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

type CandidateRow = (AutomaticTaskCandidate, u32, i64, i64);

fn collect_candidates(rows: impl Iterator<Item = Result<CandidateRow>>) -> Vec<AutomaticTaskCandidate> {
    let mut candidates: Vec<_> = rows.filter_map(|row| match row {
        Ok(task) => Some(task),
        Err(error) => {
            tracing::warn!(%error, "skipped invalid automatic dispatch candidate");
            None
        }
    })
    .collect();
    candidates.sort_by_key(|(_, priority, order, updated_at)| (*priority, *order, *updated_at));
    candidates.into_iter().map(|(task, _, _, _)| task).collect()
}

fn candidate(
    platform: String,
    company: String,
    project: String,
    path: String,
    id: String,
    status: &str,
    creator: Option<String>,
    updated_at: i64,
    priority: Option<i64>,
    order: Option<i64>,
) -> Result<CandidateRow> {
    let status = AgentTaskStatus::parse(status)?;
    let tenant = TenantScope::new(platform, company)?;
    let creator = match creator {
        Some(creator) => UserId::new(creator)?,
        // Older local queue entries predate creator tracking. Project access is
        // still checked for the default user before they can be dispatched.
        None if status == AgentTaskStatus::Queued && tenant == TenantScope::default() => UserId::default(),
        None => bail!("automatic dispatch requires an authenticated task creator"),
    };
    let scope = ProjectScope::new(tenant.with_user_id(creator), ProjectId::from(project))?;
    let task = AutomaticTaskCandidate {
        context: AgentSchedulerContext::new(AgentSchedulerScope::new(scope), path)?,
        task_id: TaskId::new(id)?,
        status,
    };
    let priority = priority.and_then(|value| u32::try_from(value).ok()).unwrap_or_default();
    Ok((task, priority, order.unwrap_or_default(), updated_at))
}
