mod collaboration;

use std::collections::{HashMap, HashSet};

use ::postgres::{GenericClient, Row};
use anyhow::{Context, Result, bail};
use session_info::Info as AgentSessionInfo;
use session_ui_types::{
    ChatMessage, ChatSession, ChatSessionMeta, ChatSessionStep, ProcessingTiming,
    SessionMessageDelta, SessionMessagePage, SessionMessageRecord, SessionTodoItem, ThinkTiming,
    TokenUsage, ToolTiming,
};
use {
    vw_api_transport::id::ProjectId, vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
};

use super::{
    FirstResponseCommit, LlmRawArtifact, LlmRawRound, LlmRawTurnContext, SessionMessageDeltaError,
    SessionMessageDeltaResult, call_stream_id, complete_first_response, first_response_preview,
    from_i64, from_i64_usize, message_processing_values, parse_agent_info, pending_agent_info,
    protect_agent_snapshot, resulting_message_count, reuse_session, role_from_db, role_to_db,
    session_last_content, to_i64, truncate_last_content, update_existing_info, usize_to_i64,
    validate_session_message_delta,
};
use agent_database::GlobalDatabase;

macro_rules! scope_params {
    ($scope:expr) => {
        &[
            &$scope.platform_id().as_ref(),
            &$scope.company_id().as_ref(),
            &$scope.user_id().as_ref(),
            &$scope.project_id().as_ref(),
        ]
    };
}

macro_rules! scoped_id_params {
    ($scope:expr, $id:expr) => {
        &[
            &$scope.platform_id().as_ref(),
            &$scope.company_id().as_ref(),
            &$scope.user_id().as_ref(),
            &$scope.project_id().as_ref(),
            &$id,
        ]
    };
}

