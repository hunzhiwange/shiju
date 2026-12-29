use super::{
    ProjectScope, Result, SessionStore, SessionStoreProvider, run_sync_database, scope_params,
    to_i64, validate_id,
};
use vw_api_session::{CollaborationRun, CollaborationSnapshot};

// Shared DDL. A pending reservation already has a session_index entry. Never
// attach history to session_messages, which UI snapshot saves replace wholesale.
pub(super) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS session_collaboration_runs (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    principal TEXT NOT NULL CHECK (trim(principal) <> ''),
    run_id TEXT NOT NULL CHECK (trim(run_id) <> ''),
    parent_message_id TEXT NOT NULL CHECK (trim(parent_message_id) <> ''),
    request_id TEXT NOT NULL CHECK (trim(request_id) <> ''),
    fingerprint TEXT NOT NULL CHECK (trim(fingerprint) <> ''),
    new_parent BOOLEAN NOT NULL DEFAULT FALSE,
    detached BOOLEAN NOT NULL DEFAULT FALSE,
    seq BIGINT NOT NULL CHECK (seq >= 0),
    created_at_ms BIGINT NOT NULL CHECK (created_at_ms >= 0),
    snapshot_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, principal, run_id),
    UNIQUE (platform_id, company_id, user_id, project_id, principal, session_id, request_id),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, session_id)
        REFERENCES session_index(platform_id, company_id, user_id, project_id, session_id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_session_collaboration_new_parent
ON session_collaboration_runs(platform_id, company_id, user_id, project_id, principal, request_id)
WHERE new_parent;
CREATE INDEX IF NOT EXISTS idx_session_collaboration_history
ON session_collaboration_runs(platform_id, company_id, user_id, project_id, principal, created_at_ms DESC, run_id DESC)
WHERE NOT detached;
CREATE INDEX IF NOT EXISTS idx_session_collaboration_turn
ON session_collaboration_runs(platform_id, company_id, user_id, project_id, session_id, principal, parent_message_id, created_at_ms DESC, run_id DESC);

CREATE TABLE IF NOT EXISTS session_collaboration_attempts (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    principal TEXT NOT NULL,
    run_id TEXT NOT NULL,
    step_id TEXT NOT NULL CHECK (trim(step_id) <> ''),
    attempt BIGINT NOT NULL CHECK (attempt >= 0),
    version BIGINT NOT NULL CHECK (version >= 0),
    owner_id TEXT,
    attempt_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, principal, run_id, step_id, attempt),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, principal, run_id)
        REFERENCES session_collaboration_runs(platform_id, company_id, user_id, project_id, principal, run_id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS session_collaboration_events (
    platform_id TEXT NOT NULL,
    company_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    principal TEXT NOT NULL,
    run_id TEXT NOT NULL,
    seq BIGINT NOT NULL CHECK (seq >= 0),
    delta_json TEXT NOT NULL,
    PRIMARY KEY (platform_id, company_id, user_id, project_id, principal, run_id, seq),
    FOREIGN KEY (platform_id, company_id, project_id)
        REFERENCES projects(platform_id, company_id, project_id) ON DELETE RESTRICT,
    FOREIGN KEY (platform_id, company_id, user_id, project_id, principal, run_id)
        REFERENCES session_collaboration_runs(platform_id, company_id, user_id, project_id, principal, run_id) ON DELETE CASCADE
);
"#;

pub(super) const DELETE_AGENT_HISTORY: &str = "DELETE FROM session_collaboration_runs
    WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4 AND session_id=$5";

// Keep the idempotency keys even if a later turn reuses a removed message ID.
pub(super) const DETACH_TRUNCATED: &str = "UPDATE session_collaboration_runs SET detached=TRUE
    WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4 AND session_id=$5
      AND parent_message_id IN (SELECT message_id FROM session_messages
        WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4 AND session_id=$5
          AND seq_no > $6)";

// Keep parameters in first-use order for SQLite's named $N bindings.
// Archived sessions are readable. Pending/deleted parents and detached turns
// have the same public result as an absent or differently owned run.
pub(super) const HISTORY: &str = "SELECT snapshot_json FROM session_collaboration_runs r
    LEFT JOIN session_first_response USING(platform_id, company_id, user_id, project_id, session_id)
    WHERE r.platform_id=$1 AND r.company_id=$2 AND r.user_id=$3 AND r.project_id=$4
      AND principal=$5 AND NOT detached
      AND (first_response_state IS NULL OR first_response_state='committed')
      AND (CAST($6 AS TEXT) IS NULL OR r.session_id=$6)
      AND (CAST($7 AS TEXT) IS NULL OR parent_message_id=$7)
      AND (CAST($8 AS TEXT) IS NULL OR run_id=$8)
      AND (CAST($9 AS BIGINT) IS NULL OR (created_at_ms,run_id) < ($9,$10))
    ORDER BY created_at_ms DESC,run_id DESC LIMIT $11";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollaborationCursor {
    pub created_at_ms: u64,
    pub run_id: String,
}

