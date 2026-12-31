use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use session_info::Info as AgentSessionInfo;
use session_ui_types::{
    ChatMessage, ChatRole, ChatSession, ChatSessionMeta, ChatSessionStep, ProcessingTiming,
    SessionMessageDelta, SessionMessagePage, SessionMessageRecord, SessionTodoItem, ThinkTiming,
    TokenUsage, ToolTiming,
};
use {
    vw_api_transport::id::ProjectId, vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
};

use agent_database::config::DatabaseProvider;
use agent_database::{GlobalDatabase, run_sync_database};
use session_port::llm_raw::{LlmRawArtifact, LlmRawRound, LlmRawTurnContext};

mod collaboration;
pub use collaboration::{CollaborationCursor, CollaborationRegistration};
mod history;
mod postgres;
mod user_scope_migration;

use postgres::PostgresSessionStore;

const FIRST_RESPONSE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS session_first_response (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    first_response_state TEXT NOT NULL CHECK (first_response_state IN ('pending', 'committed', 'deleted')),
    first_response_preview TEXT,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE CASCADE
);
";

const SESSION_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS session_index (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    title TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    message_count INTEGER NOT NULL,
    call_count INTEGER NOT NULL,
    last_content TEXT,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_session_index_project_updated
ON session_index(platform_id, company_id, user_id, project_id, updated_ms DESC, session_id DESC);
CREATE INDEX IF NOT EXISTS idx_session_index_tenant_updated
ON session_index(platform_id, company_id, user_id, updated_ms DESC, session_id DESC, project_id);
CREATE INDEX IF NOT EXISTS idx_session_index_tenant_session
ON session_index(platform_id, company_id, user_id, session_id, updated_ms DESC, project_id);

CREATE TABLE IF NOT EXISTS session_messages (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    seq_no INTEGER NOT NULL,
    role TEXT NOT NULL,
    message_id TEXT,
    content TEXT NOT NULL,
    model TEXT,
    think_timing_json TEXT NOT NULL,
    processing_started_ms INTEGER,
    processing_completed_ms INTEGER,
    processing_elapsed_ms INTEGER,
    processing_llm_elapsed_ms INTEGER,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id, seq_no),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id)
        REFERENCES session_index(platform_id, company_id, user_id, project_id, session_id)
        ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_session_messages_message_id
ON session_messages(platform_id, company_id, user_id, project_id, session_id, message_id);

CREATE TABLE IF NOT EXISTS session_calls (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    seq_no INTEGER NOT NULL,
    payload_json TEXT NOT NULL,
    stream_id INTEGER,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id, seq_no),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id)
        REFERENCES session_index(platform_id, company_id, user_id, project_id, session_id)
        ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS session_steps (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    step_index INTEGER NOT NULL,
    turn_id TEXT NOT NULL DEFAULT '',
    started_ms INTEGER NOT NULL,
    finished_ms INTEGER,
    start_snapshot_path TEXT,
    finish_snapshot_path TEXT,
    usage_json TEXT NOT NULL,
    cost_usd REAL,
    finish_reason TEXT,
    model TEXT,
    tool_timings_json TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id, turn_id, step_index),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id)
        REFERENCES session_index(platform_id, company_id, user_id, project_id, session_id)
        ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_session_steps_project_index
ON session_steps(platform_id, company_id, user_id, project_id, session_id, step_index);

CREATE TABLE IF NOT EXISTS session_todos (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    order_no INTEGER NOT NULL,
    todo_id TEXT NOT NULL CHECK (trim(todo_id) <> ''),
    content TEXT NOT NULL,
    status TEXT NOT NULL,
    priority TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id, order_no),
    UNIQUE (platform_id, company_id, user_id, project_id, session_id, todo_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id)
        REFERENCES session_index(platform_id, company_id, user_id, project_id, session_id)
        ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_session_todos_project_order
ON session_todos(platform_id, company_id, user_id, project_id, session_id, order_no, todo_id);

