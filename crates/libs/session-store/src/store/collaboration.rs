use super::{
    ProjectScope, Result, SessionStore, SessionStoreProvider, run_sync_database, scope_params,
    to_i64, validate_id,
};
use anyhow::{Context, ensure};
use rusqlite::OptionalExtension;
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
    owner_id TEXT,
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
      AND EXISTS (SELECT 1 FROM session_messages m
        WHERE m.platform_id=r.platform_id AND m.company_id=r.company_id AND m.user_id=r.user_id
          AND m.project_id=r.project_id AND m.session_id=r.session_id
          AND m.message_id=r.parent_message_id)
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

pub(super) const RECENT_EVENTS: &str = "SELECT delta_json FROM session_collaboration_events
    WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4
      AND principal=$5 AND run_id=$6 AND seq <= $7 ORDER BY seq DESC LIMIT 16";

impl SessionStore {
    /// Pin the tail to the authorized snapshot, even if the producer advances.
    pub fn recent_collaboration_events(
        &self,
        scope: &ProjectScope,
        principal: &str,
        run: &CollaborationRun,
    ) -> Result<Vec<CollaborationDelta>> {
        let seq = to_i64(run.seq, "seq")?;
        let rows = match &self.provider {
            SessionStoreProvider::Sqlite(db) => {
                let conn = db.connect_sqlite()?;
                let mut stmt = conn.prepare(RECENT_EVENTS)?;
                let (p, c, u, j) = scope_params(scope);
                let rows = stmt.query_map(
                    rusqlite::params![p, c, u, j, principal, run.run_id, seq],
                    |row| row.get::<_, String>(0),
                )?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            }
            SessionStoreProvider::Postgres(store) => run_sync_database(|| {
                store.recent_collaboration_events(scope, principal, &run.run_id, seq)
            })?,
        };
        rows.into_iter().rev().map(|json| Ok(serde_json::from_str(&json)?)).collect()
    }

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

use vw_api_session::{
    CollaborationAttempt as Attempt, CollaborationDelta, CollaborationError,
    CollaborationStatus as Status,
};

/// Only Created authorizes starting the producer. Existing includes pending
/// parents and is for the authenticated producer path, never public history.
pub enum CollaborationRegistration {
    Created(CollaborationSnapshot),
    Existing(CollaborationSnapshot),
}

pub(super) enum WriteTransaction<'a, 'db> {
    Sqlite(&'a rusqlite::Transaction<'db>),
    Postgres(&'a mut ::postgres::Transaction<'db>),
}

const REGISTER: &str = "INSERT INTO session_collaboration_runs
    (platform_id,company_id,user_id,project_id,principal,run_id,session_id,parent_message_id,
    request_id,fingerprint,new_parent,owner_id,seq,created_at_ms,snapshot_json)
    VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,1,$13,$14) ON CONFLICT DO NOTHING";

const REPLAY: &str = "SELECT snapshot_json FROM session_collaboration_runs
    WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4 AND principal=$5
    AND request_id=$6 AND new_parent=$7 AND (new_parent OR session_id=$8)
    AND fingerprint=$9 AND NOT detached";

const LOAD_OWNED: &str = "SELECT snapshot_json FROM session_collaboration_runs
    WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4 AND principal=$5
    AND run_id=$6 AND session_id=$7 AND parent_message_id=$8 AND request_id=$9
    AND owner_id=$10 AND seq=$11 AND NOT detached";

const SAVE_RUN: &str = "UPDATE session_collaboration_runs SET snapshot_json=$1,seq=$2,owner_id=$3
    WHERE platform_id=$4 AND company_id=$5 AND user_id=$6 AND project_id=$7 AND principal=$8
    AND run_id=$9 AND seq=$10 AND owner_id=$11 AND NOT detached";

const SAVE_ATTEMPT: &str = "UPDATE session_collaboration_attempts SET attempt_json=$1,owner_id=$2
    WHERE platform_id=$3 AND company_id=$4 AND user_id=$5 AND project_id=$6 AND principal=$7
    AND run_id=$8 AND step_id=$9 AND attempt=$10 AND version=$11
    AND (owner_id=$12 OR (owner_id IS NULL AND CAST($12 AS TEXT) IS NULL))";

const INSERT_ATTEMPT: &str = "INSERT INTO session_collaboration_attempts
    (platform_id,company_id,user_id,project_id,principal,run_id,step_id,attempt,version,attempt_json)
    VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)";

const APPEND_EVENT: &str = "INSERT INTO session_collaboration_events
    (platform_id,company_id,user_id,project_id,principal,run_id,seq,delta_json)
    VALUES ($1,$2,$3,$4,$5,$6,$7,$8)";