pub(super) const SESSION_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS session_index (
    platform_id TEXT NOT NULL CHECK (trim(platform_id) <> ''),
    company_id TEXT NOT NULL CHECK (trim(company_id) <> ''),
    user_id TEXT NOT NULL DEFAULT '0' CHECK (trim(user_id) <> ''),
    project_id TEXT NOT NULL CHECK (trim(project_id) <> ''),
    session_id TEXT NOT NULL CHECK (trim(session_id) <> ''),
    title TEXT NOT NULL,
    created_ms BIGINT NOT NULL,
    updated_ms BIGINT NOT NULL,
    message_count BIGINT NOT NULL,
    call_count BIGINT NOT NULL,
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
    seq_no BIGINT NOT NULL,
    role TEXT NOT NULL,
    message_id TEXT,
    content TEXT NOT NULL,
    model TEXT,
    think_timing_json TEXT NOT NULL,
    processing_started_ms BIGINT,
    processing_completed_ms BIGINT,
    processing_elapsed_ms BIGINT,
    processing_llm_elapsed_ms BIGINT,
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
    seq_no BIGINT NOT NULL,
    payload_json TEXT NOT NULL,
    stream_id BIGINT,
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
    step_index BIGINT NOT NULL,
    turn_id TEXT NOT NULL DEFAULT '',
    started_ms BIGINT NOT NULL,
    finished_ms BIGINT,
    start_snapshot_path TEXT,
    finish_snapshot_path TEXT,
    usage_json TEXT NOT NULL,
    cost_usd DOUBLE PRECISION,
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
    order_no BIGINT NOT NULL,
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
    step_index BIGINT NOT NULL,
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
    step_index BIGINT NOT NULL,
    provider_message_prefix_len BIGINT NOT NULL,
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
    updated_ms BIGINT NOT NULL,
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
pub(super) struct PostgresSessionStore {
    database: GlobalDatabase,
}

impl PostgresSessionStore {
    pub(super) fn ensure_native_session_index(
        &self,
        scope: &ProjectScope,
        info: &AgentSessionInfo,
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if first_response_state(&mut transaction, scope, &info.id)?.as_deref() == Some("deleted") {
            bail!("session was deleted");
        }
        transaction.execute(
            "INSERT INTO session_index (platform_id, company_id, user_id, project_id, session_id, title, created_ms, updated_ms, message_count, call_count, last_content)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 0, 0, '')
             ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO NOTHING",
            &[&scope.platform_id().as_ref(), &scope.company_id().as_ref(), &scope.user_id().as_ref(), &scope.project_id().as_ref(), &info.id, &info.title,
                &to_i64(info.time.created, "agent session created_ms")?, &to_i64(info.time.updated, "agent session updated_ms")?],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn write_dynamic_tools(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        version: i64,
        payload: &str,
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        let changed = transaction.execute(
            "INSERT INTO session_dynamic_tools (platform_id, company_id, user_id, project_id, session_id, version, specs_json)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (platform_id, company_id, user_id, project_id, session_id)
             DO UPDATE SET version=excluded.version, specs_json=excluded.specs_json
             WHERE session_dynamic_tools.version < excluded.version",
            &[&scope.platform_id().as_ref(), &scope.company_id().as_ref(), &scope.user_id().as_ref(), &scope.project_id().as_ref(), &session_id, &version, &payload],
        )?;
        if changed != 1 {
            bail!("stale persistent dynamic tool catalog version");
        }
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn load_dynamic_tools(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<String>> {
        let mut connection = self.database.connect_postgres()?;
        Ok(connection.query_opt(
            "SELECT specs_json FROM session_dynamic_tools WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4 AND session_id=$5",
            scoped_id_params!(scope, session_id),
        )?.map(|row| row.get(0)))
    }

    pub(super) fn new(database: GlobalDatabase) -> Result<Self> {
        database.initialize_postgres_schema(super::user_scope_migration::initialize_postgres)?;
        Ok(Self { database })
    }

    pub(super) fn persist_session_call(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        stream: u64,
        payload: &serde_json::Value,
        updated_ms: u64,
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if first_response_state(&mut transaction, scope, session_id)?.as_deref() == Some("deleted")
        {
            bail!("session was deleted");
        }
        let records = transaction.query(
            "SELECT seq_no,payload_json FROM session_calls WHERE platform_id=$1 AND company_id=$2 AND user_id=$3
             AND project_id=$4 AND session_id=$5 ORDER BY seq_no", scoped_id_params!(scope, session_id))?
            .iter().map(|row| Ok((row.try_get::<_,i64>(0)?,row.try_get::<_,String>(1)?)))
            .collect::<Result<Vec<_>>>()?;
        let seq = super::session_call_sequence(&records, stream)?;
        let time = to_i64(updated_ms, "call updated_ms")?;
        transaction.execute(
            "INSERT INTO session_index (platform_id,company_id,user_id,project_id,session_id,
             title,created_ms,updated_ms,message_count,call_count)
             VALUES ($1,$2,$3,$4,$5,'新会话',$6,$6,0,0) ON CONFLICT DO NOTHING",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &session_id,
                &time,
            ],
        )?;
        let json = serde_json::to_string(payload)?;
        let stored_stream =
            match (stream != 0).then(|| to_i64(stream, "call stream_id")).transpose()? {
                Some(stream_id) => Some(stream_id),
                None => call_stream_id(payload)?,
            };
        transaction.execute(
            "INSERT INTO session_calls (platform_id,company_id,user_id,project_id,session_id,seq_no,payload_json,stream_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
             ON CONFLICT (platform_id,company_id,user_id,project_id,session_id,seq_no)
             DO UPDATE SET payload_json=excluded.payload_json, stream_id=excluded.stream_id",
            &[&scope.platform_id().as_ref(),&scope.company_id().as_ref(),&scope.user_id().as_ref(),
                &scope.project_id().as_ref(),&session_id,&seq,&json,&stored_stream])?;
        transaction.execute(
            "UPDATE session_index SET updated_ms=GREATEST(updated_ms,$6),call_count=(
             SELECT COUNT(*) FROM session_calls WHERE platform_id=$1 AND company_id=$2 AND user_id=$3
             AND project_id=$4 AND session_id=$5)
             WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4 AND session_id=$5",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &session_id,
                &time,
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn save_session(&self, scope: &ProjectScope, session: &ChatSession) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction().context("begin PostgreSQL session save")?;
        lock_session_scope(&mut transaction, scope)?;
        super::history::validate_postgres_snapshot(&mut transaction, scope, session)?;
        upsert_session_header(&mut transaction, scope, session, session.calls.len())?;
        replace_session_messages(&mut transaction, scope, session)?;
        replace_session_calls(&mut transaction, scope, session)?;
        replace_session_steps(&mut transaction, scope, session)?;
        transaction.commit().context("commit PostgreSQL session save")?;
        Ok(())
    }

    pub(super) fn replace_session_ui_history(
        &self,
        scope: &ProjectScope,
        expected: &ChatSession,
        session: &ChatSession,
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        super::history::validate_postgres_snapshot(&mut transaction, scope, expected)?;
        let stored = load_session(&mut transaction, scope, &session.id)?;
        super::validate_history_replacement(stored.as_ref(), expected)?;
        let call_count = stored.as_ref().map_or(0, |chat| chat.calls.len());
        upsert_session_header(&mut transaction, scope, session, call_count)?;
        replace_session_messages(&mut transaction, scope, session)?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn save_session_ui_snapshot(
        &self,
        scope: &ProjectScope,
        session: &ChatSession,
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction =
            connection.transaction().context("begin PostgreSQL session UI snapshot save")?;
        lock_session_scope(&mut transaction, scope)?;
        super::history::validate_postgres_snapshot(&mut transaction, scope, session)?;
        let call_count = transaction
            .query_opt(
                "SELECT call_count FROM session_index
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
                scoped_id_params!(scope, &session.id),
            )?
            .map(|row| from_i64_usize(row.get(0), "session call_count"))
            .transpose()?
            .unwrap_or(session.calls.len());
        upsert_session_header(&mut transaction, scope, session, call_count)?;
        replace_session_messages(&mut transaction, scope, session)?;
        replace_session_steps(&mut transaction, scope, session)?;
        transaction.commit().context("commit PostgreSQL session UI snapshot save")?;
        Ok(())
    }

    pub(super) fn save_session_ui_content(
        &self,
        scope: &ProjectScope,
        session: &ChatSession,
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction =
            connection.transaction().context("begin PostgreSQL session UI content save")?;
        lock_session_scope(&mut transaction, scope)?;
        reject_stale_session_ui_content(&mut transaction, scope, session)?;
        super::history::validate_postgres_snapshot(&mut transaction, scope, session)?;
        let call_count = transaction
            .query_opt(
                "SELECT call_count FROM session_index
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
                scoped_id_params!(scope, &session.id),
            )?
            .map(|row| from_i64_usize(row.get(0), "session call_count"))
            .transpose()?
            .unwrap_or(session.calls.len());
        upsert_session_header(&mut transaction, scope, session, call_count)?;
        replace_session_messages(&mut transaction, scope, session)?;
        transaction.commit().context("commit PostgreSQL session UI content save")?;
        Ok(())
    }

    pub(super) fn commit_session_ui_snapshot(
        &self,
        scope: &ProjectScope,
        session: &ChatSession,
        raw_artifacts: &[LlmRawArtifact],
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction =
            connection.transaction().context("begin PostgreSQL session UI raw commit")?;
        lock_session_scope(&mut transaction, scope)?;
        commit_ui_snapshot(&mut transaction, scope, session, raw_artifacts)?;
        transaction.commit().context("commit PostgreSQL session UI raw commit")?;
        Ok(())
    }

    pub(super) fn load_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<ChatSession>> {
        let mut connection = self.database.connect_postgres()?;
        load_session(&mut *connection, scope, session_id)
    }

    pub(super) fn load_session_message_page(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        before_seq_no: Option<u64>,
        limit: usize,
    ) -> Result<SessionMessagePage> {
        let mut connection = self.database.connect_postgres()?;
        load_session_message_page_postgres(
            &mut *connection,
            scope,
            session_id,
            before_seq_no,
            limit,
        )
    }

    pub(super) fn apply_session_message_delta(
        &self,
        scope: &ProjectScope,
        delta: &SessionMessageDelta,
    ) -> Result<SessionMessageDeltaResult> {
        validate_session_message_delta(delta)
            .map_err(|error| SessionMessageDeltaError::Invalid(error.to_string()))?;
        let mut connection = self.database.connect_postgres()?;
        let mut transaction =
            connection.transaction().context("begin PostgreSQL session message delta")?;
        let result = apply_session_message_delta_postgres(&mut transaction, scope, delta)?;
        transaction.commit().context("commit PostgreSQL session message delta")?;
        Ok(result)
    }

    pub(super) fn load_session_any(
        &self,
        tenant: &TenantScope,
        session_id: &str,
    ) -> Result<Option<ChatSession>> {
        let mut connection = self.database.connect_postgres()?;
        let row = connection
            .query_opt(
                "SELECT project_id FROM session_index
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND session_id = $4
                 ORDER BY updated_ms DESC, project_id, session_id DESC
                 LIMIT 1",
                &[
                    &tenant.platform_id().as_ref(),
                    &tenant.company_id().as_ref(),
                    &tenant.user_id().as_ref(),
                    &session_id,
                ],
            )
            .context("find tenant PostgreSQL session project")?;
        let Some(row) = row else {
            return Ok(None);
        };
        let project_id: String = row.try_get(0).context("read PostgreSQL session project id")?;
        let scope = ProjectScope::new(tenant.clone(), ProjectId::from(project_id))?;
        load_session(&mut *connection, &scope, session_id)
    }

    pub(super) fn list_sessions(&self, scope: &ProjectScope) -> Result<Vec<ChatSessionMeta>> {
        let mut connection = self.database.connect_postgres()?;
        connection
            .query(
                "SELECT session_id, title, updated_ms, message_count, call_count,
                   CASE WHEN first_response_state = 'committed' THEN first_response_preview ELSE last_content END
                 FROM session_index
                 LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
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
                scope_params!(scope),
            )
            .context("list scoped PostgreSQL sessions")?
            .iter()
            .map(map_session_meta)
            .collect()
    }

    pub(super) fn load_session_meta(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        include_pending: bool,
    ) -> Result<Option<ChatSessionMeta>> {
        let mut connection = self.database.connect_postgres()?;
        connection
            .query_opt(
                "SELECT session_id, title, updated_ms, message_count, call_count,
                   CASE WHEN first_response_state = 'committed' THEN first_response_preview ELSE last_content END
                 FROM session_index
                 LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5
                   AND ((COALESCE(first_response_state, 'committed') = 'committed' OR (first_response_state = 'pending' AND EXISTS (
                           SELECT 1 FROM session_agent_sessions AS root
                           WHERE root.platform_id = session_index.platform_id
                             AND root.company_id = session_index.company_id
                             AND root.user_id = session_index.user_id
                             AND root.project_id = session_index.project_id
                             AND root.session_id = session_index.session_id
                             AND root.parent_id IS NULL)))
                        OR ($6 AND first_response_state = 'pending'))",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session_id,
                    &include_pending,
                ],
            )
            .context("load scoped PostgreSQL session metadata")?
            .as_ref()
            .map(map_session_meta)
            .transpose()
    }

    pub(super) fn replace_session_index(
        &self,
        scope: &ProjectScope,
        sessions: &[ChatSessionMeta],
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction =
            connection.transaction().context("begin PostgreSQL session index replacement")?;
        lock_session_scope(&mut transaction, scope)?;
        for session in sessions {
            if first_response_state(&mut transaction, scope, &session.id)?.is_some() {
                continue;
            }
            let updated_ms = to_i64(session.updated_ms, "session updated_ms")?;
            let message_count = usize_to_i64(session.message_count, "session message_count")?;
            let call_count = usize_to_i64(session.call_count, "session call_count")?;
            let last_content = session.last_content.as_deref().map(truncate_last_content);
            transaction
                .execute(
                    "INSERT INTO session_index (
                         platform_id, company_id, user_id, project_id, session_id, title, created_ms,
                         updated_ms, message_count, call_count, last_content
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO NOTHING",
                    &[
                        &scope.platform_id().as_ref(),
                        &scope.company_id().as_ref(),
                        &scope.user_id().as_ref(),
                        &scope.project_id().as_ref(),
                        &session.id,
                        &session.title,
                        &updated_ms,
                        &updated_ms,
                        &message_count,
                        &call_count,
                        &last_content,
                    ],
                )
                .context("insert scoped PostgreSQL session index row")?;
        }
        transaction.commit().context("commit PostgreSQL session index replacement")?;
        Ok(())
    }

    pub(super) fn delete_session(&self, scope: &ProjectScope, session_id: &str) -> Result<bool> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if let Some(state) = first_response_state(&mut transaction, scope, session_id)? {
            if state == "deleted" {
                return Ok(false);
            }
            delete_managed_session(&mut transaction, scope, session_id)?;
            transaction.commit()?;
            return Ok(true);
        }
        let changed = transaction.execute(
            "DELETE FROM session_index
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
               AND session_id = $5",
            scoped_id_params!(scope, session_id),
        )?;
        transaction.commit()?;
        Ok(changed == 1)
    }

    pub(super) fn save_session_todos(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        todos: &[SessionTodoItem],
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction =
            connection.transaction().context("begin PostgreSQL session todo replacement")?;
        transaction
            .execute(
                "DELETE FROM session_todos
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5",
                scoped_id_params!(scope, session_id),
            )
            .context("delete scoped PostgreSQL session todos")?;
        for (order_no, todo) in todos.iter().enumerate() {
            let order_no = usize_to_i64(order_no, "todo order_no")?;
            transaction
                .execute(
                    "INSERT INTO session_todos (
                         platform_id, company_id, user_id, project_id, session_id, order_no,
                         todo_id, content, status, priority
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    &[
                        &scope.platform_id().as_ref(),
                        &scope.company_id().as_ref(),
                        &scope.user_id().as_ref(),
                        &scope.project_id().as_ref(),
                        &session_id,
                        &order_no,
                        &todo.id,
                        &todo.content,
                        &todo.status,
                        &todo.priority,
                    ],
                )
                .context("insert scoped PostgreSQL session todo")?;
        }
        transaction.commit().context("commit PostgreSQL session todo replacement")?;
        Ok(())
    }

    pub(super) fn save_session_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        step_index: u32,
        payload: &serde_json::Value,
    ) -> Result<()> {
        let step_index = to_i64(step_index as u64, "step index")?;
        let payload_json = serde_json::to_string(payload)
            .context("serialize PostgreSQL LLM raw session step payload")?;
        self.database
            .connect_postgres()?
            .execute(
                "INSERT INTO session_step_llm_raw (
                     platform_id, company_id, user_id, project_id, session_id, step_index, payload_json
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, step_index)
                     DO UPDATE SET payload_json = EXCLUDED.payload_json",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session_id,
                    &step_index,
                    &payload_json,
                ],
            )
            .context("save PostgreSQL session llm raw step payload")?;
        Ok(())
    }

    pub(super) fn load_session_turn_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        turn_id: &str,
        step_index: u32,
    ) -> Result<Option<serde_json::Value>> {
        let mut connection = self.database.connect_postgres()?;
        let context = connection
            .query_opt(
                "SELECT model_json, system_json, tools_json, initial_request_config_json,
                        initial_provider_messages_json, initial_message_sources_json
                 FROM session_llm_raw_turns
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5 AND turn_id = $6",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session_id,
                    &turn_id,
                ],
            )?
            .map(|row| {
                Ok::<LlmRawTurnContext, anyhow::Error>(LlmRawTurnContext {
                    turn_id: turn_id.to_owned(),
                    session_id: session_id.to_owned(),
                    model: parse_raw_json(row.try_get(0)?, "turn model")?,
                    system: parse_raw_json(row.try_get(1)?, "turn system")?,
                    tools: parse_raw_json(row.try_get(2)?, "turn tools")?,
                    initial_request_config: parse_raw_json(
                        row.try_get(3)?,
                        "turn initial request config",
                    )?,
                    initial_provider_messages: parse_raw_json(
                        row.try_get(4)?,
                        "turn initial provider messages",
                    )?,
                    initial_message_sources: parse_raw_json(
                        row.try_get(5)?,
                        "turn initial message sources",
                    )?,
                })
            })
            .transpose()?;
        let Some(context) = context else {
            return Ok(None);
        };
        let rows = connection.query(
            "SELECT step_index, provider_message_prefix_len, provider_message_suffix_json,
                    message_source_suffix_json, system_delta_json, tools_delta_json,
                    request_config_delta_json, output_json
             FROM session_llm_raw_rounds
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
               AND session_id = $5 AND turn_id = $6 AND step_index <= $7
             ORDER BY step_index",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &session_id,
                &turn_id,
                &i64::from(step_index),
            ],
        )?;
        let rounds =
            rows.iter().map(|row| postgres_raw_round(row, turn_id)).collect::<Result<Vec<_>>>()?;
        if rounds.last().map(|round| round.step_index) != Some(step_index) {
            return Ok(None);
        }
        Ok(Some(LlmRawArtifact { context, rounds }.reconstruct_round(step_index)?))
    }

    pub(super) fn load_session_all_turn_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<HashMap<(String, u32), serde_json::Value>> {
        let mut connection = self.database.connect_postgres()?;
        let turn_rows = connection.query(
            "SELECT turn_id, model_json, system_json, tools_json, initial_request_config_json,
                    initial_provider_messages_json, initial_message_sources_json
             FROM session_llm_raw_turns
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
               AND session_id = $5",
            scoped_id_params!(scope, session_id),
        )?;
        let mut contexts = HashMap::with_capacity(turn_rows.len());
        for row in turn_rows {
            let turn_id: String = row.try_get(0)?;
            contexts.insert(
                turn_id.clone(),
                LlmRawTurnContext {
                    turn_id,
                    session_id: session_id.to_owned(),
                    model: parse_raw_json(row.try_get(1)?, "turn model")?,
                    system: parse_raw_json(row.try_get(2)?, "turn system")?,
                    tools: parse_raw_json(row.try_get(3)?, "turn tools")?,
                    initial_request_config: parse_raw_json(
                        row.try_get(4)?,
                        "turn initial request config",
                    )?,
                    initial_provider_messages: parse_raw_json(
                        row.try_get(5)?,
                        "turn initial provider messages",
                    )?,
                    initial_message_sources: parse_raw_json(
                        row.try_get(6)?,
                        "turn initial message sources",
                    )?,
                },
            );
        }
        if contexts.is_empty() {
            return Ok(HashMap::new());
        }
        let round_rows = connection.query(
            "SELECT turn_id, step_index, provider_message_prefix_len, provider_message_suffix_json,
                    message_source_suffix_json, system_delta_json, tools_delta_json,
                    request_config_delta_json, output_json
             FROM session_llm_raw_rounds
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
               AND session_id = $5
             ORDER BY turn_id, step_index",
            scoped_id_params!(scope, session_id),
        )?;
        let mut result = HashMap::with_capacity(round_rows.len());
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
            for (step_index, value) in
                (LlmRawArtifact { context, rounds }).reconstruct_all_rounds()?
            {
                out.insert((turn_id.clone(), step_index), value);
            }
            Ok(())
        };
        for row in &round_rows {
            let turn_id: String = row.try_get(0)?;
            if current_turn_id.as_deref() != Some(turn_id.as_str()) {
                if let Some(previous_turn) = current_turn_id.take() {
                    let rounds = std::mem::take(&mut current_rounds);
                    flush_turn(previous_turn, rounds, &mut contexts, &mut result)?;
                }
                current_turn_id = Some(turn_id.clone());
            }
            current_rounds.push(postgres_raw_round_at(row, &turn_id, 1)?);
        }
        if let Some(last_turn) = current_turn_id.take() {
            flush_turn(last_turn, current_rounds, &mut contexts, &mut result)?;
        }
        Ok(result)
    }

    pub(super) fn load_session_step_llm_raw(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        step_index: u32,
    ) -> Result<Option<serde_json::Value>> {
        let mut connection = self.database.connect_postgres()?;
        let turn_id = connection
            .query_opt(
                "SELECT turn_id FROM session_steps
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5 AND step_index = $6",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session_id,
                    &to_i64(step_index as u64, "step index")?,
                ],
            )?
            .map(|row| row.try_get::<_, Option<String>>(0))
            .transpose()?;
        if let Some(turn_id) = turn_id.flatten().filter(|turn_id| !turn_id.is_empty()) {
            return self.load_session_turn_step_llm_raw(scope, session_id, &turn_id, step_index);
        }
        let step_index = to_i64(step_index as u64, "step index")?;
        let row = connection
            .query_opt(
                "SELECT payload_json FROM session_step_llm_raw
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5 AND step_index = $6",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session_id,
                    &step_index,
                ],
            )
            .context("load PostgreSQL session llm raw step payload")?;
        row.map(|row| {
            let payload_json: String = row.try_get(0)?;
            serde_json::from_str(&payload_json).with_context(|| {
                format!("parse session llm raw step payload JSON: {session_id}/{step_index}")
            })
        })
        .transpose()
    }

    pub(super) fn load_session_llm_raw_step_indices(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Vec<u32>> {
        self.database
            .connect_postgres()?
            .query(
                "SELECT step_index FROM session_llm_raw_rounds
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5
                 UNION
                 SELECT step_index FROM session_step_llm_raw
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5
                 ORDER BY step_index",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session_id,
                ],
            )
            .context("load PostgreSQL session llm raw step indices")?
            .iter()
            .map(|row| {
                let step_index: i64 = row.try_get(0)?;
                u32::try_from(step_index).context("convert PostgreSQL LLM raw step index to u32")
            })
            .collect()
    }

    pub(super) fn load_session_todos(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Vec<SessionTodoItem>> {
        let mut connection = self.database.connect_postgres()?;
        connection
            .query(
                "SELECT todo_id, content, status, priority
                 FROM session_todos
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5
                 ORDER BY order_no, todo_id",
                scoped_id_params!(scope, session_id),
            )
            .context("load scoped PostgreSQL session todos")?
            .iter()
            .map(|row| {
                Ok(SessionTodoItem {
                    id: row.try_get(0)?,
                    content: row.try_get(1)?,
                    status: row.try_get(2)?,
                    priority: row.try_get(3)?,
                })
            })
            .collect()
    }

    pub(super) fn save_agent_session(
        &self,
        scope: &ProjectScope,
        info: &AgentSessionInfo,
    ) -> Result<()> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        let state = first_response_state(&mut transaction, scope, &info.id)?;
        let mut info = info.clone();
        let current = if state.is_some() {
            load_agent_info(&mut transaction, scope, &info.id)?
        } else {
            None
        };
        protect_agent_snapshot(state.as_deref(), current.as_ref(), &mut info)?;
        write_agent_info(&mut transaction, scope, &info)?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn update_agent_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        update: impl FnOnce(&mut AgentSessionInfo),
    ) -> Result<Option<AgentSessionInfo>> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        let Some(mut info) = load_agent_info(&mut transaction, scope, session_id)? else {
            return Ok(None);
        };
        let state = first_response_state(&mut transaction, scope, session_id)?;
        update_existing_info(scope, session_id, state.as_deref(), &mut info, update)?;
        write_agent_info(&mut transaction, scope, &info)?;
        if state.as_deref() == Some("committed") {
            write_index_title(&mut transaction, scope, session_id, &info.title)?;
        }
        transaction.commit()?;
        Ok(Some(info))
    }

    pub(super) fn reserve_pending_session(
        &self,
        scope: &ProjectScope,
        info: &AgentSessionInfo,
    ) -> Result<AgentSessionInfo> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if let Some(existing) = load_agent_info(&mut transaction, scope, &info.id)? {
            return reuse_session(existing, info);
        }
        let changed = transaction.execute(
            "INSERT INTO session_first_response
               (platform_id, company_id, user_id, project_id, session_id, first_response_state)
             VALUES ($1, $2, $3, $4, $5, 'pending')
             ON CONFLICT DO NOTHING",
            scoped_id_params!(scope, &info.id),
        )?;
        if changed != 1 {
            bail!("session reservation is no longer available");
        }
        let pending = pending_agent_info(info);
        transaction.execute(
            "INSERT INTO session_index (platform_id, company_id, user_id, project_id, session_id,
               title, created_ms, updated_ms, message_count, call_count)
             VALUES ($1, $2, $3, $4, $5, '', $6, $7, 0, 0)",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &pending.id,
                &to_i64(pending.time.created, "session created_ms")?,
                &to_i64(pending.time.updated, "session updated_ms")?,
            ],
        )?;
        write_agent_info(&mut transaction, scope, &pending)?;
        transaction.commit()?;
        Ok(pending)
    }

    pub(super) fn has_committed_first_response(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<bool> {
        let mut connection = self.database.connect_postgres()?;
        Ok(first_response_state(&mut *connection, scope, session_id)?.as_deref()
            == Some("committed"))
    }

    pub(super) fn commit_first_response(
        &self,
        scope: &ProjectScope,
        commit: FirstResponseCommit<'_>,
    ) -> Result<bool> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        let session = commit.snapshot;
        if first_response_state(&mut transaction, scope, &session.id)?.as_deref() != Some("pending")
        {
            return Ok(false);
        }
        let mut info = load_agent_info(&mut transaction, scope, &session.id)?
            .context("missing pending session metadata")?;
        complete_first_response(&mut info, &commit)?;
        commit_ui_snapshot(&mut transaction, scope, session, commit.raw_artifacts)?;
        write_agent_info(&mut transaction, scope, &info)?;
        write_index_title(&mut transaction, scope, &session.id, &info.title)?;
        transaction.execute(
            "UPDATE session_first_response SET first_response_state = 'committed',
               first_response_preview = $6
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &session.id,
                &first_response_preview(commit.preview),
            ],
        )?;
        transaction.commit()?;
        Ok(true)
    }

    pub(super) fn set_first_response_title(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        title: &str,
    ) -> Result<bool> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if first_response_state(&mut transaction, scope, session_id)?.as_deref()
            != Some("committed")
        {
            return Ok(false);
        }
        let Some(mut info) = load_agent_info(&mut transaction, scope, session_id)? else {
            return Ok(false);
        };
        if !info.title.is_empty() {
            return Ok(false);
        }
        info.title = title.to_owned();
        write_agent_info(&mut transaction, scope, &info)?;
        write_index_title(&mut transaction, scope, session_id, title)?;
        transaction.commit()?;
        Ok(true)
    }

    pub(super) fn discard_pending_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<bool> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if first_response_state(&mut transaction, scope, session_id)?.as_deref() != Some("pending")
        {
            return Ok(false);
        }
        delete_managed_session(&mut transaction, scope, session_id)?;
        transaction.commit()?;
        Ok(true)
    }

    pub(super) fn load_agent_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<Option<AgentSessionInfo>> {
        load_agent_info(&mut *self.database.connect_postgres()?, scope, session_id)
    }

    pub(super) fn load_agent_sessions(
        &self,
        scope: &ProjectScope,
    ) -> Result<Vec<AgentSessionInfo>> {
        let mut connection = self.database.connect_postgres()?;
        connection
            .query(
                "SELECT session_id, info_json FROM session_agent_sessions
                 LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND (COALESCE(first_response_state, 'committed') = 'committed' OR (first_response_state = 'pending' AND parent_id IS NULL))
                 ORDER BY updated_ms DESC, session_id DESC",
                scope_params!(scope),
            )
            .context("list scoped PostgreSQL agent sessions")?
            .iter()
            .map(|row| parse_agent_row(row, scope.project_id().as_ref()))
            .collect()
    }

    pub(super) fn load_agent_children(
        &self,
        scope: &ProjectScope,
        parent_id: &str,
    ) -> Result<Vec<AgentSessionInfo>> {
        self.database
            .connect_postgres()?
            .query(
                "SELECT session_id, info_json FROM session_agent_sessions
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND parent_id = $5
             ORDER BY updated_ms DESC, session_id DESC",
                scoped_id_params!(scope, parent_id),
            )?
            .iter()
            .map(|row| parse_agent_row(row, scope.project_id().as_ref()))
            .collect()
    }

    pub(super) fn load_agent_sessions_all(
        &self,
        tenant: &TenantScope,
    ) -> Result<Vec<AgentSessionInfo>> {
        let mut connection = self.database.connect_postgres()?;
        let rows = connection
            .query(
                "SELECT project_id, session_id, info_json FROM session_agent_sessions
                 LEFT JOIN session_first_response USING (platform_id, company_id, user_id, project_id, session_id)
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3
                   AND (COALESCE(first_response_state, 'committed') = 'committed' OR (first_response_state = 'pending' AND parent_id IS NULL))
                 ORDER BY updated_ms DESC, session_id DESC, project_id",
                &[&tenant.platform_id().as_ref(), &tenant.company_id().as_ref(), &tenant.user_id().as_ref()],
            )
            .context("list tenant PostgreSQL agent sessions")?;
        let mut seen = HashSet::new();
        let mut sessions = Vec::new();
        for row in rows {
            let project_id: String = row.try_get(0)?;
            let session_id: String = row.try_get(1)?;
            if seen.insert(session_id.clone()) {
                let info_json: String = row.try_get(2)?;
                sessions.push(parse_agent_info(&info_json, &project_id, &session_id)?);
            }
        }
        Ok(sessions)
    }

    pub(super) fn foreign_worktree_directories(&self, tenant: &TenantScope) -> Result<Vec<String>> {
        let mut connection = self.database.connect_postgres()?;
        let mut directories = connection
            .query(
                "SELECT info_json FROM session_agent_sessions
                     WHERE platform_id != $1 OR company_id != $2 OR user_id != $3",
                &[
                    &tenant.platform_id().as_ref(),
                    &tenant.company_id().as_ref(),
                    &tenant.user_id().as_ref(),
                ],
            )?
            .into_iter()
            .map(|row| super::foreign_worktree_directory(&row.try_get::<_, String>(0)?))
            .collect::<Result<Vec<_>>>()?;
        for row in connection.query(
            "SELECT worktree FROM projects WHERE platform_id != $1 OR company_id != $2",
            &[&tenant.platform_id().as_ref(), &tenant.company_id().as_ref()],
        )? {
            directories.push(row.try_get(0)?);
        }
        Ok(directories)
    }

    pub(super) fn load_agent_deletion_candidates(
        &self,
        tenant: &TenantScope,
    ) -> Result<Vec<AgentSessionInfo>> {
        self.database
            .connect_postgres()?
            .query(
                "SELECT project_id, session_id, info_json FROM session_agent_sessions
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 ORDER BY project_id, session_id",
                &[&tenant.platform_id().as_ref(), &tenant.company_id().as_ref(), &tenant.user_id().as_ref()],
            )?
            .into_iter()
            .map(|row| {
                parse_agent_info(
                    &row.try_get::<_, String>(2)?,
                    &row.try_get::<_, String>(0)?,
                    &row.try_get::<_, String>(1)?,
                )
            })
            .collect()
    }

    pub(super) fn load_agent_session_any(
        &self,
        tenant: &TenantScope,
        session_id: &str,
    ) -> Result<Option<AgentSessionInfo>> {
        let row = self
            .database
            .connect_postgres()?
            .query_opt(
                "SELECT project_id, info_json FROM session_agent_sessions
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND session_id = $4
                 ORDER BY updated_ms DESC, project_id
                 LIMIT 1",
                &[
                    &tenant.platform_id().as_ref(),
                    &tenant.company_id().as_ref(),
                    &tenant.user_id().as_ref(),
                    &session_id,
                ],
            )
            .context("load tenant PostgreSQL agent session")?;
        row.map(|row| {
            let project_id: String = row.try_get(0)?;
            let info_json: String = row.try_get(1)?;
            parse_agent_info(&info_json, &project_id, session_id)
        })
        .transpose()
    }

    pub(super) fn delete_agent_session_with_ui(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<bool> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if load_agent_info(&mut transaction, scope, session_id)?.is_none() {
            return Ok(false);
        }
        if first_response_state(&mut transaction, scope, session_id)?.is_some() {
            delete_managed_session(&mut transaction, scope, session_id)?;
        } else {
            transaction.execute(
                "DELETE FROM session_index
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
                scoped_id_params!(scope, session_id),
            )?;
            transaction.execute(
                "DELETE FROM session_agent_sessions
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
                scoped_id_params!(scope, session_id),
            )?;
        }
        transaction.commit()?;
        Ok(true)
    }

    pub(super) fn delete_agent_session(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<bool> {
        let mut connection = self.database.connect_postgres()?;
        let mut transaction = connection.transaction()?;
        lock_session_scope(&mut transaction, scope)?;
        if let Some(state) = first_response_state(&mut transaction, scope, session_id)? {
            if state == "deleted" {
                return Ok(false);
            }
            delete_managed_session(&mut transaction, scope, session_id)?;
            transaction.commit()?;
            return Ok(true);
        }
        let changed = transaction.execute(
            "DELETE FROM session_agent_sessions
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
               AND session_id = $5",
            scoped_id_params!(scope, session_id),
        )?;
        if changed == 1 {
            transaction.execute(
                super::collaboration::DELETE_AGENT_HISTORY,
                scoped_id_params!(scope, session_id),
            )?;
        }
        transaction.commit()?;
        Ok(changed == 1)
    }
}