CREATE TABLE IF NOT EXISTS session_step_llm_raw (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    step_index INTEGER NOT NULL,
    payload_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id, step_index),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id)
        REFERENCES session_index(platform_id, company_id, user_id, project_id, session_id)
        ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS session_llm_raw_turns (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    turn_id TEXT NOT NULL CHECK (trim(turn_id) <> ''),
    model_json TEXT NOT NULL,
    system_json TEXT NOT NULL,
    tools_json TEXT NOT NULL,
    initial_request_config_json TEXT NOT NULL,
    initial_provider_messages_json TEXT NOT NULL,
    initial_message_sources_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id, turn_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id)
        REFERENCES session_index(platform_id, company_id, user_id, project_id, session_id)
        ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS session_llm_raw_rounds (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    turn_id TEXT NOT NULL CHECK (trim(turn_id) <> ''),
    step_index INTEGER NOT NULL,
    provider_message_prefix_len INTEGER NOT NULL,
    provider_message_suffix_json TEXT NOT NULL,
    message_source_suffix_json TEXT NOT NULL,
    system_delta_json TEXT,
    tools_delta_json TEXT,
    request_config_delta_json TEXT,
    output_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id, turn_id, step_index),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id, turn_id)
        REFERENCES session_llm_raw_turns(platform_id, company_id, user_id, project_id, session_id, turn_id)
        ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS session_agent_sessions (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    parent_id TEXT,
    updated_ms INTEGER NOT NULL,
    info_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, session_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_session_agent_sessions_project_updated
ON session_agent_sessions(
    platform_id, company_id, user_id, project_id, updated_ms DESC, session_id DESC
);
CREATE INDEX IF NOT EXISTS idx_session_agent_sessions_tenant_updated
ON session_agent_sessions(
    platform_id, company_id, user_id, updated_ms DESC, session_id DESC, project_id
);
CREATE INDEX IF NOT EXISTS idx_session_agent_sessions_tenant_session
ON session_agent_sessions(
    platform_id, company_id, user_id, session_id, updated_ms DESC, project_id
);
CREATE INDEX IF NOT EXISTS idx_session_agent_sessions_parent
ON session_agent_sessions(platform_id, company_id, user_id, project_id, parent_id, session_id);

"#;

#[derive(Debug, Clone)]
pub struct SessionStore {
    provider: SessionStoreProvider,
}

pub struct FirstResponseCommit<'a> {
    pub snapshot: &'a ChatSession,
    pub raw_artifacts: &'a [LlmRawArtifact],
    pub expected_finished_steps: &'a [LlmRawStepKey],
    pub preview: Option<&'a str>,
    pub task_title: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionMessageDeltaResult {
    pub upserted_rows: usize,
    pub truncated_rows: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionMessageDeltaError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(String),
    #[error("session message delta target does not exist")]
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LlmRawStepKey {
    turn_id: String,
    step_index: u32,
}

impl LlmRawStepKey {
    pub fn new(turn_id: impl Into<String>, step_index: u32) -> Result<Self> {
        let turn_id = turn_id.into();
        validate_id("LLM raw turn id", &turn_id)?;
        Ok(Self { turn_id, step_index })
    }

    pub fn turn_id(&self) -> &str {
        &self.turn_id
    }

    pub fn step_index(&self) -> u32 {
        self.step_index
    }
}

#[derive(Debug, Clone)]
enum SessionStoreProvider {
    Sqlite(GlobalDatabase),
    Postgres(PostgresSessionStore),
}

impl SessionStore {
    pub fn ensure_native_session_index(
        &self,
        scope: &ProjectScope,
        info: &AgentSessionInfo,
    ) -> Result<()> {
        validate_id("agent session id", &info.id)?;
        if info.project_id != scope.project_id().as_ref() {
            bail!("agent session project id must match project scope");
        }
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if first_response_state(transaction, scope, &info.id)?.as_deref() == Some("deleted") {
                        bail!("session was deleted");
                    }
                    transaction.execute(
                    "INSERT INTO session_index (platform_id, company_id, user_id, project_id, session_id, title, created_ms, updated_ms, message_count, call_count, last_content)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, 0, '')
                     ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO NOTHING",
                    params![scope.platform_id().as_ref(), scope.company_id().as_ref(), scope.user_id().as_ref(), scope.project_id().as_ref(), info.id, info.title,
                        to_i64(info.time.created, "agent session created_ms")?, to_i64(info.time.updated, "agent session updated_ms")?],
                )?;
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.ensure_native_session_index(scope, info))
            }
        }
    }

    pub(super) fn write_dynamic_tools(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        version: u64,
        payload: &str,
    ) -> Result<()> {
        validate_id("session id", session_id)?;
        let version = to_i64(version, "dynamic tool catalog version")?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let changed = transaction.execute(
                        "INSERT INTO session_dynamic_tools (platform_id, company_id, user_id, project_id, session_id, version, specs_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id)
                         DO UPDATE SET version=excluded.version, specs_json=excluded.specs_json
                         WHERE session_dynamic_tools.version < excluded.version",
                        params![scope.platform_id().as_ref(), scope.company_id().as_ref(), scope.user_id().as_ref(), scope.project_id().as_ref(), session_id, version, payload],
                    )?;
                    if changed != 1 { bail!("stale persistent dynamic tool catalog version"); }
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.write_dynamic_tools(scope, session_id, version, payload))
            }
        }
    }

    pub fn load_dynamic_tools(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<crate::dynamic_tool_store::PersistedDynamicTools>> {
        validate_id("session id", session_id)?;
        let payload: Option<String> = match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT specs_json FROM session_dynamic_tools
                     WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                       AND project_id = ?4 AND session_id = ?5",
                    )?;
                    Ok(statement
                        .query_row(scoped_id_params(scope, session_id), |row| row.get(0))
                        .optional()?)
                })?
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_dynamic_tools(scope, session_id))?
            }
        };
        payload
            .map(|payload| {
                serde_json::from_str(&payload).context("decode persisted dynamic tool catalog")
            })
            .transpose()
    }

    pub fn new(database: GlobalDatabase) -> Result<Self> {
        let provider = match database.provider() {
            DatabaseProvider::Sqlite => {
                database.initialize_sqlite_schema_once(
                    "session_store",
                    user_scope_migration::initialize_sqlite,
                )?;
                SessionStoreProvider::Sqlite(database)
            }
            DatabaseProvider::Postgres => {
                SessionStoreProvider::Postgres(PostgresSessionStore::new(database)?)
            }
        };
        Ok(Self { provider })
    }

    pub fn storage_path(&self) -> Option<&Path> {
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => Some(database.path()),
            SessionStoreProvider::Postgres(_) => None,
        }
    }

    pub fn persist_session_call(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        stream: u64,
        payload: &serde_json::Value,
        updated_ms: u64,
    ) -> Result<()> {
        validate_id("session id", session_id)?;
        let time = to_i64(updated_ms, "call updated_ms")?;
        let payload_json = serde_json::to_string(payload)?;
        let lookup_stream = (stream != 0).then(|| to_i64(stream, "call stream_id")).transpose()?;
        let stored_stream = match lookup_stream {
            Some(stream_id) => Some(stream_id),
            None => call_stream_id(payload)?,
        };
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if first_response_state(transaction, scope, session_id)?.as_deref()
                        == Some("deleted")
                    {
                        bail!("session was deleted");
                    }
                    let (existing_seq, next_seq): (Option<i64>, i64) = match lookup_stream {
                        Some(stream_id) => {
                            let mut statement = transaction.prepare_cached(
                                "SELECT
                                     COALESCE(
                                         (SELECT seq_no FROM session_calls
                                          WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                                            AND project_id = ?4 AND session_id = ?5 AND stream_id = ?6
                                          ORDER BY seq_no DESC LIMIT 1),
                                         (SELECT seq_no FROM session_calls
                                          WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                                            AND project_id = ?4 AND session_id = ?5 AND stream_id IS NULL
                                            AND json_extract(payload_json, '$.stream_id') = ?6
                                          ORDER BY seq_no DESC LIMIT 1)
                                     ),
                                     (SELECT COALESCE(MAX(seq_no) + 1, 0) FROM session_calls
                                      WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                                        AND project_id = ?4 AND session_id = ?5)",
                            )?;
                            statement.query_row(
                                params![
                                    scope.platform_id().as_ref(),
                                    scope.company_id().as_ref(),
                                    scope.user_id().as_ref(),
                                    scope.project_id().as_ref(),
                                    session_id,
                                    stream_id,
                                ],
                                |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, i64>(1)?)),
                            )?
                        }
                        None => {
                            let mut statement = transaction.prepare_cached(
                                "SELECT COALESCE(MAX(seq_no) + 1, 0) FROM session_calls
                                 WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                                   AND project_id = ?4 AND session_id = ?5",
                            )?;
                            let next_seq = statement
                                .query_row(scoped_id_params(scope, session_id), |row| {
                                    row.get::<_, i64>(0)
                                })?;
                            (None, next_seq)
                        }
                    };
                    if existing_seq.is_some_and(|seq| seq < 0) || next_seq < 0 {
                        bail!("negative session call sequence");
                    }
                    let (seq, is_new) = match existing_seq {
                        Some(seq) => (seq, false),
                        None => (next_seq, true),
                    };
                    let mut ensure_index = transaction.prepare_cached(
                        "INSERT INTO session_index (platform_id, company_id, user_id, project_id, session_id,
                         title, created_ms, updated_ms, message_count, call_count)
                         VALUES (?1,?2,?3,?4,?5,'新会话',?6,?6,0,0) ON CONFLICT DO NOTHING",
                    )?;
                    ensure_index.execute(params![
                        scope.platform_id().as_ref(),
                        scope.company_id().as_ref(),
                        scope.user_id().as_ref(),
                        scope.project_id().as_ref(),
                        session_id,
                        time,
                    ])?;
                    let mut upsert_call = transaction.prepare_cached(
                        "INSERT INTO session_calls (platform_id,company_id,user_id,project_id,session_id,seq_no,payload_json,stream_id)
                         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
                         ON CONFLICT (platform_id,company_id,user_id,project_id,session_id,seq_no)
                         DO UPDATE SET payload_json=excluded.payload_json, stream_id=excluded.stream_id",
                    )?;
                    upsert_call.execute(params![
                        scope.platform_id().as_ref(),
                        scope.company_id().as_ref(),
                        scope.user_id().as_ref(),
                        scope.project_id().as_ref(),
                        session_id,
                        seq,
                        payload_json,
                        stored_stream,
                    ])?;
                    if is_new {
                        let mut update_index = transaction.prepare_cached(
                            "UPDATE session_index
                             SET updated_ms = MAX(updated_ms, ?6), call_count = call_count + 1
                             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                               AND project_id = ?4 AND session_id = ?5",
                        )?;
                        update_index.execute(params![
                            scope.platform_id().as_ref(),
                            scope.company_id().as_ref(),
                            scope.user_id().as_ref(),
                            scope.project_id().as_ref(),
                            session_id,
                            time,
                        ])?;
                    } else {
                        let mut update_index = transaction.prepare_cached(
                            "UPDATE session_index
                             SET updated_ms = MAX(updated_ms, ?6)
                             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                               AND project_id = ?4 AND session_id = ?5",
                        )?;
                        update_index.execute(params![
                            scope.platform_id().as_ref(),
                            scope.company_id().as_ref(),
                            scope.user_id().as_ref(),
                            scope.project_id().as_ref(),
                            session_id,
                            time,
                        ])?;
                    }
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => run_sync_database(|| {
                store.persist_session_call(scope, session_id, stream, payload, updated_ms)
            }),
        }
    }

    pub fn save_session(&self, scope: &ProjectScope, session: &ChatSession) -> Result<()> {
        validate_id("session id", &session.id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    history::validate_sqlite_snapshot(transaction, scope, session)?;
                    upsert_session_header(transaction, scope, session, session.calls.len())?;
                    replace_session_messages(transaction, scope, session)?;
                    replace_session_calls(transaction, scope, session)?;
                    replace_session_steps(transaction, scope, session)?;
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.save_session(scope, session))
            }
        }
    }

    pub fn replace_session_ui_history(
        &self,
        scope: &ProjectScope,
        expected: &ChatSession,
        session: &ChatSession,
    ) -> Result<()> {
        validate_id("session id", &session.id)?;
        anyhow::ensure!(expected.id == session.id, "session id cannot change");
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let stored = load_session_from_connection(transaction, scope, &session.id)?;
                    validate_history_replacement(stored.as_ref(), expected)?;
                    let call_count = existing_session_call_count(
                        transaction,
                        scope,
                        &session.id,
                        session.calls.len(),
                    )?;
                    upsert_session_header(transaction, scope, session, call_count)?;
                    replace_session_messages(transaction, scope, session)?;
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.replace_session_ui_history(scope, expected, session))
            }
        }
    }

    pub fn save_session_ui_snapshot(
        &self,
        scope: &ProjectScope,
        session: &ChatSession,
    ) -> Result<()> {
        validate_id("session id", &session.id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    history::validate_sqlite_snapshot(transaction, scope, session)?;
                    let call_count = existing_session_call_count(
                        transaction,
                        scope,
                        &session.id,
                        session.calls.len(),
                    )?;
                    upsert_session_header(transaction, scope, session, call_count)?;
                    replace_session_messages(transaction, scope, session)?;
                    replace_session_steps(transaction, scope, session)?;
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.save_session_ui_snapshot(scope, session))
            }
        }
    }

    pub fn save_session_ui_content(
        &self,
        scope: &ProjectScope,
        session: &ChatSession,
    ) -> Result<()> {
        validate_id("session id", &session.id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    reject_stale_session_ui_content(transaction, scope, session)?;
                    history::validate_sqlite_snapshot(transaction, scope, session)?;
                    let call_count = existing_session_call_count(
                        transaction,
                        scope,
                        &session.id,
                        session.calls.len(),
                    )?;
                    upsert_session_header(transaction, scope, session, call_count)?;
                    replace_session_messages(transaction, scope, session)?;
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.save_session_ui_content(scope, session))
            }
        }
    }

    pub fn commit_session_ui_snapshot(
        &self,
        scope: &ProjectScope,
        session: &ChatSession,
        raw_artifacts: &[LlmRawArtifact],
        expected_finished_steps: &[LlmRawStepKey],
    ) -> Result<()> {
        validate_id("session id", &session.id)?;
        validate_raw_commit(session, raw_artifacts, expected_finished_steps)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => database
                .with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    commit_ui_snapshot_sqlite(transaction, scope, session, raw_artifacts)
                }),
            SessionStoreProvider::Postgres(store) => run_sync_database(|| {
                store.commit_session_ui_snapshot(scope, session, raw_artifacts)
            }),
        }
    }

    pub fn load_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<ChatSession>> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    load_session_from_connection(connection, scope, session_id)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_session(scope, session_id))
            }
        }
    }

    pub fn load_session_message_page(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        before_seq_no: Option<u64>,
        limit: usize,
    ) -> Result<SessionMessagePage> {
        validate_id("session id", session_id)?;
        if limit == 0 {
            bail!("session message page limit must be greater than zero");
        }
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    load_session_message_page_sqlite(
                        connection,
                        scope,
                        session_id,
                        before_seq_no,
                        limit,
                    )
                })
            }
            SessionStoreProvider::Postgres(store) => run_sync_database(|| {
                store.load_session_message_page(scope, session_id, before_seq_no, limit)
            }),
        }
    }

    pub fn apply_session_message_delta(
        &self,
        scope: &ProjectScope,
        delta: &SessionMessageDelta,
    ) -> Result<SessionMessageDeltaResult> {
        validate_session_message_delta(delta)
            .map_err(|error| SessionMessageDeltaError::Invalid(error.to_string()))?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => database
                .with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    apply_session_message_delta_sqlite(transaction, scope, delta)
                }),
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.apply_session_message_delta(scope, delta))
            }
        }
    }

    pub fn load_session_any(
        &self,
        tenant: &TenantScope,
        session_id: &str,
    ) -> Result<Option<ChatSession>> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT project_id FROM session_index
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND session_id = ?4
                         ORDER BY updated_ms DESC, project_id, session_id DESC
                         LIMIT 1",
                    )?;
                    let project_id = statement
                        .query_row(
                            params![
                                tenant.platform_id().as_ref(),
                                tenant.company_id().as_ref(),
                                tenant.user_id().as_ref(),
                                session_id,
                            ],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()
                        .context("find tenant SQLite session project")?;
                    let Some(project_id) = project_id else {
                        return Ok(None);
                    };
                    let scope = ProjectScope::new(tenant.clone(), ProjectId::from(project_id))?;
                    load_session_from_connection(connection, &scope, session_id)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_session_any(tenant, session_id))
            }
        }
    }

    pub fn list_sessions(&self, scope: &ProjectScope) -> Result<Vec<ChatSessionMeta>> {
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT session_id, title, updated_ms, message_count, call_count,
                               CASE WHEN first_response_state = 'committed' THEN first_response_preview ELSE last_content END
                         FROM session_index
                             LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND (COALESCE(first_response_state, 'committed') = 'committed' OR (first_response_state = 'pending' AND EXISTS (
                               SELECT 1 FROM session_agent_sessions AS root
                               WHERE root.platform_id = session_index.platform_id
                                 AND root.company_id = session_index.company_id
                                 AND root.user_id = session_index.user_id
                                 AND root.project_id = session_index.project_id
                                 AND root.session_id = session_index.session_id
                                 AND root.parent_id IS NULL)))
                         ORDER BY updated_ms DESC, session_id DESC
                         LIMIT 50",
                    )?;
                    let mut rows = statement.query(scope_params(scope))?;
                    let mut sessions = Vec::new();
                    while let Some(row) = rows.next()? {
                        sessions.push(ChatSessionMeta {
                            id: row.get(0)?,
                            title: row.get(1)?,
                            updated_ms: from_i64(row.get(2)?, "session updated_ms")?,
                            message_count: from_i64_usize(row.get(3)?, "session message_count")?,
                            call_count: from_i64_usize(row.get(4)?, "session call_count")?,
                            last_content: row.get(5)?,
                        });
                    }
                    Ok(sessions)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.list_sessions(scope))
            }
        }
    }

    pub fn load_session_meta(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<ChatSessionMeta>> {
        self.load_session_meta_with_pending(scope, session_id, false)
    }

    pub fn load_session_ui_meta(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<ChatSessionMeta>> {
        self.load_session_meta_with_pending(scope, session_id, true)
    }

    fn load_session_meta_with_pending(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        include_pending: bool,
    ) -> Result<Option<ChatSessionMeta>> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT title, updated_ms, message_count, call_count,
                           CASE WHEN first_response_state = 'committed' THEN first_response_preview ELSE last_content END
                         FROM session_index
                         LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5
                           AND ((COALESCE(first_response_state, 'committed') = 'committed' OR (first_response_state = 'pending' AND EXISTS (
                           SELECT 1 FROM session_agent_sessions AS root
                           WHERE root.platform_id = session_index.platform_id
                             AND root.company_id = session_index.company_id
                             AND root.user_id = session_index.user_id
                             AND root.project_id = session_index.project_id
                             AND root.session_id = session_index.session_id
                             AND root.parent_id IS NULL)))
                                OR (?6 AND first_response_state = 'pending'))",
                    )?;
                    let row = statement
                        .query_row(
                            params![
                                scope.platform_id().as_ref(),
                                scope.company_id().as_ref(),
                                scope.user_id().as_ref(),
                                scope.project_id().as_ref(),
                                session_id,
                                include_pending,
                            ],
                            |row| {
                                Ok((
                                    row.get::<_, String>(0)?,
                                    row.get::<_, i64>(1)?,
                                    row.get::<_, i64>(2)?,
                                    row.get::<_, i64>(3)?,
                                    row.get::<_, Option<String>>(4)?,
                                ))
                            },
                        )
                        .optional()?;
                    row.map(|(title, updated_ms, message_count, call_count, last_content)| {
                        Ok(ChatSessionMeta {
                            id: session_id.to_owned(),
                            title,
                            updated_ms: from_i64(updated_ms, "session updated_ms")?,
                            message_count: from_i64_usize(message_count, "session message_count")?,
                            call_count: from_i64_usize(call_count, "session call_count")?,
                            last_content,
                        })
                    })
                    .transpose()
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_session_meta(scope, session_id, include_pending))
            }
        }
    }

    pub fn replace_session_index(
        &self,
        scope: &ProjectScope,
        sessions: &[ChatSessionMeta],
    ) -> Result<()> {
        let mut ids = HashSet::with_capacity(sessions.len());
        for session in sessions {
            validate_id("session id", &session.id)?;
            if !ids.insert(session.id.as_str()) {
                bail!("duplicate session id in index replacement: {}", session.id);
            }
        }
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let mut insert = transaction.prepare_cached(
                        "INSERT INTO session_index (
                             platform_id, company_id, user_id, project_id, session_id, title, created_ms,
                             updated_ms, message_count, call_count, last_content
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO NOTHING",
                    )?;
                    for session in sessions {
                        if first_response_state(transaction, scope, &session.id)?.is_some() {
                            continue;
                        }
                        let updated_ms = to_i64(session.updated_ms, "session updated_ms")?;
                        let last_content =
                            session.last_content.as_deref().map(truncate_last_content);
                        insert.execute(params![
                            scope.platform_id().as_ref(),
                            scope.company_id().as_ref(),
                            scope.user_id().as_ref(),
                            scope.project_id().as_ref(),
                            session.id,
                            session.title,
                            updated_ms,
                            updated_ms,
                            usize_to_i64(session.message_count, "session message_count")?,
                            usize_to_i64(session.call_count, "session call_count")?,
                            last_content,
                        ])?;
                    }
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.replace_session_index(scope, sessions))
            }
        }
    }

    pub fn delete_session(&self, scope: &ProjectScope, session_id: &str) -> Result<bool> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if let Some(state) = first_response_state(transaction, scope, session_id)? {
                        if state == "deleted" {
                            return Ok(false);
                        }
                        delete_managed_session(transaction, scope, session_id)?;
                        return Ok(true);
                    }
                    let changed = transaction.execute(
                        "DELETE FROM session_index
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5",
                        scoped_id_params(scope, session_id),
                    )?;
                    Ok(changed == 1)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.delete_session(scope, session_id))
            }
        }
    }

    pub fn save_session_todos(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        todos: &[SessionTodoItem],
    ) -> Result<()> {
        validate_id("session id", session_id)?;
        let mut ids = HashSet::with_capacity(todos.len());
        for todo in todos {
            validate_id("todo id", &todo.id)?;
            if !ids.insert(todo.id.as_str()) {
                bail!("duplicate todo id in session: {}", todo.id);
            }
        }
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let mut delete_stmt = transaction.prepare_cached(
                        "DELETE FROM session_todos
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5",
                    )?;
                    delete_stmt.execute(scoped_id_params(scope, session_id))?;
                    let mut insert_stmt = transaction.prepare_cached(
                        "INSERT INTO session_todos (
                             platform_id, company_id, user_id, project_id, session_id, order_no,
                             todo_id, content, status, priority
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    )?;
                    for (order_no, todo) in todos.iter().enumerate() {
                        insert_stmt.execute(params![
                            scope.platform_id().as_ref(),
                            scope.company_id().as_ref(),
                            scope.user_id().as_ref(),
                            scope.project_id().as_ref(),
                            session_id,
                            usize_to_i64(order_no, "todo order_no")?,
                            todo.id,
                            todo.content,
                            todo.status,
                            todo.priority,
                        ])?;
                    }
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.save_session_todos(scope, session_id, todos))
            }
        }
    }

    pub fn save_session_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        step_index: u32,
        payload: &serde_json::Value,
    ) -> Result<()> {
        validate_id("session id", session_id)?;
        let payload_json =
            serde_json::to_string(payload).context("serialize LLM raw session step payload")?;
        let step_index_sqlite = to_i64(step_index as u64, "step index")?;

        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "INSERT INTO session_step_llm_raw (
                            platform_id, company_id, user_id, project_id, session_id, step_index, payload_json
                        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                        ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, step_index)
                            DO UPDATE SET payload_json = excluded.payload_json",
                    )?;
                    statement.execute(params![
                        scope.platform_id().as_ref(),
                        scope.company_id().as_ref(),
                        scope.user_id().as_ref(),
                        scope.project_id().as_ref(),
                        session_id,
                        step_index_sqlite,
                        payload_json,
                    ])?;
                    Ok(())
                })
            }
            SessionStoreProvider::Postgres(store) => run_sync_database(|| {
                store.save_session_step_llm_raw(scope, session_id, step_index, payload)
            }),
        }
    }

    pub fn load_session_turn_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        turn_id: &str,
        step_index: u32,
    ) -> Result<Option<serde_json::Value>> {
        validate_id("session id", session_id)?;
        validate_id("LLM raw turn id", turn_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    load_sqlite_session_turn_step_llm_raw(
                        connection, scope, session_id, turn_id, step_index,
                    )
                })
            }
            SessionStoreProvider::Postgres(store) => run_sync_database(|| {
                store.load_session_turn_step_llm_raw(scope, session_id, turn_id, step_index)
            }),
        }
    }

    pub fn load_session_all_turn_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<HashMap<(String, u32), serde_json::Value>> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    load_sqlite_session_all_turn_step_llm_raw(connection, scope, session_id)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_session_all_turn_step_llm_raw(scope, session_id))
            }
        }
    }

    pub fn load_session_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        step_index: u32,
    ) -> Result<Option<serde_json::Value>> {
        validate_id("session id", session_id)?;

        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let turn_id =
                        sqlite_session_step_turn_id(connection, scope, session_id, step_index)?;
                    match turn_id {
                        Some(turn_id) => load_sqlite_session_turn_step_llm_raw(
                            connection, scope, session_id, &turn_id, step_index,
                        ),
                        None => load_sqlite_legacy_session_step_llm_raw(
                            connection, scope, session_id, step_index,
                        ),
                    }
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_session_step_llm_raw(scope, session_id, step_index))
            }
        }
    }

    pub fn load_session_llm_raw_step_indices(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Vec<u32>> {
        validate_id("session id", session_id)?;

        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT step_index FROM session_llm_raw_rounds
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5
                         UNION
                         SELECT step_index FROM session_step_llm_raw
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5
                         ORDER BY step_index",
                    )?;
                    statement
                        .query_map(
                            params![
                                scope.platform_id().as_ref(),
                                scope.company_id().as_ref(),
                                scope.user_id().as_ref(),
                                scope.project_id().as_ref(),
                                session_id,
                            ],
                            |row| row.get::<_, i64>(0),
                        )?
                        .map(|step_index| {
                            let step_index = step_index?;
                            u32::try_from(step_index).context("convert LLM raw step index to u32")
                        })
                        .collect()
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_session_llm_raw_step_indices(scope, session_id))
            }
        }
    }

    pub fn load_session_todos(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Vec<SessionTodoItem>> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT todo_id, content, status, priority
                         FROM session_todos
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5
                         ORDER BY order_no, todo_id",
                    )?;
                    let todos = statement
                        .query_map(scoped_id_params(scope, session_id), |row| {
                            Ok(SessionTodoItem {
                                id: row.get(0)?,
                                content: row.get(1)?,
                                status: row.get(2)?,
                                priority: row.get(3)?,
                            })
                        })?
                        .collect::<rusqlite::Result<Vec<_>>>()?;
                    Ok(todos)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_session_todos(scope, session_id))
            }
        }
    }

    pub fn save_agent_session(&self, scope: &ProjectScope, info: &AgentSessionInfo) -> Result<()> {
        validate_agent_scope(scope, info)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let state = first_response_state(transaction, scope, &info.id)?;
                    let mut info = info.clone();
                    let current = if state.is_some() {
                        load_agent_info(transaction, scope, &info.id)?
                    } else {
                        None
                    };
                    protect_agent_snapshot(state.as_deref(), current.as_ref(), &mut info)?;
                    write_agent_info(transaction, scope, &info)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.save_agent_session(scope, info))
            }
        }
    }

    pub fn update_agent_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        update: impl FnOnce(&mut AgentSessionInfo) + Send,
    ) -> Result<Option<AgentSessionInfo>> {
        validate_id("agent session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let Some(mut info) = load_agent_info(transaction, scope, session_id)? else {
                        return Ok(None);
                    };
                    let state = first_response_state(transaction, scope, session_id)?;
                    update_existing_info(scope, session_id, state.as_deref(), &mut info, update)?;
                    write_agent_info(transaction, scope, &info)?;
                    if state.as_deref() == Some("committed") {
                        write_index_title(transaction, scope, session_id, &info.title)?;
                    }
                    Ok(Some(info))
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.update_agent_session(scope, session_id, update))
            }
        }
    }

    pub fn reserve_pending_session(
        &self,
        scope: &ProjectScope,
        info: &AgentSessionInfo,
    ) -> Result<AgentSessionInfo> {
        validate_agent_scope(scope, info)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if let Some(existing) = load_agent_info(transaction, scope, &info.id)? {
                        return reuse_session(existing, info);
                    }
                    let changed = transaction.execute(
                        "INSERT INTO session_first_response
                           (platform_id, company_id, user_id, project_id, session_id, first_response_state)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'pending')
                         ON CONFLICT DO NOTHING",
                        scoped_id_params(scope, &info.id),
                    )?;
                    if changed != 1 {
                        bail!("session reservation is no longer available");
                    }
                    let pending = pending_agent_info(info);
                    transaction.execute(
                        "INSERT INTO session_index (platform_id, company_id, user_id, project_id, session_id,
                           title, created_ms, updated_ms, message_count, call_count)
                         VALUES (?1, ?2, ?3, ?4, ?5, '', ?6, ?7, 0, 0)",
                        params![scope.platform_id().as_ref(), scope.company_id().as_ref(), scope.user_id().as_ref(),
                            scope.project_id().as_ref(), pending.id,
                            to_i64(pending.time.created, "session created_ms")?,
                            to_i64(pending.time.updated, "session updated_ms")?],
                    )?;
                    write_agent_info(transaction, scope, &pending)?;
                    Ok(pending)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.reserve_pending_session(scope, info))
            }
        }
    }

    pub fn has_committed_first_response(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<bool> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    Ok(first_response_state(connection, scope, session_id)?.as_deref()
                        == Some("committed"))
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.has_committed_first_response(scope, session_id))
            }
        }
    }

    pub fn commit_first_response(
        &self,
        scope: &ProjectScope,
        commit: FirstResponseCommit<'_>,
    ) -> Result<bool> {
        validate_id("session id", &commit.snapshot.id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    let session = commit.snapshot;
                    if first_response_state(transaction, scope, &session.id)?.as_deref()
                        != Some("pending")
                    {
                        return Ok(false);
                    }
                    let mut info = load_agent_info(transaction, scope, &session.id)?
                        .context("missing pending session metadata")?;
                    complete_first_response(&mut info, &commit)?;
                    commit_ui_snapshot_sqlite(transaction, scope, session, commit.raw_artifacts)?;
                    write_agent_info(transaction, scope, &info)?;
                    write_index_title(transaction, scope, &session.id, &info.title)?;
                    transaction.execute(
                        "UPDATE session_first_response SET first_response_state = 'committed',
                           first_response_preview = ?6
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5",
                        params![
                            scope.platform_id().as_ref(),
                            scope.company_id().as_ref(),
                            scope.user_id().as_ref(),
                            scope.project_id().as_ref(),
                            session.id,
                            first_response_preview(commit.preview)
                        ],
                    )?;
                    Ok(true)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.commit_first_response(scope, commit))
            }
        }
    }

    pub fn set_first_response_title(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        title: &str,
    ) -> Result<bool> {
        validate_id("session id", session_id)?;
        let title = title.trim();
        if title.is_empty() {
            bail!("session title must not be empty");
        }
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if first_response_state(transaction, scope, session_id)?.as_deref()
                        != Some("committed")
                    {
                        return Ok(false);
                    }
                    let Some(mut info) = load_agent_info(transaction, scope, session_id)? else {
                        return Ok(false);
                    };
                    if !info.title.is_empty() {
                        return Ok(false);
                    }
                    info.title = title.to_owned();
                    write_agent_info(transaction, scope, &info)?;
                    write_index_title(transaction, scope, session_id, title)?;
                    Ok(true)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.set_first_response_title(scope, session_id, title))
            }
        }
    }

    pub fn discard_pending_session(&self, scope: &ProjectScope, session_id: &str) -> Result<bool> {
        validate_id("session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if first_response_state(transaction, scope, session_id)?.as_deref()
                        != Some("pending")
                    {
                        return Ok(false);
                    }
                    delete_managed_session(transaction, scope, session_id)?;
                    Ok(true)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.discard_pending_session(scope, session_id))
            }
        }
    }

    pub fn load_agent_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<AgentSessionInfo>> {
        validate_id("agent session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    load_agent_info(connection, scope, session_id)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_agent_session(scope, session_id))
            }
        }
    }

    pub fn load_agent_sessions(&self, scope: &ProjectScope) -> Result<Vec<AgentSessionInfo>> {
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT session_id, info_json FROM session_agent_sessions
                             LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND (COALESCE(first_response_state, 'committed') = 'committed' OR (first_response_state = 'pending' AND parent_id IS NULL))
                         ORDER BY updated_ms DESC, session_id DESC",
                    )?;
                    let mut rows = statement.query(scope_params(scope))?;
                    let mut sessions = Vec::new();
                    while let Some(row) = rows.next()? {
                        let session_id: String = row.get(0)?;
                        let info_json: String = row.get(1)?;
                        sessions.push(parse_agent_info(
                            &info_json,
                            scope.project_id().as_ref(),
                            &session_id,
                        )?);
                    }
                    Ok(sessions)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_agent_sessions(scope))
            }
        }
    }

    pub fn load_agent_children(
        &self,
        scope: &ProjectScope,
        parent_id: &str,
    ) -> Result<Vec<AgentSessionInfo>> {
        validate_id("parent session id", parent_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT session_id, info_json FROM session_agent_sessions
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND parent_id = ?5
                         ORDER BY updated_ms DESC, session_id DESC",
                    )?;
                    let mut rows = statement.query(scoped_id_params(scope, parent_id))?;
                    let mut children = Vec::new();
                    while let Some(row) = rows.next()? {
                        let id: String = row.get(0)?;
                        let json: String = row.get(1)?;
                        children.push(parse_agent_info(&json, scope.project_id().as_ref(), &id)?);
                    }
                    Ok(children)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_agent_children(scope, parent_id))
            }
        }
    }

    pub fn load_agent_sessions_all(&self, tenant: &TenantScope) -> Result<Vec<AgentSessionInfo>> {
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT project_id, session_id, info_json FROM session_agent_sessions
                             LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                           AND (COALESCE(first_response_state, 'committed') = 'committed' OR (first_response_state = 'pending' AND parent_id IS NULL))
                         ORDER BY updated_ms DESC, session_id DESC, project_id",
                    )?;
                    let mut rows = statement.query(params![
                        tenant.platform_id().as_ref(),
                        tenant.company_id().as_ref(),
                        tenant.user_id().as_ref()
                    ])?;
                    let mut seen = HashSet::new();
                    let mut sessions = Vec::new();
                    while let Some(row) = rows.next()? {
                        let project_id: String = row.get(0)?;
                        let session_id: String = row.get(1)?;
                        let info_json: String = row.get(2)?;
                        if seen.insert(session_id.clone()) {
                            sessions.push(parse_agent_info(&info_json, &project_id, &session_id)?);
                        }
                    }
                    Ok(sessions)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_agent_sessions_all(tenant))
            }
        }
    }

    pub fn foreign_worktree_directories(&self, tenant: &TenantScope) -> Result<Vec<String>> {
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT info_json FROM session_agent_sessions
                         WHERE platform_id != ?1 OR company_id != ?2 OR user_id != ?3",
                    )?;
                    let rows = statement.query_map(
                        params![
                            tenant.platform_id().as_ref(),
                            tenant.company_id().as_ref(),
                            tenant.user_id().as_ref()
                        ],
                        |row| row.get::<_, String>(0),
                    )?;
                    let mut directories = rows
                        .map(|row| foreign_worktree_directory(&row?))
                        .collect::<Result<Vec<_>>>()?;
                    let mut projects = connection.prepare_cached(
                        "SELECT worktree FROM projects WHERE platform_id != ?1 OR company_id != ?2",
                    )?;
                    let roots = projects.query_map(
                        params![tenant.platform_id().as_ref(), tenant.company_id().as_ref()],
                        |row| row.get::<_, String>(0),
                    )?;
                    for root in roots {
                        directories.push(root?);
                    }
                    Ok(directories)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.foreign_worktree_directories(tenant))
            }
        }
    }

    pub fn load_agent_deletion_candidates(
        &self,
        tenant: &TenantScope,
    ) -> Result<Vec<AgentSessionInfo>> {
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT project_id, session_id, info_json FROM session_agent_sessions
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3
                         ORDER BY project_id, session_id",
                    )?;
                    let mut rows = statement.query(params![
                        tenant.platform_id().as_ref(),
                        tenant.company_id().as_ref(),
                        tenant.user_id().as_ref()
                    ])?;
                    let mut sessions = Vec::new();
                    while let Some(row) = rows.next()? {
                        sessions.push(parse_agent_info(
                            &row.get::<_, String>(2)?,
                            &row.get::<_, String>(0)?,
                            &row.get::<_, String>(1)?,
                        )?);
                    }
                    Ok(sessions)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_agent_deletion_candidates(tenant))
            }
        }
    }

    pub fn load_agent_session_any(
        &self,
        tenant: &TenantScope,
        session_id: &str,
    ) -> Result<Option<AgentSessionInfo>> {
        validate_id("agent session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_connection(|connection| {
                    let mut statement = connection.prepare_cached(
                        "SELECT project_id, info_json FROM session_agent_sessions
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND session_id = ?4
                         ORDER BY updated_ms DESC, project_id
                         LIMIT 1",
                    )?;
                    let row = statement
                        .query_row(
                            params![
                                tenant.platform_id().as_ref(),
                                tenant.company_id().as_ref(),
                                tenant.user_id().as_ref(),
                                session_id,
                            ],
                            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                        )
                        .optional()?;
                    row.map(|(project_id, info_json)| {
                        parse_agent_info(&info_json, &project_id, session_id)
                    })
                    .transpose()
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.load_agent_session_any(tenant, session_id))
            }
        }
    }

    pub fn delete_agent_session_with_ui(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<bool> {
        validate_id("agent session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if load_agent_info(transaction, scope, session_id)?.is_none() {
                        return Ok(false);
                    }
                    if first_response_state(transaction, scope, session_id)?.is_some() {
                        delete_managed_session(transaction, scope, session_id)?;
                    } else {
                        transaction.execute(
                            "DELETE FROM session_index
                             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                               AND session_id = ?5",
                            scoped_id_params(scope, session_id),
                        )?;
                        transaction.execute(
                            "DELETE FROM session_agent_sessions
                             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                               AND session_id = ?5",
                            scoped_id_params(scope, session_id),
                        )?;
                    }
                    Ok(true)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.delete_agent_session_with_ui(scope, session_id))
            }
        }
    }

    pub fn delete_agent_session(&self, scope: &ProjectScope, session_id: &str) -> Result<bool> {
        validate_id("agent session id", session_id)?;
        match &self.provider {
            SessionStoreProvider::Sqlite(database) => {
                database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
                    if let Some(state) = first_response_state(transaction, scope, session_id)? {
                        if state == "deleted" {
                            return Ok(false);
                        }
                        delete_managed_session(transaction, scope, session_id)?;
                        return Ok(true);
                    }
                    let changed = transaction.execute(
                        "DELETE FROM session_agent_sessions
                         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
                           AND session_id = ?5",
                        scoped_id_params(scope, session_id),
                    )?;
                    if changed == 1 {
                        transaction.execute(collaboration::DELETE_AGENT_HISTORY, scoped_id_params(scope, session_id))?;
                    }
                    Ok(changed == 1)
                })
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.delete_agent_session(scope, session_id))
            }
        }
    }
}