pub(super) struct HistoryQuery<'a> {
    pub scope: &'a ProjectScope,
    pub principal: &'a str,
    pub session: Option<&'a str>,
    pub message: Option<&'a str>,
    pub run: Option<&'a str>,
    pub before: Option<i64>,
    pub before_id: Option<&'a str>,
    pub limit: i64,
}

impl<'a> HistoryQuery<'a> {
    pub(super) fn new(
        scope: &'a ProjectScope,
        principal: &'a str,
        session: Option<&'a str>,
        message: Option<&'a str>,
        run: Option<&'a str>,
        cursor: Option<&'a CollaborationCursor>,
        limit: usize,
    ) -> Result<Self> {
        validate_id("principal", principal)?;
        anyhow::ensure!(
            session.is_some() || message.is_none(),
            "parent message requires a session"
        );
        anyhow::ensure!((1..=100).contains(&limit), "invalid collaboration page size");
        let before_id = cursor.map(|c| c.run_id.as_str());
        for id in [session, message, run, before_id].into_iter().flatten() {
            validate_id("collaboration identifier", id)?;
        }
        let before = cursor.map(|c| to_i64(c.created_at_ms, "cursor timestamp")).transpose()?;
        Ok(Self { scope, principal, session, message, run, before, before_id, limit: limit as i64 })
    }
}

impl SessionStore {
    /// Pass only an authorized project and authenticated principal. Omit both
    /// parent filters for project discovery. The last run supplies the next cursor.
    pub fn list_collaboration_runs(
        &self,
        scope: &ProjectScope,
        principal: &str,
        session: Option<&str>,
        message: Option<&str>,
        cursor: Option<&CollaborationCursor>,
        limit: usize,
    ) -> Result<Vec<CollaborationRun>> {
        let query = HistoryQuery::new(scope, principal, session, message, None, cursor, limit)?;
        self.collaboration_history(&query)?
            .into_iter()
            .map(|json| Ok(serde_json::from_str(&json)?))
            .collect()
    }

    /// Missing, unpublished and unauthorized runs all return None.
    pub fn load_collaboration_snapshot(
        &self,
        scope: &ProjectScope,
        principal: &str,
        session: &str,
        run: &str,
    ) -> Result<Option<CollaborationSnapshot>> {
        let query = HistoryQuery::new(scope, principal, Some(session), None, Some(run), None, 1)?;
        self.collaboration_history(&query)?
            .pop()
            .map(|json| Ok(serde_json::from_str(&json)?))
            .transpose()
    }

    fn collaboration_history(&self, q: &HistoryQuery<'_>) -> Result<Vec<String>> {
        match &self.provider {
            SessionStoreProvider::Sqlite(db) => {
                let connection = db.connect_sqlite()?;
                let mut stmt = connection.prepare(HISTORY)?;
                let (platform, company, user, project) = scope_params(q.scope);
                let rows = stmt.query_map(
                    rusqlite::params![
                        platform,
                        company,
                        user,
                        project,
                        q.principal,
                        q.session,
                        q.message,
                        q.run,
                        q.before,
                        q.before_id,
                        q.limit
                    ],
                    |row| row.get(0),
                )?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            }
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.collaboration_history(q))
            }
        }
    }
}