fn lock_session_scope(
    client: &mut ::postgres::Transaction<'_>,
    scope: &ProjectScope,
) -> Result<()> {
    client.query_opt(
        "SELECT 1 FROM projects WHERE platform_id = $1 AND company_id = $2 AND project_id = $3
         FOR NO KEY UPDATE",
        &[
            &scope.platform_id().as_ref(),
            &scope.company_id().as_ref(),
            &scope.project_id().as_ref(),
        ],
    )?;
    Ok(())
}

fn first_response_state(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Option<String>> {
    Ok(client
        .query_opt(
            "SELECT first_response_state FROM session_first_response
         WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
            scoped_id_params!(scope, session_id),
        )?
        .map(|row| row.get(0)))
}

fn load_agent_info(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Option<AgentSessionInfo>> {
    let row = client
        .query_opt(
            "SELECT info_json FROM session_agent_sessions
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5",
            scoped_id_params!(scope, session_id),
        )
        .context("load scoped PostgreSQL agent session")?;
    row.map(|row| {
        let info_json: String = row.try_get(0)?;
        parse_agent_info(&info_json, scope.project_id().as_ref(), session_id)
    })
    .transpose()
}

fn write_agent_info(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    info: &AgentSessionInfo,
) -> Result<()> {
    client.execute(
        "INSERT INTO session_agent_sessions (
             platform_id, company_id, user_id, project_id, session_id, parent_id, updated_ms, info_json
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO UPDATE SET
             parent_id = excluded.parent_id,
             updated_ms = excluded.updated_ms,
             info_json = excluded.info_json",
        &[
            &scope.platform_id().as_ref(),
            &scope.company_id().as_ref(),
            &scope.user_id().as_ref(),
            &scope.project_id().as_ref(),
            &info.id,
            &info.parent_id,
            &to_i64(info.time.updated, "agent session updated_ms")?,
            &serde_json::to_string(info)?,
        ],
    )?;
    Ok(())
}

fn write_index_title(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
    title: &str,
) -> Result<()> {
    let changed = client.execute(
        "UPDATE session_index SET title = $6
         WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
        &[
            &scope.platform_id().as_ref(),
            &scope.company_id().as_ref(),
            &scope.user_id().as_ref(),
            &scope.project_id().as_ref(),
            &session_id,
            &title,
        ],
    )?;
    if changed != 1 {
        bail!("missing UI index for session {session_id}");
    }
    Ok(())
}

fn delete_managed_session(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<()> {
    client.execute(
        "UPDATE session_first_response SET first_response_state = 'deleted',
           first_response_preview = NULL
         WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
        scoped_id_params!(scope, session_id),
    )?;
    client.execute(
        "DELETE FROM session_index
         WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
        scoped_id_params!(scope, session_id),
    )?;
    client.execute(
        "DELETE FROM session_agent_sessions
         WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
        scoped_id_params!(scope, session_id),
    )?;
    Ok(())
}

fn commit_ui_snapshot(
    transaction: &mut ::postgres::Transaction<'_>,
    scope: &ProjectScope,
    session: &ChatSession,
    raw_artifacts: &[LlmRawArtifact],
) -> Result<()> {
    super::history::validate_postgres_snapshot(transaction, scope, session)?;
    let call_count = transaction
            .query_opt(
                "SELECT call_count FROM session_index
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
                scoped_id_params!(scope, &session.id),
            )?
            .map(|row| from_i64_usize(row.get(0), "session call_count"))
            .transpose()?
            .unwrap_or(session.calls.len());
    upsert_session_header(transaction, scope, session, call_count)?;
    replace_session_messages(transaction, scope, session)?;
    replace_session_steps(transaction, scope, session)?;
    upsert_session_llm_raw_artifacts(transaction, scope, raw_artifacts)?;
    Ok(())
}

fn load_session_message_page_postgres(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
    before_seq_no: Option<u64>,
    limit: usize,
) -> Result<SessionMessagePage> {
    let fetch_limit = limit.checked_add(1).context("session message page limit overflow")?;
    let fetch_limit = usize_to_i64(fetch_limit, "session message page limit")?;
    let rows = match before_seq_no {
        Some(before) => {
            let before = to_i64(before, "session message page boundary")?;
            client.query(
                "SELECT seq_no, message_id, role, content, model, think_timing_json,
                        processing_started_ms, processing_completed_ms, processing_elapsed_ms,
                        processing_llm_elapsed_ms
                 FROM session_messages
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
                   AND seq_no < $6
                 ORDER BY seq_no DESC LIMIT $7",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session_id,
                    &before,
                    &fetch_limit,
                ],
            )?
        }
        None => client.query(
            "SELECT seq_no, message_id, role, content, model, think_timing_json,
                    processing_started_ms, processing_completed_ms, processing_elapsed_ms,
                    processing_llm_elapsed_ms
             FROM session_messages
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
             ORDER BY seq_no DESC LIMIT $6",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &session_id,
                &fetch_limit,
            ],
        )?,
    };
    let mut records = rows
        .iter()
        .map(|row| postgres_message_record(row, session_id))
        .collect::<Result<Vec<_>>>()?;
    let has_more = records.len() > limit;
    records.truncate(limit);
    records.reverse();
    Ok(SessionMessagePage { records, has_more })
}

fn postgres_message_record(row: &Row, session_id: &str) -> Result<SessionMessageRecord> {
    let processing_started_ms: Option<i64> = row.try_get(6)?;
    let processing_completed_ms: Option<i64> = row.try_get(7)?;
    let processing_elapsed_ms: Option<i64> = row.try_get(8)?;
    let processing_llm_elapsed_ms: Option<i64> = row.try_get(9)?;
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
    let role: String = row.try_get(2)?;
    let think_timing_json: String = row.try_get(5)?;
    Ok(SessionMessageRecord {
        seq_no: from_i64(row.try_get(0)?, "message seq_no")?,
        message_id: row.try_get(1)?,
        message: ChatMessage {
            role: role_from_db(&role)?,
            content: row.try_get(3)?,
            model: row.try_get(4)?,
            think_timing: serde_json::from_str(&think_timing_json).with_context(|| {
                format!("parse session message think timing JSON: {session_id}")
            })?,
            processing_timing,
        },
    })
}

fn apply_session_message_delta_postgres(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    delta: &SessionMessageDelta,
) -> Result<SessionMessageDeltaResult> {
    let row = client
        .query_opt(
            "SELECT updated_ms, message_count FROM session_index
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
             FOR UPDATE",
            scoped_id_params!(scope, &delta.session_id),
        )?
        .ok_or(SessionMessageDeltaError::NotFound)?;
    let stored_updated_ms = from_i64(row.try_get(0)?, "session updated_ms")?;
    if stored_updated_ms != delta.expected_updated_ms {
        return Err(SessionMessageDeltaError::Conflict(format!(
            "stale session message delta for {}: expected updated_ms {}, stored updated_ms {}",
            delta.session_id, delta.expected_updated_ms, stored_updated_ms
        ))
        .into());
    }
    let message_count = resulting_message_count(
        from_i64(row.try_get(1)?, "session message_count")?,
        delta.truncate_after,
        &delta.upserts,
    )?;
    super::history::validate_postgres_delta(client, scope, delta)?;
    let truncated_rows = if let Some(boundary) = delta.truncate_after {
        let boundary = to_i64(boundary, "message truncate boundary")?;
        let bindings: &[&(dyn ::postgres::types::ToSql + Sync)] = &[
            &scope.platform_id().as_ref(),
            &scope.company_id().as_ref(),
            &scope.user_id().as_ref(),
            &scope.project_id().as_ref(),
            &delta.session_id,
            &boundary,
        ];
        client.execute(super::collaboration::DETACH_TRUNCATED, bindings)?;
        client.execute(
            "DELETE FROM session_messages
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
               AND seq_no > $6",
            bindings,
        )? as usize
    } else {
        0
    };
    for record in &delta.upserts {
        upsert_session_message_postgres(client, scope, &delta.session_id, record)?;
    }
    let last_content = client
        .query_opt(
            "SELECT LEFT(content, 240) FROM session_messages
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
             ORDER BY seq_no DESC LIMIT 1",
            scoped_id_params!(scope, &delta.session_id),
        )?
        .map(|row| row.try_get::<_, String>(0))
        .transpose()?
        .map(|content| truncate_last_content(&content));
    let updated_ms = to_i64(delta.updated_ms, "session updated_ms")?;
    let message_count = to_i64(message_count, "session message_count")?;
    client.execute(
        "UPDATE session_index SET updated_ms = $6, message_count = $7, last_content = $8
         WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
        &[
            &scope.platform_id().as_ref(),
            &scope.company_id().as_ref(),
            &scope.user_id().as_ref(),
            &scope.project_id().as_ref(),
            &delta.session_id,
            &updated_ms,
            &message_count,
            &last_content,
        ],
    )?;
    Ok(SessionMessageDeltaResult { upserted_rows: delta.upserts.len(), truncated_rows })
}

fn upsert_session_message_postgres(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
    record: &SessionMessageRecord,
) -> Result<()> {
    let message = &record.message;
    let seq_no = to_i64(record.seq_no, "message seq_no")?;
    let think_timing_json = serde_json::to_string(&message.think_timing)?;
    let (started, completed, elapsed, llm_elapsed) = message_processing_values(message)?;
    client.execute(
        "INSERT INTO session_messages (
             platform_id, company_id, user_id, project_id, session_id, seq_no, role, message_id,
             content, model, think_timing_json, processing_started_ms, processing_completed_ms,
             processing_elapsed_ms, processing_llm_elapsed_ms
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
         ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, seq_no) DO UPDATE SET
             role = excluded.role, message_id = excluded.message_id, content = excluded.content,
             model = excluded.model, think_timing_json = excluded.think_timing_json,
             processing_started_ms = excluded.processing_started_ms,
             processing_completed_ms = excluded.processing_completed_ms,
             processing_elapsed_ms = excluded.processing_elapsed_ms,
             processing_llm_elapsed_ms = excluded.processing_llm_elapsed_ms",
        &[
            &scope.platform_id().as_ref(),
            &scope.company_id().as_ref(),
            &scope.user_id().as_ref(),
            &scope.project_id().as_ref(),
            &session_id,
            &seq_no,
            &role_to_db(message.role),
            &record.message_id,
            &message.content,
            &message.model,
            &think_timing_json,
            &started,
            &completed,
            &elapsed,
            &llm_elapsed,
        ],
    )?;
    Ok(())
}