fn first_response_state(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT first_response_state FROM session_first_response
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
            scoped_id_params(scope, session_id),
            |row| row.get(0),
        )
        .optional()?)
}

fn load_agent_info(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Option<AgentSessionInfo>> {
    let json: Option<String> = connection
        .query_row(
            "SELECT info_json FROM session_agent_sessions
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
            scoped_id_params(scope, session_id),
            |row| row.get(0),
        )
        .optional()?;
    json.map(|json| parse_agent_info(&json, scope.project_id().as_ref(), session_id)).transpose()
}

fn write_agent_info(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    info: &AgentSessionInfo,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO session_agent_sessions (
             platform_id, company_id, user_id, project_id, session_id, parent_id, updated_ms, info_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO UPDATE SET
             parent_id = excluded.parent_id,
             updated_ms = excluded.updated_ms,
             info_json = excluded.info_json",
        params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            info.id,
            info.parent_id,
            to_i64(info.time.updated, "agent session updated_ms")?,
            serde_json::to_string(info)?
        ],
    )?;
    Ok(())
}

fn write_index_title(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session_id: &str,
    title: &str,
) -> Result<()> {
    let changed = transaction.execute(
        "UPDATE session_index SET title = ?6
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
        params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            session_id,
            title
        ],
    )?;
    if changed != 1 {
        bail!("missing UI index for session {session_id}");
    }
    Ok(())
}

