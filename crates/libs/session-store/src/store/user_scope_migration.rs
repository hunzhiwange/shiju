use std::collections::HashSet;

use anyhow::{Context, Result};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use super::{FIRST_RESPONSE_SCHEMA, SESSION_SCHEMA};
use crate::dynamic_tool_store;

const TABLES: &[&str] = &[
    "session_index",
    "session_agent_sessions",
    "session_first_response",
    "session_messages",
    "session_calls",
    "session_steps",
    "session_todos",
    "session_step_llm_raw",
    "session_llm_raw_turns",
    "session_llm_raw_rounds",
    "session_dynamic_tools",
];

const REDUNDANT_SESSION_INDEXES_CLEANUP: &str = r#"
DROP INDEX IF EXISTS idx_session_messages_project_seq;
DROP INDEX IF EXISTS idx_session_calls_project_seq;
DROP INDEX IF EXISTS idx_session_steps_project_turn_index;
DROP INDEX IF EXISTS idx_session_step_llm_raw_project_step;
DROP INDEX IF EXISTS idx_session_llm_raw_turns_project_session;
DROP INDEX IF EXISTS idx_session_llm_raw_rounds_project_turn_step;
"#;

const SQLITE_SESSION_CALLS_STREAM_ID_INDEX: &str = r#"
CREATE INDEX IF NOT EXISTS idx_session_calls_stream_id
ON session_calls(platform_id, company_id, user_id, project_id, session_id, stream_id, seq_no DESC);
"#;

const SQLITE_BACKFILL_SESSION_CALLS_STREAM_ID: &str = r#"
UPDATE session_calls
SET stream_id = json_extract(payload_json, '$.stream_id')
WHERE stream_id IS NULL
  AND json_valid(payload_json)
  AND json_type(payload_json, '$.stream_id') = 'integer'
  AND json_extract(payload_json, '$.stream_id') > 0;
"#;

pub(super) fn initialize_sqlite(connection: &Connection) -> Result<()> {
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let mut legacy = Vec::new();
    for &table in TABLES {
        let columns = sqlite_columns(&transaction, table)?;
        if !columns.is_empty() && !columns.contains("user_id") {
            transaction.execute_batch(&format!(
                "ALTER TABLE {table} RENAME TO {table}_legacy_user_scope"
            ))?;
            legacy.push((table, columns));
        }
    }
    let create = || {
        transaction.execute_batch(SESSION_SCHEMA)?;
        transaction.execute_batch(FIRST_RESPONSE_SCHEMA)?;
        transaction.execute_batch(super::collaboration::SCHEMA)?;
        transaction.execute_batch(dynamic_tool_store::SCHEMA)
    };
    create().context("initialize SQLite session tables")?;
    if !sqlite_columns(&transaction, "session_collaboration_runs")?.contains("owner_id") {
        transaction
            .execute_batch("ALTER TABLE session_collaboration_runs ADD COLUMN owner_id TEXT")?;
    }
    let mut backfill_call_stream_ids = false;
    if !sqlite_columns(&transaction, "session_calls")?.contains("stream_id") {
        transaction.execute_batch("ALTER TABLE session_calls ADD COLUMN stream_id INTEGER")?;
        backfill_call_stream_ids = true;
    }
    if !legacy.is_empty() {
        for (table, columns) in &legacy {
            let target_columns = sqlite_columns(&transaction, table)?;
            transaction.execute_batch(&copy_legacy_rows(table, columns, target_columns))?;
            if *table == "session_calls" && !columns.contains("stream_id") {
                backfill_call_stream_ids = true;
            }
        }
        for (table, _) in legacy.iter().rev() {
            transaction.execute_batch(&format!("DROP TABLE {table}_legacy_user_scope"))?;
        }
        create().context("initialize SQLite user-scoped session indexes")?;
    }
    if backfill_call_stream_ids {
        transaction
            .execute_batch(SQLITE_BACKFILL_SESSION_CALLS_STREAM_ID)
            .context("backfill SQLite session_calls stream_id column")?;
    }
    transaction
        .execute_batch(SQLITE_SESSION_CALLS_STREAM_ID_INDEX)
        .context("initialize SQLite session_calls stream_id index")?;
    transaction
        .execute_batch(REDUNDANT_SESSION_INDEXES_CLEANUP)
        .context("drop redundant SQLite session indexes")?;
    transaction.commit().context("commit SQLite session schema")
}

pub(super) fn initialize_postgres(transaction: &mut ::postgres::Transaction<'_>) -> Result<()> {
    let mut legacy = Vec::new();
    for &table in TABLES {
        let columns = postgres_columns(transaction, table)?;
        if !columns.is_empty() && !columns.contains("user_id") {
            transaction.batch_execute(&format!(
                "ALTER TABLE {table} RENAME TO {table}_legacy_user_scope"
            ))?;
            legacy.push((table, columns));
        }
    }
    create_postgres_schema(transaction)?;
    transaction.batch_execute(
        "ALTER TABLE session_collaboration_runs ADD COLUMN IF NOT EXISTS owner_id TEXT",
    )?;
    transaction
        .batch_execute("ALTER TABLE session_calls ADD COLUMN IF NOT EXISTS stream_id BIGINT")?;
    if !legacy.is_empty() {
        for (table, columns) in &legacy {
            let target_columns = postgres_columns(transaction, table)?;
            transaction.batch_execute(&copy_legacy_rows(table, columns, target_columns))?;
        }
        for (table, _) in legacy.iter().rev() {
            transaction.batch_execute(&format!("DROP TABLE {table}_legacy_user_scope"))?;
        }
        create_postgres_schema(transaction)?;
    }
    transaction.batch_execute(SQLITE_SESSION_CALLS_STREAM_ID_INDEX)?;
    transaction.batch_execute(REDUNDANT_SESSION_INDEXES_CLEANUP)?;
    Ok(())
}

fn create_postgres_schema(transaction: &mut ::postgres::Transaction<'_>) -> Result<()> {
    transaction.batch_execute(super::postgres::SESSION_SCHEMA)?;
    transaction.batch_execute(FIRST_RESPONSE_SCHEMA)?;
    transaction.batch_execute(super::collaboration::SCHEMA)?;
    transaction.batch_execute(dynamic_tool_store::SCHEMA)?;
    Ok(())
}

fn postgres_columns(
    transaction: &mut ::postgres::Transaction<'_>,
    table: &str,
) -> Result<HashSet<String>> {
    let rows = transaction.query(
        "SELECT column_name FROM information_schema.columns
         WHERE table_schema = current_schema() AND table_name = $1",
        &[&table],
    )?;
    Ok(rows.into_iter().map(|row| row.get(0)).collect())
}

fn sqlite_columns(connection: &Connection, table: &str) -> Result<HashSet<String>> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn copy_legacy_rows(
    table: &str,
    legacy_columns: &HashSet<String>,
    target_columns: HashSet<String>,
) -> String {
    let mut shared = target_columns.intersection(legacy_columns).collect::<Vec<_>>();
    shared.sort_unstable();
    let fields = shared.iter().map(|name| name.as_str()).collect::<Vec<_>>();
    let values = fields
        .iter()
        .map(|&name| {
            if table == "session_steps" && name == "turn_id" {
                "COALESCE(turn_id, '')"
            } else {
                name
            }
        })
        .collect::<Vec<_>>();
    format!(
        "INSERT INTO {table} ({}) SELECT {} FROM {table}_legacy_user_scope",
        fields.join(", "),
        values.join(", "),
    )
}