// Bind the same SQL in first-use order on both providers. All reads here
// require exactly one scoped row. Missing or detached runs fail closed.
macro_rules! execute {
    ($tx:expr, $sql:expr, $($arg:expr),+ $(,)?) => {
        match $tx {
            WriteTransaction::Sqlite(tx) => tx.execute($sql,rusqlite::params![$($arg),+])? as u64,
            WriteTransaction::Postgres(tx) => tx.execute($sql,&[$(&$arg),+])?,
        }
    };
}
macro_rules! read_snapshot {
    ($tx:expr, $sql:expr, $($arg:expr),+ $(,)?) => {{
        let json: Option<String> = match $tx {
            WriteTransaction::Sqlite(tx) => {
                tx.query_row($sql, rusqlite::params![$($arg),+], |row| row.get(0)).optional()?
            }
            WriteTransaction::Postgres(tx) => {
                let sql = format!("{} FOR UPDATE", $sql);
                tx.query_opt(sql.as_str(), &[$(&$arg),+])?
                    .map(|row| row.try_get(0)).transpose()?
            }
        };
        serde_json::from_str::<CollaborationSnapshot>(&json.context("collaboration write conflict")?)?
    }};
}

impl SessionStore {
    fn collaboration_transaction<T: Send>(
        &self,
        operation: impl FnOnce(&mut WriteTransaction<'_, '_>) -> Result<T> + Send,
    ) -> Result<T> {
        match &self.provider {
            SessionStoreProvider::Sqlite(db) => db
                .with_sqlite_transaction(rusqlite::TransactionBehavior::Immediate, |tx| {
                    operation(&mut WriteTransaction::Sqlite(tx))
                }),
            SessionStoreProvider::Postgres(store) => {
                run_sync_database(|| store.collaboration_transaction(operation))
            }
        }
    }