fn reject_stale_session_ui_content(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    let stored_updated_ms = client
        .query_opt(
            "SELECT updated_ms FROM session_index
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5 FOR UPDATE",
            scoped_id_params!(scope, &session.id),
        )?
        .map(|row| from_i64(row.get(0), "session updated_ms"))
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

fn upsert_session_header(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session: &ChatSession,
    call_count: usize,
) -> Result<()> {
    let state = first_response_state(client, scope, &session.id)?;
    if state.as_deref() == Some("deleted") {
        bail!("session was deleted");
    }
    let created_ms = to_i64(session.created_ms, "session created_ms")?;
    let updated_ms = to_i64(session.updated_ms, "session updated_ms")?;
    let message_count = usize_to_i64(session.messages.len(), "session message_count")?;
    let call_count = usize_to_i64(call_count, "session call_count")?;
    let last_content = session_last_content(&session.messages);
    client
        .execute(
            "INSERT INTO session_index (
                 platform_id, company_id, user_id, project_id, session_id, title, created_ms, updated_ms,
                 message_count, call_count, last_content
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT (platform_id, company_id, user_id, project_id, session_id) DO UPDATE SET
                 title = CASE WHEN $12 THEN session_index.title ELSE excluded.title END,
                 created_ms = excluded.created_ms,
                 updated_ms = excluded.updated_ms,
                 message_count = excluded.message_count,
                 call_count = excluded.call_count,
                 last_content = excluded.last_content",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &session.id,
                &session.title,
                &created_ms,
                &updated_ms,
                &message_count,
                &call_count,
                &last_content,
                &state.is_some(),
            ],
        )
        .context("upsert scoped PostgreSQL session header")?;
    Ok(())
}