fn delete_managed_session(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<()> {
    let key = scoped_id_params(scope, session_id);
    transaction.execute(
        "UPDATE session_first_response SET first_response_state = 'deleted',
           first_response_preview = NULL
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
        key,
    )?;
    transaction.execute(
        "DELETE FROM session_index
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
        key,
    )?;
    transaction.execute(
        "DELETE FROM session_agent_sessions
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
        key,
    )?;
    Ok(())
}

fn validate_agent_scope(scope: &ProjectScope, info: &AgentSessionInfo) -> Result<()> {
    validate_id("agent session id", &info.id)?;
    if info.project_id != scope.project_id().as_ref() {
        bail!("agent session project id must match project scope");
    }
    Ok(())
}

fn pending_agent_info(info: &AgentSessionInfo) -> AgentSessionInfo {
    let mut pending = info.clone();
    pending.mark_first_response_pending();
    pending.title.clear();
    pending.summary = None;
    pending.share = None;
    pending.revert = None;
    pending.time.compacting = None;
    pending.time.archived = None;
    pending
}

fn reuse_session(
    existing: AgentSessionInfo,
    requested: &AgentSessionInfo,
) -> Result<AgentSessionInfo> {
    if existing.directory != requested.directory
        && !std::fs::canonicalize(&existing.directory).is_ok_and(|existing| {
            std::fs::canonicalize(&requested.directory).is_ok_and(|requested| existing == requested)
        })
    {
        bail!("session directory does not match its reservation");
    }
    Ok(existing)
}

fn protect_agent_snapshot(
    state: Option<&str>,
    current: Option<&AgentSessionInfo>,
    info: &mut AgentSessionInfo,
) -> Result<()> {
    match state {
        Some("deleted") => bail!("session was deleted"),
        Some("pending") => {
            info.mark_first_response_pending();
            info.title.clear();
        }
        Some("committed") => {
            let current = current.context("missing committed session metadata")?;
            if info.is_first_response_pending() {
                info.slug.clone_from(&current.slug);
            }
            info.title.clone_from(&current.title);
        }
        _ if info.is_first_response_pending() => bail!("pending sessions must be reserved"),
        _ => {}
    }
    if let Some(current) = current
        && current.directory != info.directory
    {
        bail!("session directory does not match its reservation");
    }
    Ok(())
}

fn update_existing_info(
    scope: &ProjectScope,
    session_id: &str,
    state: Option<&str>,
    info: &mut AgentSessionInfo,
    update: impl FnOnce(&mut AgentSessionInfo),
) -> Result<()> {
    let directory = info.directory.clone();
    update(info);
    validate_agent_scope(scope, info)?;
    if info.id != session_id {
        bail!("session id cannot change during an update");
    }
    if state.is_some() && info.directory != directory {
        bail!("session directory cannot change after reservation");
    }
    if state == Some("pending") {
        info.mark_first_response_pending();
        info.title.clear();
    } else if info.is_first_response_pending() {
        bail!("pending sessions must be reserved");
    }
    Ok(())
}

fn complete_first_response(
    info: &mut AgentSessionInfo,
    commit: &FirstResponseCommit<'_>,
) -> Result<()> {
    if !commit.snapshot.messages.iter().any(|message| {
        matches!(message.role, ChatRole::Assistant) && !message.content.trim().is_empty()
    }) {
        bail!("first response has no assistant content");
    }
    validate_raw_commit(commit.snapshot, commit.raw_artifacts, commit.expected_finished_steps)?;
    info.clear_first_response_pending();
    info.time.updated = info.time.updated.max(commit.snapshot.updated_ms);
    info.title = commit.task_title.map(str::trim).unwrap_or_default().to_owned();
    Ok(())
}

fn first_response_preview(preview: Option<&str>) -> Option<String> {
    const MAX_PREVIEW_CHARS: usize = 160;
    preview
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(MAX_PREVIEW_CHARS).collect())
}

