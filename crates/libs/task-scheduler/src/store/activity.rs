use anyhow::{Context, Result};
use rusqlite::params;
use vw_api_agent_scheduler::{
    AgentSchedulerProjectActivityCursor as Cursor, AgentSchedulerProjectActivityEntry as Entry,
    AgentSchedulerProjectActivityKind as Kind,
};
use vw_api_transport::common::TimestampMs;

use super::{
    AgentSchedulerStorageContext, AgentSchedulerStore, open_initialized_connection,
    postgres_provider, scope_params,
};

const SQLITE_STATUS_CATEGORY: &str =
    r#"json_extract(metadata_json, '$."task_board.status_category"')"#;
const SQLITE_ARCHIVED: &str = r#"json_type(metadata_json, '$."task_board.archived"') = 'true'"#;
const SQLITE_NOT_DELETED: &str =
    r#"json_type(metadata_json, '$."task_board.deleted"') IS NOT 'true'"#;
const SQLITE_AUTHOR: &str =
    r#"CAST(json_extract(metadata_json, '$."task_board.created_by"') AS TEXT)"#;

impl AgentSchedulerStore {
    pub fn list_project_activity(
        &self,
        context: &(impl AgentSchedulerStorageContext + ?Sized),
        before: Option<&Cursor>,
        limit: i64,
    ) -> Result<Vec<Entry>> {
        if let Some(store) = postgres_provider(self, context)? {
            return store.list_project_activity(context, before, limit);
        }
        let conn = open_initialized_connection(self, context)?;
        let scope = context.storage_scope()?;
        let (platform, company, project) = scope_params(&scope);
        let sql = project_activity_sql(
            SQLITE_STATUS_CATEGORY,
            SQLITE_ARCHIVED,
            SQLITE_NOT_DELETED,
            SQLITE_AUTHOR,
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![
                platform,
                company,
                project,
                before.map(|cursor| cursor.timestamp_ms.0),
                before.map(|cursor| cursor.task_id.as_ref()),
                before.map(|cursor| cursor.seq_no),
                limit,
            ],
            |row| {
                Ok(activity_entry(
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>().context("list scoped project activity")
    }
}

pub(super) fn project_activity_sql(
    status_category: &str,
    archived: &str,
    not_deleted: &str,
    author: &str,
) -> String {
    let visible_task = format!(
        "{not_deleted}
         AND (status NOT IN ('cancelled', 'archived')
              OR (status = 'cancelled' AND {status_category} = 'closed')
              OR ({archived}))"
    );
    let from = "COALESCE(NULLIF(TRIM(logs.status_from_key), ''), logs.status_from)";
    let to = "COALESCE(NULLIF(TRIM(logs.status_to_key), ''), logs.status_to)";
    format!(
        "WITH creations AS (
             SELECT created_at_ms AS timestamp_ms, id AS task_id, CAST(-1 AS BIGINT) AS seq_no,
                    title, {author} AS author,
                    CAST(NULL AS TEXT) AS status_from, CAST(NULL AS TEXT) AS status_to
             FROM scheduler_tasks
             WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
               AND {visible_task}
               AND created_at_ms > 0
               AND created_at_ms <= COALESCE(CAST($4 AS BIGINT), 9223372036854775807)
               AND (CAST($4 AS BIGINT) IS NULL OR
                    (created_at_ms, id, CAST(-1 AS BIGINT)) < ($4, $5, $6))
             ORDER BY timestamp_ms DESC, task_id DESC
             LIMIT $7
         ), transitions AS (
             SELECT logs.timestamp_ms, logs.task_id, logs.seq_no, task.title,
                    CAST(NULL AS TEXT) AS author, {from} AS status_from, {to} AS status_to
             FROM scheduler_task_logs AS logs
             JOIN scheduler_tasks AS task
               ON task.platform_id = logs.platform_id AND task.company_id = logs.company_id
              AND task.project_id = logs.project_id AND task.id = logs.task_id
             WHERE logs.platform_id = $1 AND logs.company_id = $2 AND logs.project_id = $3
               AND {visible_task}
               AND {from} <> {to}
               AND logs.timestamp_ms <= COALESCE(CAST($4 AS BIGINT), 9223372036854775807)
               AND (CAST($4 AS BIGINT) IS NULL OR
                    (logs.timestamp_ms, logs.task_id, logs.seq_no) < ($4, $5, $6))
             ORDER BY logs.timestamp_ms DESC, logs.task_id DESC, logs.seq_no DESC
             LIMIT $7
         )
         SELECT * FROM creations
         UNION ALL
         SELECT * FROM transitions
         ORDER BY timestamp_ms DESC, task_id DESC, seq_no DESC
         LIMIT $7"
    )
}

pub(super) fn activity_entry(
    timestamp_ms: i64,
    task_id: String,
    seq_no: i64,
    task_title: String,
    author: Option<String>,
    from: Option<String>,
    to: Option<String>,
) -> Entry {
    let activity = match (from, to) {
        (Some(from_status_key), Some(to_status_key)) => {
            Kind::StatusChanged { from_status_key, to_status_key }
        }
        _ => Kind::Created { author },
    };
    Entry {
        cursor: Cursor { timestamp_ms: TimestampMs(timestamp_ms), task_id: task_id.into(), seq_no },
        task_title,
        activity,
    }
}