fn replace_session_messages(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    delete_session_children(client, "session_messages", scope, &session.id)?;
    for (sequence, message) in session.messages.iter().enumerate() {
        let message_id = session.message_ids.get(sequence).cloned().flatten();
        let seq_no = usize_to_i64(sequence, "message seq_no")?;
        let think_timing_json =
            serde_json::to_string(&message.think_timing).context("serialize think timing JSON")?;
        let processing_started_ms = message
            .processing_timing
            .as_ref()
            .map(|timing| to_i64(timing.started_ms, "message processing started_ms"))
            .transpose()?;
        let processing_completed_ms = message
            .processing_timing
            .as_ref()
            .and_then(|timing| timing.completed_ms)
            .map(|value| to_i64(value, "message processing completed_ms"))
            .transpose()?;
        let processing_llm_elapsed_ms = message
            .processing_timing
            .as_ref()
            .and_then(|timing| timing.llm_elapsed_ms)
            .map(|value| to_i64(value, "message processing llm_elapsed_ms"))
            .transpose()?;
        let processing_elapsed_ms = message
            .processing_timing
            .as_ref()
            .and_then(|timing| timing.processing_elapsed_ms)
            .map(|value| to_i64(value, "message processing elapsed_ms"))
            .transpose()?;
        client
            .execute(
                "INSERT INTO session_messages (
                     platform_id, company_id, user_id, project_id, session_id, seq_no, role, message_id,
                     content, model, think_timing_json, processing_started_ms,
                     processing_completed_ms, processing_elapsed_ms, processing_llm_elapsed_ms
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session.id,
                    &seq_no,
                    &role_to_db(message.role),
                    &message_id,
                    &message.content,
                    &message.model,
                    &think_timing_json,
                    &processing_started_ms,
                    &processing_completed_ms,
                    &processing_elapsed_ms,
                    &processing_llm_elapsed_ms,
                ],
            )
            .context("insert scoped PostgreSQL session message")?;
    }
    Ok(())
}