fn commit_ui_snapshot_sqlite(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session: &ChatSession,
    raw_artifacts: &[LlmRawArtifact],
) -> Result<()> {
    history::validate_sqlite_snapshot(transaction, scope, session)?;
    let call_count =
        existing_session_call_count(transaction, scope, &session.id, session.calls.len())?;
    upsert_session_header(transaction, scope, session, call_count)?;
    replace_session_messages(transaction, scope, session)?;
    replace_session_steps(transaction, scope, session)?;
    upsert_session_llm_raw_artifacts(transaction, scope, raw_artifacts)
}

fn sqlite_session_step_turn_id(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
    step_index: u32,
) -> Result<Option<String>> {
    let turn_id = connection
        .query_row(
            "SELECT turn_id FROM session_steps
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
               AND session_id = ?5 AND step_index = ?6",
            params![
                scope.platform_id().as_ref(),
                scope.company_id().as_ref(),
                scope.user_id().as_ref(),
                scope.project_id().as_ref(),
                session_id,
                i64::from(step_index),
            ],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?;
    Ok(turn_id.flatten().filter(|turn_id| !turn_id.is_empty()))
}

fn load_sqlite_legacy_session_step_llm_raw(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
    step_index: u32,
) -> Result<Option<serde_json::Value>> {
    let payload_json = connection
        .query_row(
            "SELECT payload_json
             FROM session_step_llm_raw
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
               AND session_id = ?5 AND step_index = ?6",
            params![
                scope.platform_id().as_ref(),
                scope.company_id().as_ref(),
                scope.user_id().as_ref(),
                scope.project_id().as_ref(),
                session_id,
                i64::from(step_index),
            ],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    payload_json
        .map(|payload_json| {
            serde_json::from_str::<serde_json::Value>(&payload_json).with_context(|| {
                format!("parse session llm raw step payload JSON: {session_id}/{step_index}")
            })
        })
        .transpose()
}

fn load_sqlite_session_turn_step_llm_raw(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
    turn_id: &str,
    step_index: u32,
) -> Result<Option<serde_json::Value>> {
    let mut context_stmt = connection.prepare_cached(
        "SELECT model_json, system_json, tools_json, initial_request_config_json,
                initial_provider_messages_json, initial_message_sources_json
         FROM session_llm_raw_turns
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
           AND session_id = ?5 AND turn_id = ?6",
    )?;
    let stored_context = context_stmt
        .query_row(
            params![
                scope.platform_id().as_ref(),
                scope.company_id().as_ref(),
                scope.user_id().as_ref(),
                scope.project_id().as_ref(),
                session_id,
                turn_id,
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((
        model,
        system,
        tools,
        initial_request_config,
        initial_provider_messages,
        initial_message_sources,
    )) = stored_context
    else {
        return Ok(None);
    };
    let context = LlmRawTurnContext {
        turn_id: turn_id.to_owned(),
        session_id: session_id.to_owned(),
        model: parse_raw_json(model, "turn model")?,
        system: parse_raw_json(system, "turn system")?,
        tools: parse_raw_json(tools, "turn tools")?,
        initial_request_config: parse_raw_json(
            initial_request_config,
            "turn initial request config",
        )?,
        initial_provider_messages: parse_raw_json(
            initial_provider_messages,
            "turn initial provider messages",
        )?,
        initial_message_sources: parse_raw_json(
            initial_message_sources,
            "turn initial message sources",
        )?,
    };
    let mut statement = connection.prepare_cached(
        "SELECT step_index, provider_message_prefix_len, provider_message_suffix_json,
                message_source_suffix_json, system_delta_json, tools_delta_json,
                request_config_delta_json, output_json
         FROM session_llm_raw_rounds
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
           AND session_id = ?5 AND turn_id = ?6 AND step_index <= ?7
         ORDER BY step_index",
    )?;
    let rounds = statement
        .query_map(
            params![
                scope.platform_id().as_ref(),
                scope.company_id().as_ref(),
                scope.user_id().as_ref(),
                scope.project_id().as_ref(),
                session_id,
                turn_id,
                i64::from(step_index),
            ],
            |row| sqlite_raw_round(row, turn_id),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if rounds.last().map(|round| round.step_index) != Some(step_index) {
        return Ok(None);
    }
    Ok(Some(LlmRawArtifact { context, rounds }.reconstruct_round(step_index)?))
}

pub(crate) fn load_sqlite_session_all_turn_step_llm_raw(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<HashMap<(String, u32), serde_json::Value>> {
    let mut turn_stmt = connection.prepare_cached(
        "SELECT turn_id, model_json, system_json, tools_json, initial_request_config_json,
                initial_provider_messages_json, initial_message_sources_json
         FROM session_llm_raw_turns
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
           AND session_id = ?5",
    )?;
    let mut turn_rows = turn_stmt.query(scoped_id_params(scope, session_id))?;
    let mut contexts = HashMap::new();
    while let Some(row) = turn_rows.next()? {
        let turn_id: String = row.get(0)?;
        contexts.insert(
            turn_id.clone(),
            LlmRawTurnContext {
                turn_id,
                session_id: session_id.to_owned(),
                model: parse_raw_json(row.get(1)?, "turn model")?,
                system: parse_raw_json(row.get(2)?, "turn system")?,
                tools: parse_raw_json(row.get(3)?, "turn tools")?,
                initial_request_config: parse_raw_json(row.get(4)?, "turn initial request config")?,
                initial_provider_messages: parse_raw_json(
                    row.get(5)?,
                    "turn initial provider messages",
                )?,
                initial_message_sources: parse_raw_json(
                    row.get(6)?,
                    "turn initial message sources",
                )?,
            },
        );
    }
    drop(turn_rows);
    if contexts.is_empty() {
        return Ok(HashMap::new());
    }

    let mut round_stmt = connection.prepare_cached(
        "SELECT turn_id, step_index, provider_message_prefix_len, provider_message_suffix_json,
                message_source_suffix_json, system_delta_json, tools_delta_json,
                request_config_delta_json, output_json
         FROM session_llm_raw_rounds
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
           AND session_id = ?5
         ORDER BY turn_id, step_index",
    )?;
    let mut round_rows = round_stmt.query(scoped_id_params(scope, session_id))?;
    let mut result = HashMap::new();
    let mut current_turn_id: Option<String> = None;
    let mut current_rounds: Vec<LlmRawRound> = Vec::new();
    let flush_turn = |turn_id: String,
                      rounds: Vec<LlmRawRound>,
                      contexts: &mut HashMap<String, LlmRawTurnContext>,
                      out: &mut HashMap<(String, u32), serde_json::Value>|
     -> Result<()> {
        let Some(context) = contexts.remove(&turn_id) else {
            return Ok(());
        };
        for (step_index, value) in (LlmRawArtifact { context, rounds }).reconstruct_all_rounds()? {
            out.insert((turn_id.clone(), step_index), value);
        }
        Ok(())
    };
    while let Some(row) = round_rows.next()? {
        let turn_id: String = row.get(0)?;
        if current_turn_id.as_deref() != Some(turn_id.as_str()) {
            if let Some(previous_turn) = current_turn_id.take() {
                let rounds = std::mem::take(&mut current_rounds);
                flush_turn(previous_turn, rounds, &mut contexts, &mut result)?;
            }
            current_turn_id = Some(turn_id.clone());
        }
        current_rounds.push(sqlite_raw_round_at(row, &turn_id, 1)?);
    }
    if let Some(last_turn) = current_turn_id.take() {
        flush_turn(last_turn, current_rounds, &mut contexts, &mut result)?;
    }
    Ok(result)
}

fn sqlite_raw_round(row: &rusqlite::Row<'_>, turn_id: &str) -> rusqlite::Result<LlmRawRound> {
    sqlite_raw_round_at(row, turn_id, 0)
}

fn sqlite_raw_round_at(
    row: &rusqlite::Row<'_>,
    turn_id: &str,
    offset: usize,
) -> rusqlite::Result<LlmRawRound> {
    let parse_value = |json: String, field: &str| -> rusqlite::Result<serde_json::Value> {
        serde_json::from_str(&json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                offset,
                rusqlite::types::Type::Text,
                Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("parse LLM raw {field}: {error}"),
                )),
            )
        })
    };
    let parse_values = |json: String, field: &str| -> rusqlite::Result<Vec<serde_json::Value>> {
        serde_json::from_str(&json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                offset,
                rusqlite::types::Type::Text,
                Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("parse LLM raw {field}: {error}"),
                )),
            )
        })
    };
    let prefix_len: i64 = row.get(offset + 1)?;
    Ok(LlmRawRound {
        turn_id: turn_id.to_owned(),
        step_index: u32::try_from(row.get::<_, i64>(offset)?).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                offset,
                rusqlite::types::Type::Integer,
                Box::new(error),
            )
        })?,
        provider_message_prefix_len: usize::try_from(prefix_len).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                offset + 1,
                rusqlite::types::Type::Integer,
                Box::new(error),
            )
        })?,
        provider_message_suffix: parse_values(row.get(offset + 2)?, "provider message suffix")?,
        message_source_suffix: parse_values(row.get(offset + 3)?, "message source suffix")?,
        system_delta: row
            .get::<_, Option<String>>(offset + 4)?
            .map(|json| parse_value(json, "system delta"))
            .transpose()?,
        tools_delta: row
            .get::<_, Option<String>>(offset + 5)?
            .map(|json| parse_value(json, "tools delta"))
            .transpose()?,
        request_config_delta: row
            .get::<_, Option<String>>(offset + 6)?
            .map(|json| parse_value(json, "request config delta"))
            .transpose()?,
        output: parse_value(row.get(offset + 7)?, "output")?,
    })
}