    /// Resolve the original parent before reserving a new session on a cold retry.
    pub fn collaboration_request(
        &self,
        scope: &ProjectScope,
        principal: &str,
        request: &str,
        parent: Option<&str>,
    ) -> Result<Option<(String, CollaborationSnapshot)>> {
        const SQL: &str = "SELECT fingerprint, snapshot_json FROM session_collaboration_runs
            WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4
              AND principal=$5 AND request_id=$6 AND new_parent=$7 AND (new_parent OR session_id=$8)";
        let (p, c, u, j) = scope_params(scope);
        let new_parent = parent.is_none();
        let session = parent.unwrap_or_default();
        self.collaboration_transaction(|tx| {
            let row: Option<(String, String)> = match tx {
                WriteTransaction::Sqlite(tx) => tx
                    .query_row(
                        SQL,
                        rusqlite::params![p, c, u, j, principal, request, new_parent, session],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?,
                WriteTransaction::Postgres(tx) => tx
                    .query_opt(SQL, &[&p, &c, &u, &j, &principal, &request, &new_parent, &session])?
                    .map(|row| (row.get(0), row.get(1))),
            };
            row.map(|(digest, json)| Ok((digest, serde_json::from_str(&json)?))).transpose()
        })
    }

    /// Supply the gateway's canonical request signature and a unique producer
    /// incarnation. For a newly reserved parent the allocated ID is not part
    /// of the request identity. Replay returns the winning parent and run.
    pub fn register_collaboration(
        &self,
        scope: &ProjectScope,
        principal: &str,
        fingerprint: &str,
        new_parent: bool,
        owner: &str,
        initial: &CollaborationSnapshot,
    ) -> Result<CollaborationRegistration> {
        let r = &initial.run;
        for id in [
            principal,
            fingerprint,
            owner,
            &r.parent_session_id,
            &r.parent_message_id,
            &r.request_id,
            &r.run_id,
        ] {
            validate_id("collaboration identifier", id)?;
        }
        ensure!(
            r.seq == 1 && r.status == Status::Accepted && r.finished_at_ms.is_none(),
            "invalid initial collaboration"
        );
        let created = to_i64(r.created_at_ms, "created")?;
        let json = serde_json::to_string(initial)?;
        let (p, c, u, j) = scope_params(scope);
        self.collaboration_transaction(|tx| {
            let inserted = execute!(
                tx,
                REGISTER,
                p,
                c,
                u,
                j,
                principal,
                r.run_id,
                r.parent_session_id,
                r.parent_message_id,
                r.request_id,
                fingerprint,
                new_parent,
                owner,
                created,
                json,
            );
            if inserted == 0 {
                let existing = read_snapshot!(
                    tx,
                    REPLAY,
                    p,
                    c,
                    u,
                    j,
                    principal,
                    r.request_id,
                    new_parent,
                    r.parent_session_id,
                    fingerprint,
                );
                return Ok(CollaborationRegistration::Existing(existing));
            }
            let delta =
                CollaborationDelta { run: r.clone(), changed_attempts: initial.attempts.clone() };
            let mut snapshot = CollaborationSnapshot { run: r.clone(), attempts: vec![] };
            persist_changes(tx, scope, principal, owner, &mut snapshot, &delta)?;
            Ok(CollaborationRegistration::Created(snapshot))
        })
    }

    /// Accept only a host-validated transition. The next seq pins the exact
    /// previous snapshot. Launch only after Queued -> Running commits, then
    /// commit the child ID immediately as a separate Running update.
    pub fn commit_collaboration(
        &self,
        scope: &ProjectScope,
        principal: &str,
        owner: &str,
        delta: &CollaborationDelta,
    ) -> Result<CollaborationSnapshot> {
        let r = &delta.run;
        let seq = to_i64(r.seq, "seq")?;
        ensure!(seq > 1, "invalid collaboration sequence");
        let previous = seq - 1;
        let (p, c, u, j) = scope_params(scope);
        self.collaboration_transaction(|tx| {
            let mut snapshot = read_snapshot!(
                tx,
                LOAD_OWNED,
                p,
                c,
                u,
                j,
                principal,
                r.run_id,
                r.parent_session_id,
                r.parent_message_id,
                r.request_id,
                owner,
                previous,
            );
            let old = &snapshot.run;
            ensure!(
                matches!(old.status, Status::Accepted | Status::Running)
                    && old.seq == r.seq - 1
                    && r.created_at_ms == old.created_at_ms
                    && r.updated_at_ms >= old.updated_at_ms
                    && r.plan_version >= old.plan_version,
                "stale collaboration"
            );
            ensure!(
                !matches!(r.status, Status::Queued | Status::Returned)
                    && (r.status != Status::Accepted || old.status == Status::Accepted),
                "invalid run status"
            );
            ensure!(
                r.finished_at_ms.is_none()
                    || !matches!(r.status, Status::Accepted | Status::Running),
                "closed collaboration"
            );
            let open = matches!(r.status, Status::Accepted | Status::Running);
            let next_owner = open.then_some(owner);
            snapshot.run = r.clone();
            persist_changes(tx, scope, principal, owner, &mut snapshot, delta)?;
            if r.status == Status::Succeeded {
                ensure!(
                    !snapshot.attempts.is_empty()
                        && snapshot
                            .attempts
                            .iter()
                            .all(|a| matches!(a.status, Status::Succeeded | Status::Returned)),
                    "incomplete collaboration"
                );
            }
            if !open {
                ensure!(
                    snapshot
                        .attempts
                        .iter()
                        .all(|a| !matches!(a.status, Status::Queued | Status::Running)),
                    "unfinished collaboration attempts"
                );
            }
            let json = serde_json::to_string(&snapshot)?;
            ensure!(
                execute!(
                    tx, SAVE_RUN, json, seq, next_owner, p, c, u, j, principal, r.run_id, previous,
                    owner,
                ) == 1,
                "collaboration write conflict"
            );
            Ok(snapshot)
        })
    }

    /// Reconcile after restart only with positive proof that the recorded
    /// producer incarnation has ended. Check outside the transaction. The
    /// subsequent commit compares both owner and seq again.
    pub fn interrupt_collaboration(
        &self,
        scope: &ProjectScope,
        principal: &str,
        current: &CollaborationSnapshot,
        now: u64,
        confirmed_lost: impl FnOnce(&str) -> bool,
    ) -> Result<CollaborationSnapshot> {
        let (p, c, u, j) = scope_params(scope);
        let id = &current.run.run_id;
        let seq = to_i64(current.run.seq, "seq")?;
        const SQL: &str = "SELECT owner_id FROM session_collaboration_runs
                WHERE platform_id=$1 AND company_id=$2 AND user_id=$3 AND project_id=$4
                  AND principal=$5 AND run_id=$6 AND seq=$7 AND NOT detached AND owner_id IS NOT NULL";
        let lost_owner: String = self.collaboration_transaction(|tx| {
            Ok(match tx {
                WriteTransaction::Sqlite(tx) => {
                    tx.query_row(SQL, rusqlite::params![p, c, u, j, principal, id, seq], |row| {
                        row.get(0)
                    })?
                }
                WriteTransaction::Postgres(tx) => {
                    tx.query_one(SQL, &[&p, &c, &u, &j, &principal, id, &seq])?.try_get(0)?
                }
            })
        })?;
        ensure!(confirmed_lost(&lost_owner), "producer loss not confirmed");
        let mut run = current.run.clone();
        run.seq = run.seq.checked_add(1).ok_or_else(|| anyhow::anyhow!("sequence exhausted"))?;
        run.status = Status::Interrupted;
        run.error = Some(CollaborationError::OwnershipLost);
        run.updated_at_ms = now;
        run.finished_at_ms = Some(now);
        run.actions.clear();
        let changed_attempts = current
            .attempts
            .iter()
            .filter_map(|a| {
                let mut a = a.clone();
                a.status = match a.status {
                    Status::Running => Status::Interrupted,
                    Status::Queued => Status::Blocked,
                    _ => return None,
                };
                a.awaiting_approval = false;
                a.error = run.error;
                a.finished_at_ms = Some(now);
                a.actions.clear();
                Some(a)
            })
            .collect();
        self.commit_collaboration(
            scope,
            principal,
            &lost_owner,
            &CollaborationDelta { run, changed_attempts },
        )
    }
}

fn persist_changes(
    tx: &mut WriteTransaction<'_, '_>,
    scope: &ProjectScope,
    principal: &str,
    owner: &str,
    snapshot: &mut CollaborationSnapshot,
    delta: &CollaborationDelta,
) -> Result<()> {
    let (p, c, u, j) = scope_params(scope);
    let run = &delta.run.run_id;
    let mut changed = std::collections::HashSet::new();
    for a in &delta.changed_attempts {
        validate_id("step", &a.step_id)?;
        ensure!(changed.insert(&a.step_id), "duplicate step transition");
        let attempt = to_i64(a.attempt, "attempt")?;
        let version = to_i64(a.version, "version")?;
        ensure!(attempt > 0 && version > 0, "invalid attempt key");
        ensure!(
            a.status != Status::Running
                || (delta.run.status == Status::Running && a.finished_at_ms.is_none()),
            "invalid running attempt"
        );
        let json = serde_json::to_string(a)?;
        let latest = snapshot.attempts.iter_mut().rev().find(|old| old.step_id == a.step_id);
        match latest {
            Some(old) if old.attempt == a.attempt => {
                validate_change(old, a)?;
                let old_owner = (old.status == Status::Running).then_some(owner);
                let new_owner = (a.status == Status::Running).then_some(owner);
                ensure!(
                    execute!(
                        tx,
                        SAVE_ATTEMPT,
                        json,
                        new_owner,
                        p,
                        c,
                        u,
                        j,
                        principal,
                        run,
                        a.step_id,
                        attempt,
                        version,
                        old_owner,
                    ) == 1,
                    "attempt write conflict"
                );
                *old = a.clone();
            }
            previous => {
                if let Some(old) = previous {
                    ensure!(
                        matches!(old.status, Status::Returned | Status::Succeeded)
                            && a.attempt == old.attempt + 1
                            && a.version > old.version,
                        "stale revision"
                    );
                }
                ensure!(
                    a.status == Status::Queued
                        && a.child_session_id.is_none()
                        && a.started_at_ms.is_none()
                        && a.finished_at_ms.is_none()
                        && a.turn.is_none()
                        && a.evidence_refs.is_empty(),
                    "expected unclaimed step"
                );
                ensure!(
                    execute!(
                        tx,
                        INSERT_ATTEMPT,
                        p,
                        c,
                        u,
                        j,
                        principal,
                        run,
                        a.step_id,
                        attempt,
                        version,
                        json,
                    ) == 1,
                    "attempt insert conflict"
                );
                snapshot.attempts.push(a.clone());
            }
        }
    }
    let seq = to_i64(delta.run.seq, "seq")?;
    let json = serde_json::to_string(delta)?;
    ensure!(
        execute!(tx, APPEND_EVENT, p, c, u, j, principal, run, seq, json) == 1,
        "event insert conflict"
    );
    Ok(())
}

fn validate_change(old: &Attempt, next: &Attempt) -> Result<()> {
    ensure!(
        old.version == next.version
            && old.agent_key == next.agent_key
            && old.phase == next.phase
            && old.dependencies == next.dependencies
            && old.requested_model == next.requested_model,
        "attempt identity changed"
    );
    if let Some(child) = &next.child_session_id {
        validate_id("child session", child)?;
    }
    ensure!(
        old.child_session_id.is_none() || old.child_session_id == next.child_session_id,
        "child session changed"
    );
    ensure!(old.turn.is_none() || old.turn == next.turn, "attempt turn changed");
    ensure!(
        old.evidence_refs.iter().all(|r| next.evidence_refs.contains(r)),
        "lost attempt evidence"
    );
    match old.status {
        Status::Queued => ensure!(
            matches!(next.status, Status::Running | Status::Cancelled | Status::Blocked)
                && next.child_session_id.is_none()
                && next.turn.is_none(),
            "invalid claim"
        ),
        Status::Running => ensure!(
            !matches!(next.status, Status::Accepted | Status::Queued)
                && old.started_at_ms == next.started_at_ms
                && next != old,
            "invalid callback"
        ),
        _ => anyhow::bail!("attempt already closed"),
    }
    Ok(())
}
