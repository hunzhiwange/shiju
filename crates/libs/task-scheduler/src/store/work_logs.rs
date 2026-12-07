use anyhow::{Context, Result};
use rusqlite::params;
use vw_api_agent_scheduler::AgentSchedulerWorkLogEntry;
use vw_api_transport::common::TimestampMs;

use super::{
    AgentSchedulerContext, AgentSchedulerStore, open_initialized_connection, postgres_provider,
    scope_params,
};

impl AgentSchedulerStore {
    pub fn list_work_logs(
        &self,
        context: &AgentSchedulerContext,
        start: TimestampMs,
        end: TimestampMs,
        include_ai: bool,
    ) -> Result<Vec<AgentSchedulerWorkLogEntry>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.list_work_logs(context, start, end, include_ai);
        }
        let connection = open_initialized_connection(self, context)?;
        let scope = context.scope();
        let (platform, company, project) = scope_params(scope);
        let author = scope.project_scope().user_id().as_ref();
        let mut statement = connection.prepare(
            r#"SELECT task.id, task.title,
                      task.status = 'archived'
                          OR json_type(task.metadata_json, '$."task_board.archived"') IS 'true',
                      log.value
               FROM scheduler_tasks AS task
               JOIN json_each(task.metadata_json, '$."task_board.collaboration".time_tracking.work_logs') AS log
               WHERE task.platform_id = ?1 AND task.company_id = ?2 AND task.project_id = ?3
                 AND json_type(task.metadata_json, '$."task_board.deleted"') IS NOT 'true'
                 AND CASE WHEN log.type = 'object' THEN
                        ((json_extract(log.value, '$.author') = ?4
                          AND json_extract(log.value, '$.agent_run_id') IS NULL)
                         OR (?7 AND json_extract(log.value, '$.agent_run_id') IS NOT NULL))
                        AND json_type(log.value, '$.started_at_ms') = 'integer'
                        AND json_extract(log.value, '$.started_at_ms') >= ?5
                        AND json_extract(log.value, '$.started_at_ms') < ?6
                     END"#,
        )?;
        let mut rows =
            statement.query(params![platform, company, project, author, start.0, end.0, include_ai])?;
        let mut logs = Vec::new();
        while let Some(row) = rows.next()? {
            let payload: String = row.get(3)?;
            logs.push(AgentSchedulerWorkLogEntry {
                task_id: row.get(0)?,
                task_title: row.get(1)?,
                archived: row.get(2)?,
                log: serde_json::from_str(&payload).context("decode task work log")?,
            });
        }
        Ok(logs)
    }
}