fn parse_raw_json<T: serde::de::DeserializeOwned>(json: String, field: &str) -> Result<T> {
    serde_json::from_str(&json).with_context(|| format!("parse stored LLM raw {field} JSON"))
}

fn upsert_session_header(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session: &ChatSession,
    call_count: usize,
) -> Result<()> {
    let state = first_response_state(transaction, scope, &session.id)?;
    if state.as_deref() == Some("deleted") {
        bail!("session was deleted");
    }
    transaction.execute(
        "INSERT INTO session_index (
             platform_id, company_id, user_id, project_id, session_id, title, created_ms, updated_ms,
             message_count, call_count, last_content
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO UPDATE SET
             title = CASE WHEN ?12 THEN session_index.title ELSE excluded.title END,
             created_ms = excluded.created_ms,
             updated_ms = excluded.updated_ms,
             message_count = excluded.message_count,
             call_count = excluded.call_count,
             last_content = excluded.last_content",
        params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            session.id,
            session.title,
            to_i64(session.created_ms, "session created_ms")?,
            to_i64(session.updated_ms, "session updated_ms")?,
            usize_to_i64(session.messages.len(), "session message_count")?,
            usize_to_i64(call_count, "session call_count")?,
            session_last_content(&session.messages),
            state.is_some(),
        ],
    )?;
    Ok(())
}

fn existing_session_call_count(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session_id: &str,
    fallback: usize,
) -> Result<usize> {
    let call_count = transaction
        .query_row(
            "SELECT call_count FROM session_index
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
            scoped_id_params(scope, session_id),
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    call_count.map_or(Ok(fallback), |value| from_i64_usize(value, "session call_count"))
}

fn reject_stale_session_ui_content(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    let stored_updated_ms = transaction
        .query_row(
            "SELECT updated_ms FROM session_index
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
            scoped_id_params(scope, &session.id),
            |row| row.get::<_, i64>(0),
        )
        .optional()?
        .map(|value| from_i64(value, "session updated_ms"))
        .transpose()?;
    if let Some(stored_updated_ms) = stored_updated_ms
        && session.updated_ms < stored_updated_ms
    {
        bail!(
            "stale session UI content for {}: incoming updated_ms {} is older than stored updated_ms {}",
            session.id,
            session.updated_ms,
            stored_updated_ms
        );
    }
    Ok(())
}

fn replace_session_messages(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    let mut upsert = transaction.prepare_cached(
        "INSERT INTO session_messages (
             platform_id, company_id, user_id, project_id, session_id, seq_no, role, message_id,
             content, model, think_timing_json, processing_started_ms, processing_completed_ms,
             processing_elapsed_ms, processing_llm_elapsed_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, seq_no) DO UPDATE SET
             role = excluded.role,
             message_id = excluded.message_id,
             content = excluded.content,
             model = excluded.model,
             think_timing_json = excluded.think_timing_json,
             processing_started_ms = excluded.processing_started_ms,
             processing_completed_ms = excluded.processing_completed_ms,
             processing_elapsed_ms = excluded.processing_elapsed_ms,
             processing_llm_elapsed_ms = excluded.processing_llm_elapsed_ms
         WHERE session_messages.role IS NOT excluded.role
            OR session_messages.message_id IS NOT excluded.message_id
            OR session_messages.content IS NOT excluded.content
            OR session_messages.model IS NOT excluded.model
            OR session_messages.think_timing_json IS NOT excluded.think_timing_json
            OR session_messages.processing_started_ms IS NOT excluded.processing_started_ms
            OR session_messages.processing_completed_ms IS NOT excluded.processing_completed_ms
            OR session_messages.processing_elapsed_ms IS NOT excluded.processing_elapsed_ms
            OR session_messages.processing_llm_elapsed_ms IS NOT excluded.processing_llm_elapsed_ms",
    )?;
    for (seq_no, message) in session.messages.iter().enumerate() {
        let think_timing_json = if message.think_timing.is_empty() {
            std::borrow::Cow::Borrowed("[]")
        } else {
            std::borrow::Cow::Owned(
                serde_json::to_string(&message.think_timing)
                    .context("serialize think timing JSON")?,
            )
        };
        let (
            processing_started_ms,
            processing_completed_ms,
            processing_elapsed_ms,
            processing_llm_elapsed_ms,
        ) = message_processing_values(message)?;
        let message_id = session.message_ids.get(seq_no).and_then(Option::as_deref);
        upsert.execute(params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            session.id,
            usize_to_i64(seq_no, "message seq_no")?,
            role_to_db(message.role),
            message_id,
            message.content,
            message.model,
            think_timing_json.as_ref(),
            processing_started_ms,
            processing_completed_ms,
            processing_elapsed_ms,
            processing_llm_elapsed_ms,
        ])?;
    }
    let mut trim_tail = transaction.prepare_cached(
        "DELETE FROM session_messages
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
           AND session_id = ?5 AND seq_no >= ?6",
    )?;
    trim_tail.execute(params![
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
        session.id,
        usize_to_i64(session.messages.len(), "message count")?,
    ])?;
    Ok(())
}

fn replace_session_calls(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    let mut upsert = transaction.prepare_cached(
        "INSERT INTO session_calls (
             platform_id, company_id, user_id, project_id, session_id, seq_no, payload_json, stream_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, seq_no) DO UPDATE SET
             payload_json = excluded.payload_json,
             stream_id = excluded.stream_id
         WHERE session_calls.payload_json IS NOT excluded.payload_json
            OR session_calls.stream_id IS NOT excluded.stream_id",
    )?;
    for (seq_no, payload) in session.calls.iter().enumerate() {
        let payload_json = serde_json::to_string(payload).context("serialize session call JSON")?;
        let stream_id = call_stream_id(payload)?;
        upsert.execute(params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            session.id,
            usize_to_i64(seq_no, "call seq_no")?,
            payload_json,
            stream_id,
        ])?;
    }
    let mut trim_tail = transaction.prepare_cached(
        "DELETE FROM session_calls
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
           AND session_id = ?5 AND seq_no >= ?6",
    )?;
    trim_tail.execute(params![
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
        session.id,
        usize_to_i64(session.calls.len(), "call count")?,
    ])?;
    Ok(())
}

fn replace_session_steps(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    if session.steps.is_empty() {
        let mut delete_all = transaction.prepare_cached(
            "DELETE FROM session_steps
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
               AND session_id = ?5",
        )?;
        delete_all.execute(scoped_id_params(scope, &session.id))?;
        return Ok(());
    }

    let existing_keys: Vec<(String, i64)> = {
        let mut query_existing = transaction.prepare_cached(
            "SELECT turn_id, step_index FROM session_steps
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
               AND session_id = ?5",
        )?;
        query_existing
            .query_map(scoped_id_params(scope, &session.id), |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };

    let mut incoming_keys = HashSet::with_capacity(session.steps.len());
    let mut upsert = transaction.prepare_cached(
        "INSERT INTO session_steps (
             platform_id, company_id, user_id, project_id, session_id, step_index, turn_id, started_ms,
             finished_ms, start_snapshot_path, finish_snapshot_path, usage_json, cost_usd,
             finish_reason, model, tool_timings_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, turn_id, step_index) DO UPDATE SET
             started_ms = excluded.started_ms,
             finished_ms = excluded.finished_ms,
             start_snapshot_path = excluded.start_snapshot_path,
             finish_snapshot_path = excluded.finish_snapshot_path,
             usage_json = excluded.usage_json,
             cost_usd = excluded.cost_usd,
             finish_reason = excluded.finish_reason,
             model = excluded.model,
             tool_timings_json = excluded.tool_timings_json
         WHERE session_steps.started_ms IS NOT excluded.started_ms
            OR session_steps.finished_ms IS NOT excluded.finished_ms
            OR session_steps.start_snapshot_path IS NOT excluded.start_snapshot_path
            OR session_steps.finish_snapshot_path IS NOT excluded.finish_snapshot_path
            OR session_steps.usage_json IS NOT excluded.usage_json
            OR session_steps.cost_usd IS NOT excluded.cost_usd
            OR session_steps.finish_reason IS NOT excluded.finish_reason
            OR session_steps.model IS NOT excluded.model
            OR session_steps.tool_timings_json IS NOT excluded.tool_timings_json",
    )?;
    for step in &session.steps {
        let turn_id = step.turn_id.as_deref().unwrap_or("");
        let step_index = i64::from(step.index);
        incoming_keys.insert((turn_id, step_index));
        let usage_json =
            serde_json::to_string(&step.usage).context("serialize token usage JSON")?;
        let tool_timings_json = if step.tool_timings.is_empty() {
            std::borrow::Cow::Borrowed("[]")
        } else {
            std::borrow::Cow::Owned(
                serde_json::to_string(&step.tool_timings)
                    .context("serialize step tool timings JSON")?,
            )
        };
        upsert.execute(params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            session.id,
            step_index,
            turn_id,
            to_i64(step.started_ms, "step started_ms")?,
            step.finished_ms.map(|value| to_i64(value, "step finished_ms")).transpose()?,
            step.start_snapshot_path,
            step.finish_snapshot_path,
            usage_json,
            step.cost_usd,
            step.finish_reason,
            step.model,
            tool_timings_json.as_ref(),
        ])?;
    }

    if !existing_keys.is_empty() {
        let mut delete_stale = transaction.prepare_cached(
            "DELETE FROM session_steps
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4
               AND session_id = ?5 AND turn_id = ?6 AND step_index = ?7",
        )?;
        for (turn_id, step_index) in &existing_keys {
            if !incoming_keys.contains(&(turn_id.as_str(), *step_index)) {
                delete_stale.execute(params![
                    scope.platform_id().as_ref(),
                    scope.company_id().as_ref(),
                    scope.user_id().as_ref(),
                    scope.project_id().as_ref(),
                    session.id,
                    turn_id,
                    step_index,
                ])?;
            }
        }
    }
    Ok(())
}

fn validate_raw_commit(
    session: &ChatSession,
    raw_artifacts: &[LlmRawArtifact],
    expected_finished_steps: &[LlmRawStepKey],
) -> Result<()> {
    let mut expected = HashSet::with_capacity(expected_finished_steps.len());
    for key in expected_finished_steps {
        validate_id("LLM raw turn id", key.turn_id())?;
        if !expected.insert((key.turn_id(), key.step_index())) {
            bail!(
                "duplicate expected LLM raw finished step: {}/{}",
                key.turn_id(),
                key.step_index()
            );
        }
        let has_finished_step = session.steps.iter().any(|step| {
            step.finished_ms.is_some()
                && step.index == key.step_index()
                && step.turn_id.as_deref() == Some(key.turn_id())
        });
        if !has_finished_step {
            bail!(
                "expected LLM raw finished step is absent from session snapshot: {}/{}",
                key.turn_id(),
                key.step_index()
            );
        }
    }

    let mut actual = HashSet::new();
    for artifact in raw_artifacts {
        validate_id("LLM raw turn id", &artifact.context.turn_id)?;
        if artifact.context.session_id != session.id {
            bail!("LLM raw artifact session_id does not match the UI snapshot");
        }
        for round in &artifact.rounds {
            if round.turn_id != artifact.context.turn_id {
                bail!("LLM raw round turn_id does not match its context");
            }
            if !actual.insert((round.turn_id.as_str(), round.step_index)) {
                bail!("duplicate LLM raw artifact round: {}/{}", round.turn_id, round.step_index);
            }
        }
    }

    for key in &expected {
        if !actual.contains(key) {
            bail!("missing LLM raw artifact for finished step: {}/{}", key.0, key.1);
        }
    }
    for key in &actual {
        if !expected.contains(key) {
            bail!("LLM raw artifact has no expected finished step: {}/{}", key.0, key.1);
        }
    }
    Ok(())
}