fn replace_session_calls(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    delete_session_children(client, "session_calls", scope, &session.id)?;
    for (seq_no, payload) in session.calls.iter().enumerate() {
        let seq_no = usize_to_i64(seq_no, "call seq_no")?;
        let payload_json = serde_json::to_string(payload).context("serialize session call JSON")?;
        let stream_id = call_stream_id(payload)?;
        client
            .execute(
                "INSERT INTO session_calls (
                     platform_id, company_id, user_id, project_id, session_id, seq_no, payload_json, stream_id
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session.id,
                    &seq_no,
                    &payload_json,
                    &stream_id,
                ],
            )
            .context("insert scoped PostgreSQL session call")?;
    }
    Ok(())
}

fn replace_session_steps(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session: &ChatSession,
) -> Result<()> {
    delete_session_children(client, "session_steps", scope, &session.id)?;
    for step in &session.steps {
        let step_index = i64::from(step.index);
        let started_ms = to_i64(step.started_ms, "step started_ms")?;
        let finished_ms =
            step.finished_ms.map(|value| to_i64(value, "step finished_ms")).transpose()?;
        let usage_json =
            serde_json::to_string(&step.usage).context("serialize token usage JSON")?;
        let tool_timings_json = serde_json::to_string(&step.tool_timings)
            .context("serialize step tool timings JSON")?;
        client
            .execute(
                "INSERT INTO session_steps (
                     platform_id, company_id, user_id, project_id, session_id, step_index, turn_id, started_ms,
                     finished_ms, start_snapshot_path, finish_snapshot_path, usage_json, cost_usd,
                     finish_reason, model, tool_timings_json
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
                &[
                    &scope.platform_id().as_ref(),
                    &scope.company_id().as_ref(),
                    &scope.user_id().as_ref(),
                    &scope.project_id().as_ref(),
                    &session.id,
                    &step_index,
                    &step.turn_id.as_deref().unwrap_or(""),
                    &started_ms,
                    &finished_ms,
                    &step.start_snapshot_path,
                    &step.finish_snapshot_path,
                    &usage_json,
                    &step.cost_usd,
                    &step.finish_reason,
                    &step.model,
                    &tool_timings_json,
                ],
            )
            .context("insert scoped PostgreSQL session step")?;
    }
    Ok(())
}