fn upsert_session_llm_raw_artifacts(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    raw_artifacts: &[LlmRawArtifact],
) -> Result<()> {
    for artifact in raw_artifacts {
        upsert_session_llm_raw_turn(transaction, scope, &artifact.context)?;
        for round in &artifact.rounds {
            upsert_session_llm_raw_round(transaction, scope, &artifact.context.session_id, round)?;
        }
    }
    Ok(())
}

fn upsert_session_llm_raw_turn(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    context: &LlmRawTurnContext,
) -> Result<()> {
    let mut statement = transaction.prepare_cached(
        "INSERT INTO session_llm_raw_turns (
             platform_id, company_id, user_id, project_id, session_id, turn_id, model_json, system_json,
             tools_json, initial_request_config_json, initial_provider_messages_json,
             initial_message_sources_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, turn_id) DO UPDATE SET
             model_json = excluded.model_json,
             system_json = excluded.system_json,
             tools_json = excluded.tools_json,
             initial_request_config_json = excluded.initial_request_config_json,
             initial_provider_messages_json = excluded.initial_provider_messages_json,
             initial_message_sources_json = excluded.initial_message_sources_json",
    )?;
    statement.execute(params![
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
        context.session_id,
        context.turn_id,
        serde_json::to_string(&context.model)?,
        serde_json::to_string(&context.system)?,
        serde_json::to_string(&context.tools)?,
        serde_json::to_string(&context.initial_request_config)?,
        serde_json::to_string(&context.initial_provider_messages)?,
        serde_json::to_string(&context.initial_message_sources)?,
    ])?;
    Ok(())
}

fn upsert_session_llm_raw_round(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session_id: &str,
    round: &LlmRawRound,
) -> Result<()> {
    let mut statement = transaction.prepare_cached(
        "INSERT INTO session_llm_raw_rounds (
             platform_id, company_id, user_id, project_id, session_id, turn_id, step_index,
             provider_message_prefix_len, provider_message_suffix_json, message_source_suffix_json,
             system_delta_json, tools_delta_json, request_config_delta_json, output_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, turn_id, step_index)
             DO UPDATE SET
                 provider_message_prefix_len = excluded.provider_message_prefix_len,
                 provider_message_suffix_json = excluded.provider_message_suffix_json,
                 message_source_suffix_json = excluded.message_source_suffix_json,
                 system_delta_json = excluded.system_delta_json,
                 tools_delta_json = excluded.tools_delta_json,
                 request_config_delta_json = excluded.request_config_delta_json,
                 output_json = excluded.output_json",
    )?;
    statement.execute(params![
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
        session_id,
        round.turn_id,
        i64::from(round.step_index),
        usize_to_i64(round.provider_message_prefix_len, "LLM raw provider message prefix length")?,
        serde_json::to_string(&round.provider_message_suffix)?,
        serde_json::to_string(&round.message_source_suffix)?,
        round.system_delta.as_ref().map(serde_json::to_string).transpose()?,
        round.tools_delta.as_ref().map(serde_json::to_string).transpose()?,
        round.request_config_delta.as_ref().map(serde_json::to_string).transpose()?,
        serde_json::to_string(&round.output)?,
    ])?;
    Ok(())
}

fn validate_session_message_delta(delta: &SessionMessageDelta) -> Result<()> {
    validate_id("session id", &delta.session_id)?;
    if delta.updated_ms < delta.expected_updated_ms {
        bail!(
            "session message delta updated_ms {} is older than expected version {}",
            delta.updated_ms,
            delta.expected_updated_ms
        );
    }
    let mut seq_nos = HashSet::with_capacity(delta.upserts.len());
    for record in &delta.upserts {
        if !seq_nos.insert(record.seq_no) {
            bail!("duplicate session message seq_no in delta: {}", record.seq_no);
        }
        if let Some(message_id) = record.message_id.as_deref() {
            validate_id("message id", message_id)?;
        }
    }
    Ok(())
}

fn resulting_message_count(
    current_count: u64,
    truncate_after: Option<u64>,
    upserts: &[SessionMessageRecord],
) -> Result<u64> {
    let base_count = truncate_after
        .map(|boundary| current_count.min(boundary.saturating_add(1)))
        .unwrap_or(current_count);
    let mut appended = upserts
        .iter()
        .map(|record| record.seq_no)
        .filter(|seq_no| *seq_no >= base_count)
        .collect::<Vec<_>>();
    appended.sort_unstable();
    for (offset, seq_no) in appended.iter().enumerate() {
        let expected = base_count
            .checked_add(u64::try_from(offset).context("session message delta size overflow")?)
            .context("session message count overflow")?;
        if *seq_no != expected {
            return Err(SessionMessageDeltaError::Conflict(format!(
                "session message delta would create a seq_no gap at {expected}"
            ))
            .into());
        }
    }
    base_count
        .checked_add(u64::try_from(appended.len()).context("session message delta size overflow")?)
        .context("session message count overflow")
}

fn load_session_message_page_sqlite(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
    before_seq_no: Option<u64>,
    limit: usize,
) -> Result<SessionMessagePage> {
    let fetch_limit = limit.checked_add(1).context("session message page limit overflow")?;
    let fetch_limit = usize_to_i64(fetch_limit, "session message page limit")?;
    let before_seq_no =
        before_seq_no.map(|value| to_i64(value, "session message page boundary")).transpose()?;
    let sql = if before_seq_no.is_some() {
        "SELECT seq_no, message_id, role, content, model, think_timing_json,
                processing_started_ms, processing_completed_ms, processing_elapsed_ms,
                processing_llm_elapsed_ms
         FROM session_messages
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5
           AND seq_no < ?6
         ORDER BY seq_no DESC LIMIT ?7"
    } else {
        "SELECT seq_no, message_id, role, content, model, think_timing_json,
                processing_started_ms, processing_completed_ms, processing_elapsed_ms,
                processing_llm_elapsed_ms
         FROM session_messages
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5
         ORDER BY seq_no DESC LIMIT ?6"
    };
    let mut statement = connection.prepare_cached(sql)?;
    let mut rows = match before_seq_no {
        Some(before) => statement.query(params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            session_id,
            before,
            fetch_limit
        ])?,
        None => statement.query(params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            session_id,
            fetch_limit
        ])?,
    };
    let mut records = Vec::with_capacity(limit.saturating_add(1));
    while let Some(row) = rows.next()? {
        records.push(sqlite_message_record(row, session_id)?);
    }
    let has_more = records.len() > limit;
    records.truncate(limit);
    records.reverse();
    Ok(SessionMessagePage { records, has_more })
}

fn sqlite_message_record(
    row: &rusqlite::Row<'_>,
    session_id: &str,
) -> Result<SessionMessageRecord> {
    let seq_no = from_i64(row.get(0)?, "message seq_no")?;
    let role: String = row.get(2)?;
    let think_timing_json: String = row.get(5)?;
    let processing_started_ms: Option<i64> = row.get(6)?;
    let processing_completed_ms: Option<i64> = row.get(7)?;
    let processing_elapsed_ms: Option<i64> = row.get(8)?;
    let processing_llm_elapsed_ms: Option<i64> = row.get(9)?;
    let processing_timing = match (processing_started_ms, processing_completed_ms) {
        (None, None) => None,
        (Some(started_ms), completed_ms) => Some(ProcessingTiming {
            started_ms: from_i64(started_ms, "message processing started_ms")?,
            completed_ms: completed_ms
                .map(|value| from_i64(value, "message processing completed_ms"))
                .transpose()?,
            processing_elapsed_ms: processing_elapsed_ms
                .map(|value| from_i64(value, "message processing elapsed_ms"))
                .transpose()?,
            llm_elapsed_ms: processing_llm_elapsed_ms
                .map(|value| from_i64(value, "message processing llm_elapsed_ms"))
                .transpose()?,
        }),
        (None, Some(_)) => {
            bail!("session message processing completed_ms exists without started_ms: {session_id}")
        }
    };
    Ok(SessionMessageRecord {
        seq_no,
        message_id: row.get(1)?,
        message: ChatMessage {
            role: role_from_db(&role)?,
            content: row.get(3)?,
            model: row.get(4)?,
            think_timing: serde_json::from_str(&think_timing_json).with_context(|| {
                format!("parse session message think timing JSON: {session_id}")
            })?,
            processing_timing,
        },
    })
}

fn apply_session_message_delta_sqlite(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    delta: &SessionMessageDelta,
) -> Result<SessionMessageDeltaResult> {
    let (stored_updated_ms, stored_message_count) = transaction
        .query_row(
            "SELECT updated_ms, message_count FROM session_index
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
            scoped_id_params(scope, &delta.session_id),
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()?
        .ok_or(SessionMessageDeltaError::NotFound)?;
    let stored_updated_ms = from_i64(stored_updated_ms, "session updated_ms")?;
    if stored_updated_ms != delta.expected_updated_ms {
        return Err(SessionMessageDeltaError::Conflict(format!(
            "stale session message delta for {}: expected updated_ms {}, stored updated_ms {}",
            delta.session_id, delta.expected_updated_ms, stored_updated_ms
        ))
        .into());
    }
    let message_count = resulting_message_count(
        from_i64(stored_message_count, "session message_count")?,
        delta.truncate_after,
        &delta.upserts,
    )?;

    history::validate_sqlite_delta(transaction, scope, delta)?;
    let truncated_rows = if let Some(boundary) = delta.truncate_after {
        let bindings = params![
            scope.platform_id().as_ref(),
            scope.company_id().as_ref(),
            scope.user_id().as_ref(),
            scope.project_id().as_ref(),
            delta.session_id,
            to_i64(boundary, "message truncate boundary")?
        ];
        transaction.execute(collaboration::DETACH_TRUNCATED, bindings)?;
        transaction.execute(
            "DELETE FROM session_messages
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5
               AND seq_no > ?6",
            bindings,
        )?
    } else {
        0
    };
    for record in &delta.upserts {
        upsert_session_message_sqlite(transaction, scope, &delta.session_id, record)?;
    }
    let mut last_content_stmt = transaction.prepare_cached(
        "SELECT substr(content, 1, 240) FROM session_messages
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5
         ORDER BY seq_no DESC LIMIT 1",
    )?;
    let last_content: Option<String> = last_content_stmt
        .query_row(scoped_id_params(scope, &delta.session_id), |row| row.get::<_, String>(0))
        .optional()?
        .map(|content| truncate_last_content(&content));
    let mut update_index = transaction.prepare_cached(
        "UPDATE session_index SET updated_ms = ?6, message_count = ?7, last_content = ?8
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
    )?;
    update_index.execute(params![
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
        delta.session_id,
        to_i64(delta.updated_ms, "session updated_ms")?,
        to_i64(message_count, "session message_count")?,
        last_content
    ])?;
    Ok(SessionMessageDeltaResult { upserted_rows: delta.upserts.len(), truncated_rows })
}

fn upsert_session_message_sqlite(
    transaction: &Transaction<'_>,
    scope: &ProjectScope,
    session_id: &str,
    record: &SessionMessageRecord,
) -> Result<()> {
    let message = &record.message;
    let think_timing_json = if message.think_timing.is_empty() {
        std::borrow::Cow::Borrowed("[]")
    } else {
        std::borrow::Cow::Owned(serde_json::to_string(&message.think_timing)?)
    };
    let (started, completed, elapsed, llm_elapsed) = message_processing_values(message)?;
    let mut statement = transaction.prepare_cached(
        "INSERT INTO session_messages (
             platform_id, company_id, user_id, project_id, session_id, seq_no, role, message_id,
             content, model, think_timing_json, processing_started_ms, processing_completed_ms,
             processing_elapsed_ms, processing_llm_elapsed_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, seq_no) DO UPDATE SET
             role = excluded.role, message_id = excluded.message_id, content = excluded.content,
             model = excluded.model, think_timing_json = excluded.think_timing_json,
             processing_started_ms = excluded.processing_started_ms,
             processing_completed_ms = excluded.processing_completed_ms,
             processing_elapsed_ms = excluded.processing_elapsed_ms,
             processing_llm_elapsed_ms = excluded.processing_llm_elapsed_ms",
    )?;
    statement.execute(params![
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
        session_id,
        to_i64(record.seq_no, "message seq_no")?,
        role_to_db(message.role),
        record.message_id,
        message.content,
        message.model,
        think_timing_json.as_ref(),
        started,
        completed,
        elapsed,
        llm_elapsed
    ])?;
    Ok(())
}