fn upsert_session_llm_raw_artifacts(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    raw_artifacts: &[LlmRawArtifact],
) -> Result<()> {
    for artifact in raw_artifacts {
        upsert_session_llm_raw_turn(client, scope, &artifact.context)?;
        for round in &artifact.rounds {
            upsert_session_llm_raw_round(client, scope, &artifact.context.session_id, round)?;
        }
    }
    Ok(())
}

fn upsert_session_llm_raw_turn(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    context: &LlmRawTurnContext,
) -> Result<()> {
    let model_json = serde_json::to_string(&context.model)?;
    let system_json = serde_json::to_string(&context.system)?;
    let tools_json = serde_json::to_string(&context.tools)?;
    let initial_request_config_json = serde_json::to_string(&context.initial_request_config)?;
    let initial_provider_messages_json = serde_json::to_string(&context.initial_provider_messages)?;
    let initial_message_sources_json = serde_json::to_string(&context.initial_message_sources)?;
    client
        .execute(
            "INSERT INTO session_llm_raw_turns (
                 platform_id, company_id, user_id, project_id, session_id, turn_id, model_json, system_json,
                 tools_json, initial_request_config_json, initial_provider_messages_json,
                 initial_message_sources_json
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, turn_id) DO UPDATE SET
                 model_json = excluded.model_json,
                 system_json = excluded.system_json,
                 tools_json = excluded.tools_json,
                 initial_request_config_json = excluded.initial_request_config_json,
                 initial_provider_messages_json = excluded.initial_provider_messages_json,
                 initial_message_sources_json = excluded.initial_message_sources_json",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &context.session_id,
                &context.turn_id,
                &model_json,
                &system_json,
                &tools_json,
                &initial_request_config_json,
                &initial_provider_messages_json,
                &initial_message_sources_json,
            ],
        )
        .context("upsert PostgreSQL session LLM raw turn")?;
    Ok(())
}

fn upsert_session_llm_raw_round(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
    round: &LlmRawRound,
) -> Result<()> {
    let step_index = i64::from(round.step_index);
    let prefix_len =
        usize_to_i64(round.provider_message_prefix_len, "LLM raw provider message prefix length")?;
    let provider_message_suffix_json = serde_json::to_string(&round.provider_message_suffix)?;
    let message_source_suffix_json = serde_json::to_string(&round.message_source_suffix)?;
    let system_delta_json = round.system_delta.as_ref().map(serde_json::to_string).transpose()?;
    let tools_delta_json = round.tools_delta.as_ref().map(serde_json::to_string).transpose()?;
    let request_config_delta_json =
        round.request_config_delta.as_ref().map(serde_json::to_string).transpose()?;
    let output_json = serde_json::to_string(&round.output)?;
    client
        .execute(
            "INSERT INTO session_llm_raw_rounds (
                 platform_id, company_id, user_id, project_id, session_id, turn_id, step_index,
                 provider_message_prefix_len, provider_message_suffix_json, message_source_suffix_json,
                 system_delta_json, tools_delta_json, request_config_delta_json, output_json
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
             ON CONFLICT (platform_id, company_id, user_id, project_id, session_id, turn_id, step_index)
                 DO UPDATE SET
                     provider_message_prefix_len = excluded.provider_message_prefix_len,
                     provider_message_suffix_json = excluded.provider_message_suffix_json,
                     message_source_suffix_json = excluded.message_source_suffix_json,
                     system_delta_json = excluded.system_delta_json,
                     tools_delta_json = excluded.tools_delta_json,
                     request_config_delta_json = excluded.request_config_delta_json,
                     output_json = excluded.output_json",
            &[
                &scope.platform_id().as_ref(),
                &scope.company_id().as_ref(),
                &scope.user_id().as_ref(),
                &scope.project_id().as_ref(),
                &session_id,
                &round.turn_id,
                &step_index,
                &prefix_len,
                &provider_message_suffix_json,
                &message_source_suffix_json,
                &system_delta_json,
                &tools_delta_json,
                &request_config_delta_json,
                &output_json,
            ],
        )
        .context("upsert PostgreSQL session LLM raw round")?;
    Ok(())
}

fn delete_session_children(
    client: &mut impl GenericClient,
    table: &str,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<()> {
    client
        .execute(
            &format!(
                "DELETE FROM {table}
                 WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4
                   AND session_id = $5"
            ),
            scoped_id_params!(scope, session_id),
        )
        .with_context(|| format!("delete scoped PostgreSQL {table} rows"))?;
    Ok(())
}

fn load_session(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Option<ChatSession>> {
    let header = client
        .query_opt(
            "SELECT title, created_ms, updated_ms FROM session_index
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5",
            scoped_id_params!(scope, session_id),
        )
        .context("load scoped PostgreSQL session header")?;
    let Some(header) = header else {
        return Ok(None);
    };
    let title: String = header.try_get(0)?;
    let created_ms: i64 = header.try_get(1)?;
    let updated_ms: i64 = header.try_get(2)?;
    let (messages, message_ids) = load_messages(client, scope, session_id)?;
    let calls = load_calls(client, scope, session_id)?;
    let steps = load_steps(client, scope, session_id)?;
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
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<(Vec<ChatMessage>, Vec<Option<String>>)> {
    let rows = client
        .query(
            "SELECT role, message_id, content, think_timing_json, model,
                    processing_started_ms, processing_completed_ms, processing_elapsed_ms,
                    processing_llm_elapsed_ms
             FROM session_messages
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
             ORDER BY seq_no",
            scoped_id_params!(scope, session_id),
        )
        .context("load scoped PostgreSQL session messages")?;
    let mut messages = Vec::with_capacity(rows.len());
    let mut message_ids = Vec::with_capacity(rows.len());
    for row in rows {
        let role: String = row.try_get(0)?;
        let think_timing_json: String = row.try_get(3)?;
        let processing_started_ms: Option<i64> = row.try_get(5)?;
        let processing_completed_ms: Option<i64> = row.try_get(6)?;
        let processing_elapsed_ms: Option<i64> = row.try_get(7)?;
        let processing_llm_elapsed_ms: Option<i64> = row.try_get(8)?;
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
            (None, Some(_)) => anyhow::bail!(
                "session message processing completed_ms exists without started_ms: {session_id}"
            ),
        };
        message_ids.push(row.try_get(1)?);
        messages.push(ChatMessage {
            role: role_from_db(&role)?,
            content: row.try_get(2)?,
            model: row.try_get(4)?,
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
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Vec<serde_json::Value>> {
    client
        .query(
            "SELECT payload_json FROM session_calls
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
             ORDER BY seq_no",
            scoped_id_params!(scope, session_id),
        )
        .context("load scoped PostgreSQL session calls")?
        .iter()
        .map(|row| {
            let payload_json: String = row.try_get(0)?;
            serde_json::from_str(&payload_json)
                .with_context(|| format!("parse session call payload JSON: {session_id}"))
        })
        .collect()
}

fn load_steps(
    client: &mut impl GenericClient,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<Vec<ChatSessionStep>> {
    client
        .query(
            "SELECT step_index, turn_id, started_ms, finished_ms, start_snapshot_path, finish_snapshot_path,
                    usage_json, cost_usd, finish_reason, model, tool_timings_json
             FROM session_steps
             WHERE platform_id = $1 AND company_id = $2 AND user_id = $3 AND project_id = $4 AND session_id = $5
             ORDER BY step_index",
            scoped_id_params!(scope, session_id),
        )
        .context("load scoped PostgreSQL session steps")?
        .iter()
        .map(|row| map_session_step(row, session_id))
        .collect()
}

fn map_session_meta(row: &Row) -> Result<ChatSessionMeta> {
    Ok(ChatSessionMeta {
        id: row.try_get(0)?,
        title: row.try_get(1)?,
        updated_ms: from_i64(row.try_get(2)?, "session updated_ms")?,
        message_count: from_i64_usize(row.try_get(3)?, "session message_count")?,
        call_count: from_i64_usize(row.try_get(4)?, "session call_count")?,
        last_content: row.try_get(5)?,
    })
}

fn map_session_step(row: &Row, session_id: &str) -> Result<ChatSessionStep> {
    let finished_ms: Option<i64> = row.try_get(3)?;
    let usage_json: String = row.try_get(6)?;
    let tool_timings_json: String = row.try_get(10)?;
    let turn_id: String = row.try_get(1)?;
    Ok(ChatSessionStep {
        index: u32::try_from(row.try_get::<_, i64>(0)?).context("read session step_index")?,
        turn_id: (!turn_id.is_empty()).then_some(turn_id),
        started_ms: from_i64(row.try_get(2)?, "step started_ms")?,
        finished_ms: finished_ms.map(|value| from_i64(value, "step finished_ms")).transpose()?,
        start_snapshot_path: row.try_get(4)?,
        finish_snapshot_path: row.try_get(5)?,
        usage: serde_json::from_str::<TokenUsage>(&usage_json)
            .with_context(|| format!("parse session step usage JSON: {session_id}"))?,
        cost_usd: row.try_get(7)?,
        finish_reason: row.try_get(8)?,
        model: row.try_get(9)?,
        tool_timings: serde_json::from_str::<Vec<ToolTiming>>(&tool_timings_json)
            .with_context(|| format!("parse session step tool timings JSON: {session_id}"))?,
    })
}

fn postgres_raw_round(row: &Row, turn_id: &str) -> Result<LlmRawRound> {
    postgres_raw_round_at(row, turn_id, 0)
}

fn postgres_raw_round_at(row: &Row, turn_id: &str, offset: usize) -> Result<LlmRawRound> {
    Ok(LlmRawRound {
        turn_id: turn_id.to_owned(),
        step_index: u32::try_from(row.try_get::<_, i64>(offset)?)
            .context("read PostgreSQL LLM raw step_index")?,
        provider_message_prefix_len: usize::try_from(row.try_get::<_, i64>(offset + 1)?)
            .context("read PostgreSQL LLM raw provider message prefix length")?,
        provider_message_suffix: parse_raw_json::<Vec<serde_json::Value>>(
            row.try_get(offset + 2)?,
            "provider message suffix",
        )?,
        message_source_suffix: parse_raw_json::<Vec<serde_json::Value>>(
            row.try_get(offset + 3)?,
            "message source suffix",
        )?,
        system_delta: row
            .try_get::<_, Option<String>>(offset + 4)?
            .map(|json| parse_raw_json::<serde_json::Value>(json, "system delta"))
            .transpose()?,
        tools_delta: row
            .try_get::<_, Option<String>>(offset + 5)?
            .map(|json| parse_raw_json::<serde_json::Value>(json, "tools delta"))
            .transpose()?,
        request_config_delta: row
            .try_get::<_, Option<String>>(offset + 6)?
            .map(|json| parse_raw_json::<serde_json::Value>(json, "request config delta"))
            .transpose()?,
        output: parse_raw_json::<serde_json::Value>(row.try_get(offset + 7)?, "output")?,
    })
}

fn parse_raw_json<T: serde::de::DeserializeOwned>(json: String, field: &str) -> Result<T> {
    serde_json::from_str(&json)
        .with_context(|| format!("parse stored PostgreSQL LLM raw {field} JSON"))
}

fn parse_agent_row(row: &Row, project_id: &str) -> Result<AgentSessionInfo> {
    let session_id: String = row.try_get(0)?;
    let info_json: String = row.try_get(1)?;
    parse_agent_info(&info_json, project_id, &session_id)
}

#[cfg(test)]
#[path = "postgres_tests.rs"]
mod postgres_tests;