type MessageProcessingValues = (Option<i64>, Option<i64>, Option<i64>, Option<i64>);

fn message_processing_values(message: &ChatMessage) -> Result<MessageProcessingValues> {
    let Some(timing) = message.processing_timing.as_ref() else {
        return Ok((None, None, None, None));
    };
    Ok((
        Some(to_i64(timing.started_ms, "message processing started_ms")?),
        timing
            .completed_ms
            .map(|value| to_i64(value, "message processing completed_ms"))
            .transpose()?,
        timing
            .processing_elapsed_ms
            .map(|value| to_i64(value, "message processing elapsed_ms"))
            .transpose()?,
        timing
            .llm_elapsed_ms
            .map(|value| to_i64(value, "message processing llm_elapsed_ms"))
            .transpose()?,
    ))
}

fn load_session_from_connection(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Option<ChatSession>> {
    let header = connection
        .query_row(
            "SELECT title, created_ms, updated_ms FROM session_index
             WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5",
            scoped_id_params(scope, session_id),
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)),
        )
        .optional()?;
    let Some((title, created_ms, updated_ms)) = header else {
        return Ok(None);
    };

    let (messages, message_ids) = load_messages(connection, scope, session_id)?;
    let calls = load_calls(connection, scope, session_id)?;
    let steps = load_steps(connection, scope, session_id)?;
    Ok(Some(ChatSession {
        id: session_id.to_owned(),
        title,
        messages,
        message_ids,
        calls,
        steps,
        created_ms: from_i64(created_ms, "session created_ms")?,
        updated_ms: from_i64(updated_ms, "session updated_ms")?,
    }))
}

fn load_messages(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<(Vec<ChatMessage>, Vec<Option<String>>)> {
    let mut statement = connection.prepare_cached(
        "SELECT role, message_id, content, think_timing_json, model,
                processing_started_ms, processing_completed_ms, processing_elapsed_ms,
                processing_llm_elapsed_ms
         FROM session_messages
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5
         ORDER BY seq_no",
    )?;
    let mut rows = statement.query(scoped_id_params(scope, session_id))?;
    let mut messages = Vec::new();
    let mut message_ids = Vec::new();
    while let Some(row) = rows.next()? {
        let role: String = row.get(0)?;
        let think_timing_json: String = row.get(3)?;
        let processing_started_ms: Option<i64> = row.get(5)?;
        let processing_completed_ms: Option<i64> = row.get(6)?;
        let processing_elapsed_ms: Option<i64> = row.get(7)?;
        let processing_llm_elapsed_ms: Option<i64> = row.get(8)?;
        let processing_timing = match (processing_started_ms, processing_completed_ms) {
            (None, None) => None,
            (Some(started_ms), completed_ms) => Some(ProcessingTiming {
                started_ms: from_i64(started_ms, "message processing started_ms")?,
                completed_ms: completed_ms
                    .map(|value| from_i64(value, "message processing completed_ms"))
                    .transpose()?,
                processing_elapsed_ms: processing_elapsed_ms
                    .map(|value| from_i64(value, "message processing elapsed_ms"))
                    .transpose()?,
                llm_elapsed_ms: processing_llm_elapsed_ms
                    .map(|value| from_i64(value, "message processing llm_elapsed_ms"))
                    .transpose()?,
            }),
            (None, Some(_)) => bail!(
                "session message processing completed_ms exists without started_ms: {session_id}"
            ),
        };
        message_ids.push(row.get(1)?);
        messages.push(ChatMessage {
            role: role_from_db(&role)?,
            content: row.get(2)?,
            model: row.get(4)?,
            think_timing: serde_json::from_str::<Vec<ThinkTiming>>(&think_timing_json)
                .with_context(|| {
                    format!("parse session message think timing JSON: {session_id}")
                })?,
            processing_timing,
        });
    }
    Ok((messages, message_ids))
}

fn load_calls(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Vec<serde_json::Value>> {
    let mut statement = connection.prepare_cached(
        "SELECT payload_json FROM session_calls
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5
         ORDER BY seq_no",
    )?;
    let mut rows = statement.query(scoped_id_params(scope, session_id))?;
    let mut calls = Vec::new();
    while let Some(row) = rows.next()? {
        let payload_json: String = row.get(0)?;
        calls.push(
            serde_json::from_str(&payload_json)
                .with_context(|| format!("parse session call payload JSON: {session_id}"))?,
        );
    }
    Ok(calls)
}

fn load_steps(
    connection: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Vec<ChatSessionStep>> {
    let mut statement = connection.prepare_cached(
        "SELECT step_index, turn_id, started_ms, finished_ms, start_snapshot_path, finish_snapshot_path,
                usage_json, cost_usd, finish_reason, model, tool_timings_json
         FROM session_steps
         WHERE platform_id = ?1 AND company_id = ?2 AND user_id = ?3 AND project_id = ?4 AND session_id = ?5
         ORDER BY step_index",
    )?;
    let mut rows = statement.query(scoped_id_params(scope, session_id))?;
    let mut steps = Vec::new();
    while let Some(row) = rows.next()? {
        let usage_json: String = row.get(6)?;
        let tool_timings_json: String = row.get(10)?;
        let finished_ms: Option<i64> = row.get(3)?;
        let turn_id: String = row.get(1)?;
        steps.push(ChatSessionStep {
            index: u32::try_from(row.get::<_, i64>(0)?).context("read session step_index")?,
            turn_id: (!turn_id.is_empty()).then_some(turn_id),
            started_ms: from_i64(row.get(2)?, "step started_ms")?,
            finished_ms: finished_ms
                .map(|value| from_i64(value, "step finished_ms"))
                .transpose()?,
            start_snapshot_path: row.get(4)?,
            finish_snapshot_path: row.get(5)?,
            usage: serde_json::from_str::<TokenUsage>(&usage_json)
                .with_context(|| format!("parse session step usage JSON: {session_id}"))?,
            cost_usd: row.get(7)?,
            finish_reason: row.get(8)?,
            model: row.get(9)?,
            tool_timings: serde_json::from_str::<Vec<ToolTiming>>(&tool_timings_json)
                .with_context(|| format!("parse session step tool timings JSON: {session_id}"))?,
        });
    }
    Ok(steps)
}

fn parse_agent_info(
    info_json: &str,
    expected_project_id: &str,
    session_id: &str,
) -> Result<AgentSessionInfo> {
    let info = serde_json::from_str::<AgentSessionInfo>(info_json)
        .with_context(|| format!("parse agent session info JSON: {session_id}"))?;
    if info.id != session_id {
        bail!("agent session JSON id does not match stored session id: {session_id}");
    }
    if info.project_id != expected_project_id {
        bail!("agent session JSON project id does not match stored project scope: {session_id}");
    }
    Ok(info)
}

const MAX_SESSION_LAST_CONTENT_CHARS: usize = 240;

fn truncate_last_content(content: &str) -> String {
    match content.char_indices().nth(MAX_SESSION_LAST_CONTENT_CHARS) {
        Some((byte_idx, _)) => content[..byte_idx].to_owned(),
        None => content.to_owned(),
    }
}

fn call_stream_id(payload: &serde_json::Value) -> Result<Option<i64>> {
    payload
        .get("stream_id")
        .and_then(serde_json::Value::as_u64)
        .filter(|&id| id > 0)
        .map(|id| to_i64(id, "call stream_id"))
        .transpose()
}

fn session_last_content(messages: &[ChatMessage]) -> Option<String> {
    messages.iter().rev().find_map(|message| {
        (!message.content.trim().is_empty()).then(|| truncate_last_content(&message.content))
    })
}

fn role_to_db(role: ChatRole) -> &'static str {
    match role {
        ChatRole::User => "user",
        ChatRole::Assistant => "assistant",
        ChatRole::System => "system",
        ChatRole::Developer => "developer",
        ChatRole::Tool => "tool",
    }
}

fn role_from_db(role: &str) -> Result<ChatRole> {
    match role {
        "user" => Ok(ChatRole::User),
        "assistant" => Ok(ChatRole::Assistant),
        "system" => Ok(ChatRole::System),
        "developer" => Ok(ChatRole::Developer),
        "tool" => Ok(ChatRole::Tool),
        _ => bail!("invalid stored session message role: {role}"),
    }
}

fn validate_id(field: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        bail!("{field} must not be empty");
    }
    Ok(())
}

fn to_i64(value: u64, field: &str) -> Result<i64> {
    i64::try_from(value).with_context(|| format!("{field} exceeds database BIGINT range"))
}

fn usize_to_i64(value: usize, field: &str) -> Result<i64> {
    i64::try_from(value).with_context(|| format!("{field} exceeds database BIGINT range"))
}

fn from_i64(value: i64, field: &str) -> Result<u64> {
    u64::try_from(value).with_context(|| format!("{field} is negative"))
}

fn from_i64_usize(value: i64, field: &str) -> Result<usize> {
    usize::try_from(value).with_context(|| format!("{field} is negative or too large"))
}

fn scope_params(scope: &ProjectScope) -> (&str, &str, &str, &str) {
    (
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
    )
}

fn scoped_id_params<'a>(
    scope: &'a ProjectScope,
    id: &'a str,
) -> (&'a str, &'a str, &'a str, &'a str, &'a str) {
    (
        scope.platform_id().as_ref(),
        scope.company_id().as_ref(),
        scope.user_id().as_ref(),
        scope.project_id().as_ref(),
        id,
    )
}

fn foreign_worktree_directory(json: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    value
        .get("directory")
        .and_then(serde_json::Value::as_str)
        .filter(|directory| !directory.trim().is_empty())
        .map(str::to_owned)
        .context("Foreign session workspace is unavailable")
}

fn session_call_sequence(records: &[(i64, String)], stream: u64) -> Result<i64> {
    let mut matching = None;
    let mut next = 0;
    for (seq, json) in records {
        if *seq < 0 {
            bail!("negative session call sequence");
        }
        next = next.max(seq.checked_add(1).context("session call sequence overflow")?);
        let value: serde_json::Value =
            serde_json::from_str(json).context("parse stored session call")?;
        if stream != 0 && value.get("stream_id").and_then(serde_json::Value::as_u64) == Some(stream)
        {
            matching = Some(*seq);
        }
    }
    Ok(matching.unwrap_or(next))
}

fn validate_history_replacement(
    stored: Option<&ChatSession>,
    expected: &ChatSession,
) -> Result<()> {
    let stored = stored.ok_or(SessionMessageDeltaError::NotFound)?;
    if serde_json::to_value(stored)? != serde_json::to_value(expected)? {
        return Err(SessionMessageDeltaError::Conflict(
            "session history changed: reload history before replacing".to_string(),
        )
        .into());
    }
    Ok(())
}
