use std::{
    fs::{self, DirBuilder, OpenOptions},
    num::{NonZeroU32, NonZeroU64},
    path::{Path, PathBuf},
    time::Duration,
};

use parking_lot::Mutex;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[cfg(target_os = "macos")]
use vw_api_acp_model::native_options::AcpNativeSelection;
use vw_api_transport::ProjectScope;
use vw_api_types::cli_workbench::{
    CliWorkbenchAcpOptions, CliWorkbenchAgentActivity, CliWorkbenchRecoveryReason,
};

use super::MAX_SESSIONS_PER_PROJECT;

#[cfg(test)]
#[path = "recovery_store_tests.rs"]
mod tests;

const STORE_DIRECTORY: &str = "cli-workbench";
const DATABASE_FILE: &str = "recovery.sqlite3";
const MAX_AUTOMATIC_RECOVERY_ATTEMPTS: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryStoreError {
    InvalidRecord,
    NotFound,
    NotEligible,
    AtCapacity,
    Conflict,
    StaleAttempt,
    Unavailable,
}

use RecoveryStoreError as Error;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum RecoveryTarget {
    NativeCodex,
    NativeAgy,
    NativeCli { app_id: String },
    ManagedCodex { model: String },
    Acp { agent: String, options: CliWorkbenchAcpOptions },
}

impl RecoveryTarget {
    fn is_valid(&self) -> bool {
        match self {
            Self::NativeCodex | Self::NativeAgy => true,
            Self::NativeCli { app_id } => {
                gateway_agent_apps::launch::RECOVERABLE_EXTRA_NATIVE_CLIS.contains(&app_id.as_str())
            }
            Self::ManagedCodex { model } => valid_identifier(model),
            Self::Acp { agent, options } => {
                valid_identifier(agent)
                    && options.employee_target.is_none()
                    && options.valid_native_selection()
                    && options.model.as_deref().is_none_or(valid_identifier)
            }
        }
    }

    pub(super) fn allows_unreferenced_recovery(&self) -> bool {
        matches!(self, Self::NativeAgy)
            || matches!(self, Self::NativeCli { app_id } if app_id == "kimi")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RecoveryLaunch {
    pub host_id: String,
    pub directory: String,
    pub target: RecoveryTarget,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum NativeSessionRef {
    Codex { id: Uuid, installation_id: String },
    Agy { id: Uuid, installation_id: String },
    NativeCli { app_id: String, id: String, installation_id: String },
    Acp { id: String, backend: String, installation_id: String },
}

impl NativeSessionRef {
    fn matches_target(&self, target: &RecoveryTarget) -> bool {
        match (self, target) {
            (
                Self::Codex { id, installation_id },
                RecoveryTarget::NativeCodex | RecoveryTarget::ManagedCodex { .. },
            ) => !id.is_nil() && valid_identifier(installation_id),
            (Self::Agy { id, installation_id }, RecoveryTarget::NativeAgy) => {
                !id.is_nil() && valid_identifier(installation_id)
            }
            (
                Self::NativeCli { app_id, id, installation_id },
                RecoveryTarget::NativeCli { app_id: target_app },
            ) => {
                app_id == target_app
                    && gateway_agent_apps::launch::RECOVERABLE_EXTRA_NATIVE_CLIS
                        .contains(&app_id.as_str())
                    && valid_identifier(id)
                    && valid_identifier(installation_id)
            }
            (Self::Acp { id, backend, installation_id }, RecoveryTarget::Acp { options, .. }) => {
                options
                    .acp_native_selection
                    .as_ref()
                    .is_none_or(|selection| &selection.backend == backend)
                    && valid_identifier(id)
                    && valid_identifier(backend)
                    && valid_identifier(installation_id)
            }
            _ => false,
        }
    }

    fn occupancy_key(&self) -> (String, String) {
        match self {
            Self::Codex { id, .. } => ("codex".to_owned(), id.to_string()),
            Self::Agy { id, .. } => ("agy".to_owned(), id.to_string()),
            Self::NativeCli { app_id, id, .. } => (format!("native:{app_id}"), id.clone()),
            Self::Acp { id, backend, .. } => (format!("acp:{backend}"), id.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ProcessIdentity {
    pub pid: NonZeroU32,
    pub started_at: NonZeroU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct AttemptOwner {
    pub boot_id: Uuid,
    pub gateway: ProcessIdentity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RecoveryAttempt {
    pub generation: i64,
    pub owner: AttemptOwner,
    pub child: Option<ProcessIdentity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RecoveryState {
    Starting,
    Running,
    Exited,
    Interrupted,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AttemptOutcome {
    Exited,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecoveryRequest {
    Automatic { round: Uuid },
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RecoveryRecord {
    pub session_id: String,
    pub launch: RecoveryLaunch,
    pub reference: Option<NativeSessionRef>,
    pub auto_resume: bool,
    pub state: RecoveryState,
    pub activity: Option<CliWorkbenchAgentActivity>,
    pub attempt: Option<RecoveryAttempt>,
    #[serde(default)]
    pub previous_turn_interrupted: bool,
    #[serde(default)]
    pub reopened: bool,
    #[serde(default)]
    pub reason: Option<CliWorkbenchRecoveryReason>,
    #[serde(default)]
    pub acp_peer_closed: bool,
    generation: i64,
    last_automatic_round: Option<Uuid>,
    #[serde(default)]
    automatic_attempts: u8,
}

impl RecoveryRecord {
    pub fn can_recover_automatically(&self) -> bool {
        self.auto_resume
            && self.state != RecoveryState::Stopped
            && (self.reference.is_some() || self.launch.target.allows_unreferenced_recovery())
            && !self.automatic_attempts_exhausted()
            && !self.reason.is_some_and(CliWorkbenchRecoveryReason::blocks_automatic_recovery)
    }

    pub(super) fn automatic_attempts_exhausted(&self) -> bool {
        self.automatic_attempts >= MAX_AUTOMATIC_RECOVERY_ATTEMPTS
    }

    #[cfg(target_os = "macos")]
    fn set_native(&mut self, selection: Option<AcpNativeSelection>) -> Result<(), Error> {
        let RecoveryTarget::Acp { options, .. } = &mut self.launch.target else {
            return Err(Error::NotEligible);
        };
        options.acp_native_selection = selection;
        if !self.launch.target.is_valid()
            || !self.reference.as_ref().is_some_and(|r| r.matches_target(&self.launch.target))
        {
            return Err(Error::InvalidRecord);
        }
        Ok(())
    }

    fn ensure_active(&self, generation: i64) -> Result<(), Error> {
        if self.state == RecoveryState::Stopped
            || self.attempt.is_none_or(|attempt| attempt.generation != generation)
        {
            return Err(Error::StaleAttempt);
        }
        Ok(())
    }
}

pub(super) struct RecoveryStore {
    database: Mutex<Connection>,
}

impl RecoveryStore {
    pub fn open_local() -> Result<Self, Error> {
        Self::open(&crate::global::paths().state)
    }

    pub fn open(state_directory: &Path) -> Result<Self, Error> {
        let path = prepare_private_database(state_directory)?;
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let database = Connection::open_with_flags(&path, flags).map_err(database_error)?;
        database.busy_timeout(Duration::from_secs(2)).map_err(database_error)?;
        database
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS workbench_recovery (
                    platform TEXT NOT NULL,
                    company TEXT NOT NULL,
                    account TEXT NOT NULL,
                    project TEXT NOT NULL,
                    session_id TEXT NOT NULL,
                    generation INTEGER NOT NULL,
                    occupied_host TEXT,
                    occupied_provider TEXT,
                    occupied_reference TEXT,
                    snapshot TEXT NOT NULL,
                    PRIMARY KEY (platform, company, account, project, session_id)
                );
                CREATE UNIQUE INDEX IF NOT EXISTS workbench_recovery_native_attempt
                    ON workbench_recovery (occupied_host, occupied_provider, occupied_reference)
                    WHERE occupied_reference IS NOT NULL;
                CREATE TABLE IF NOT EXISTS workbench_acp_requests (
                    platform TEXT NOT NULL, company TEXT NOT NULL, account TEXT NOT NULL,
                    project TEXT NOT NULL, request_id TEXT NOT NULL,
                    PRIMARY KEY (platform, company, account, project, request_id)
                );",
            )
            .map_err(database_error)?;
        Ok(Self { database: Mutex::new(database) })
    }

    pub fn create(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        launch: RecoveryLaunch,
        auto_resume: bool,
        owner: AttemptOwner,
    ) -> Result<RecoveryRecord, Error> {
        let directory = Path::new(&launch.directory);
        if !valid_identifier(session_id)
            || !valid_identifier(&launch.host_id)
            || !launch.target.is_valid()
            || owner.boot_id.is_nil()
            || !directory.is_absolute()
            || !directory
                .canonicalize()
                .is_ok_and(|path| path.as_os_str() == directory.as_os_str() && path.is_dir())
        {
            return Err(Error::InvalidRecord);
        }
        let acp_peer_closed = matches!(launch.target, RecoveryTarget::Acp { .. });
        let record = RecoveryRecord {
            session_id: session_id.to_owned(),
            launch,
            reference: None,
            auto_resume,
            state: RecoveryState::Starting,
            activity: None,
            attempt: Some(RecoveryAttempt { generation: 1, owner, child: None }),
            generation: 1,
            previous_turn_interrupted: false,
            reopened: false,
            reason: None,
            last_automatic_round: None,
            automatic_attempts: 0,
            acp_peer_closed,
        };
        self.write(|tx| {
            let [platform, company, account, project] = scope_parts(scope);
            let count: usize = tx
                .query_row(
                    "SELECT count(*) FROM workbench_recovery
                     WHERE platform = ?1 AND company = ?2 AND account = ?3 AND project = ?4",
                    params![platform, company, account, project],
                    |row| row.get(0),
                )
                .map_err(database_error)?;
            if count >= MAX_SESSIONS_PER_PROJECT {
                return Err(Error::AtCapacity);
            }
            tx.execute(
                "INSERT INTO workbench_recovery
                 (platform, company, account, project, session_id, generation, snapshot)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    platform,
                    company,
                    account,
                    project,
                    session_id,
                    record.generation,
                    encode(&record)?
                ],
            )
            .map_err(database_error)?;
            Ok(record)
        })
    }

    pub fn get(&self, scope: &ProjectScope, session_id: &str) -> Result<RecoveryRecord, Error> {
        load(&self.database.lock(), scope, session_id)
    }

    pub fn list(&self, scope: &ProjectScope) -> Result<Vec<RecoveryRecord>, Error> {
        let database = self.database.lock();
        let mut query = database
            .prepare(
                "SELECT snapshot FROM workbench_recovery
                 WHERE platform = ?1 AND company = ?2 AND account = ?3 AND project = ?4
                 ORDER BY session_id",
            )
            .map_err(database_error)?;
        let [platform, company, account, project] = scope_parts(scope);
        let rows = query
            .query_map(params![platform, company, account, project], |row| row.get::<_, String>(0))
            .map_err(database_error)?;
        rows.map(|row| decode(&row.map_err(database_error)?)).collect()
    }

    pub fn occupied_references(
        &self,
        host_id: &str,
        provider: &str,
    ) -> Result<std::collections::HashSet<String>, Error> {
        let database = self.database.lock();
        let mut query = database
            .prepare(
                "SELECT occupied_reference FROM workbench_recovery
                 WHERE occupied_host = ?1 AND occupied_provider = ?2
                   AND occupied_reference IS NOT NULL",
            )
            .map_err(database_error)?;
        let rows = query
            .query_map(params![host_id, provider], |row| row.get::<_, String>(0))
            .map_err(database_error)?;
        rows.map(|row| row.map_err(database_error)).collect()
    }

    pub fn claim(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        host_id: &str,
        request: RecoveryRequest,
        owner: AttemptOwner,
    ) -> Result<RecoveryRecord, Error> {
        if owner.boot_id.is_nil() {
            return Err(Error::InvalidRecord);
        }
        self.change(scope, session_id, |record| {
            if record.launch.host_id != host_id
                || record.state == RecoveryState::Stopped
                || (record.reference.is_none()
                    && !record.launch.target.allows_unreferenced_recovery())
            {
                return Err(Error::NotEligible);
            }
            if record.attempt.is_some() {
                return Err(Error::Conflict);
            }
            if let RecoveryRequest::Automatic { round } = request {
                if round.is_nil() {
                    return Err(Error::InvalidRecord);
                }
                if !record.can_recover_automatically() || record.last_automatic_round == Some(round)
                {
                    return Err(Error::NotEligible);
                }
                record.last_automatic_round = Some(round);
                record.automatic_attempts += 1;
            }
            record.generation = record.generation.checked_add(1).ok_or(Error::Unavailable)?;
            record.previous_turn_interrupted = ((!record.reopened
                || matches!(record.launch.target, RecoveryTarget::Acp { .. }))
                && record.previous_turn_interrupted)
                || matches!(
                    record.activity,
                    Some(
                        CliWorkbenchAgentActivity::Working | CliWorkbenchAgentActivity::NeedsInput
                    )
                );
            record.reopened = false;
            record.acp_peer_closed = false;
            record.reason = None;
            record.state = RecoveryState::Starting;
            record.attempt =
                Some(RecoveryAttempt { generation: record.generation, owner, child: None });
            Ok(())
        })
    }

    #[cfg(target_os = "macos")]
    pub fn begin_acp_turn(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        owner: AttemptOwner,
        request_id: &str,
    ) -> Result<RecoveryRecord, Error> {
        self.change_in_transaction(scope, session_id, |tx, record| {
            if !matches!(record.launch.target, RecoveryTarget::Acp { .. })
                || record.state == RecoveryState::Stopped
                || record.attempt.is_some_and(|attempt| attempt.owner != owner)
            {
                return Err(Error::NotEligible);
            }
            let [platform, company, account, project] = scope_parts(scope);
            tx.execute(
                "INSERT INTO workbench_acp_requests (platform, company, account, project, request_id)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![platform, company, account, project, request_id],
            ).map_err(database_error)?;
            if record.attempt.is_none() {
                record.generation = record.generation.checked_add(1).ok_or(Error::Unavailable)?;
            }
            record.attempt = Some(RecoveryAttempt { generation: record.generation, owner, child: None });
            record.state = RecoveryState::Running;
            record.acp_peer_closed = false;
            record.activity = Some(CliWorkbenchAgentActivity::Working);
            record.previous_turn_interrupted = false;
            Ok(())
        })
    }

    #[cfg(target_os = "macos")]
    pub fn record_acp_peer(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        child: ProcessIdentity,
        reference: NativeSessionRef,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            if !matches!(reference, NativeSessionRef::Acp { .. })
                || !reference.matches_target(&record.launch.target)
                || record.reference.as_ref().is_some_and(|current| current != &reference)
            {
                return Err(Error::Conflict);
            }
            record.reference = Some(reference);
            record.attempt.as_mut().expect("validated active attempt").child = Some(child);
            Ok(())
        })
    }

    #[cfg(target_os = "macos")]
    pub fn release_stopped_acp(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        owner: AttemptOwner,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            if !matches!(record.launch.target, RecoveryTarget::Acp { .. })
                || record.state != RecoveryState::Stopped
                || record.attempt.is_some_and(|attempt| attempt.owner != owner)
            {
                return Err(Error::NotEligible);
            }
            record.attempt = None;
            Ok(())
        })
    }

    #[cfg(target_os = "macos")]
    pub fn update_acp_native(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        owner: AttemptOwner,
        selection: Option<AcpNativeSelection>,
    ) -> Result<(), Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            if record.attempt.is_none_or(|attempt| attempt.owner != owner) {
                return Err(Error::StaleAttempt);
            }
            record.set_native(selection)
        })
        .map(|_| ())
    }

    #[cfg(target_os = "macos")]
    pub fn confirm_acp_reopen(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        selection: Option<AcpNativeSelection>,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            record.set_native(selection)?;
            record.reopened = true;
            record.automatic_attempts = 0;
            record.state = RecoveryState::Running;
            record.activity = None;
            record.acp_peer_closed = true;
            Ok(())
        })
    }

    pub fn record_reference(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        reference: NativeSessionRef,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            if !reference.matches_target(&record.launch.target) {
                return Err(Error::InvalidRecord);
            }
            if record.reference.as_ref().is_some_and(|current| current != &reference) {
                return Err(Error::Conflict);
            }
            record.reference = Some(reference);
            Ok(())
        })
    }

    pub fn confirm_native_start(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        child: ProcessIdentity,
        reference: NativeSessionRef,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            if record.state != RecoveryState::Starting
                || record.attempt.and_then(|attempt| attempt.child) != Some(child)
            {
                return Err(Error::StaleAttempt);
            }
            if !reference.matches_target(&record.launch.target) {
                return Err(Error::InvalidRecord);
            }
            if record.reference.as_ref().is_some_and(|current| current != &reference) {
                return Err(Error::Conflict);
            }
            record.reference = Some(reference);
            record.reopened = generation > 1;
            record.previous_turn_interrupted &= record.reopened;
            record.reason = None;
            record.automatic_attempts = 0;
            record.state = RecoveryState::Running;
            record.activity = None;
            Ok(())
        })
    }

    #[cfg(target_os = "macos")]
    pub fn confirm_unreferenced_native_start(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        child: ProcessIdentity,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            if !record.launch.target.allows_unreferenced_recovery()
                || record.reference.is_some()
                || record.state != RecoveryState::Starting
                || record.attempt.and_then(|attempt| attempt.child) != Some(child)
            {
                return Err(Error::StaleAttempt);
            }
            record.reopened = false;
            record.previous_turn_interrupted = false;
            record.reason = None;
            record.automatic_attempts = 0;
            record.state = RecoveryState::Running;
            record.activity = None;
            Ok(())
        })
    }

    #[cfg(target_os = "macos")]
    pub fn confirm_agy_unreferenced_start(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        child: ProcessIdentity,
    ) -> Result<RecoveryRecord, Error> {
        self.confirm_unreferenced_native_start(scope, session_id, generation, child)
    }

    #[cfg(target_os = "macos")]
    pub fn observe_runtime_native_reference(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        child: ProcessIdentity,
        reference: NativeSessionRef,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            if !record.launch.target.allows_unreferenced_recovery()
                || !reference.matches_target(&record.launch.target)
                || record.attempt.and_then(|attempt| attempt.child) != Some(child)
            {
                return Err(Error::StaleAttempt);
            }
            match record.state {
                RecoveryState::Starting => {
                    if record.reference.as_ref().is_some_and(|current| current != &reference) {
                        return Err(Error::Conflict);
                    }
                    record.reference = Some(reference);
                    record.reopened = generation > 1;
                    record.previous_turn_interrupted &= record.reopened;
                    record.reason = None;
                    record.automatic_attempts = 0;
                    record.state = RecoveryState::Running;
                    record.activity = None;
                    Ok(())
                }
                RecoveryState::Running => {
                    record.reference = Some(reference);
                    record.reason = None;
                    Ok(())
                }
                _ => Err(Error::StaleAttempt),
            }
        })
    }

    #[cfg(target_os = "macos")]
    pub fn observe_agy_reference(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        child: ProcessIdentity,
        reference: NativeSessionRef,
    ) -> Result<RecoveryRecord, Error> {
        self.observe_runtime_native_reference(scope, session_id, generation, child, reference)
    }

    pub fn record_process(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        child: ProcessIdentity,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            let attempt = record.attempt.as_mut().ok_or(Error::StaleAttempt)?;
            if attempt.child.is_some_and(|current| current != child) {
                return Err(Error::Conflict);
            }
            attempt.child = Some(child);
            Ok(())
        })
    }

    pub fn mark_running(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        activity: Option<CliWorkbenchAgentActivity>,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            record.state = RecoveryState::Running;
            record.activity = activity;
            Ok(())
        })
    }

    pub fn observe_activity(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        activity: CliWorkbenchAgentActivity,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            if record.state != RecoveryState::Running {
                return Err(Error::NotEligible);
            }
            record.activity = Some(activity);
            Ok(())
        })
    }

    pub fn finish(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        outcome: AttemptOutcome,
    ) -> Result<RecoveryRecord, Error> {
        self.finish_with_reason(scope, session_id, generation, outcome, None)
    }

    pub fn finish_with_reason(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        outcome: AttemptOutcome,
        reason: Option<CliWorkbenchRecoveryReason>,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.ensure_active(generation)?;
            record.reason = reason;
            record.state = match outcome {
                AttemptOutcome::Exited => RecoveryState::Exited,
                AttemptOutcome::Interrupted => RecoveryState::Interrupted,
            };
            record.attempt = None;
            Ok(())
        })
    }

    #[cfg(target_os = "macos")]
    pub fn adopt_attempt(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        generation: i64,
        owner: AttemptOwner,
        child: ProcessIdentity,
    ) -> Result<RecoveryRecord, Error> {
        if owner.boot_id.is_nil() {
            return Err(Error::InvalidRecord);
        }
        self.change(scope, session_id, |record| {
            if record.state == RecoveryState::Stopped {
                return Err(Error::NotEligible);
            }
            let attempt = record.attempt.as_mut().ok_or(Error::StaleAttempt)?;
            if attempt.generation != generation
                || attempt.owner.boot_id != owner.boot_id
                || attempt.child != Some(child)
            {
                return Err(Error::StaleAttempt);
            }
            attempt.owner = owner;
            Ok(())
        })
    }

    pub fn release_ended_attempt(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        host_id: &str,
        observed: RecoveryAttempt,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            if record.launch.host_id != host_id {
                return Err(Error::NotEligible);
            }
            if record.attempt != Some(observed) {
                return Err(Error::StaleAttempt);
            }
            if record.state != RecoveryState::Stopped {
                record.state = RecoveryState::Interrupted;
            }
            record.attempt = None;
            Ok(())
        })
    }

    pub fn disable_auto_resume(
        &self,
        scope: &ProjectScope,
        session_id: &str,
    ) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.auto_resume = false;
            Ok(())
        })
    }

    pub fn stop(&self, scope: &ProjectScope, session_id: &str) -> Result<RecoveryRecord, Error> {
        self.change(scope, session_id, |record| {
            record.auto_resume = false;
            record.state = RecoveryState::Stopped;
            Ok(())
        })
    }

    fn change(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        update: impl FnOnce(&mut RecoveryRecord) -> Result<(), Error>,
    ) -> Result<RecoveryRecord, Error> {
        self.change_in_transaction(scope, session_id, |_, record| update(record))
    }

    fn change_in_transaction(
        &self,
        scope: &ProjectScope,
        session_id: &str,
        update: impl FnOnce(&Transaction<'_>, &mut RecoveryRecord) -> Result<(), Error>,
    ) -> Result<RecoveryRecord, Error> {
        self.write(|tx| {
            let mut record = load(tx, scope, session_id)?;
            let previous_generation = record.generation;
            update(tx, &mut record)?;
            let [platform, company, account, project] = scope_parts(scope);
            let occupancy = record
                .reference
                .as_ref()
                .filter(|_| record.attempt.is_some())
                .map(NativeSessionRef::occupancy_key);
            let changed = tx
                .execute(
                    "UPDATE workbench_recovery
                     SET generation = ?7, occupied_host = ?8, occupied_provider = ?9,
                         occupied_reference = ?10, snapshot = ?11
                     WHERE platform = ?1 AND company = ?2 AND account = ?3 AND project = ?4
                       AND session_id = ?5 AND generation = ?6",
                    params![
                        platform,
                        company,
                        account,
                        project,
                        session_id,
                        previous_generation,
                        record.generation,
                        occupancy.as_ref().map(|_| record.launch.host_id.as_str()),
                        occupancy.as_ref().map(|(provider, _)| provider.as_str()),
                        occupancy.as_ref().map(|(_, reference)| reference.as_str()),
                        encode(&record)?,
                    ],
                )
                .map_err(database_error)?;
            if changed != 1 {
                return Err(Error::StaleAttempt);
            }
            Ok(record)
        })
    }

    fn write<T>(
        &self,
        apply: impl FnOnce(&Transaction<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut database = self.database.lock();
        let tx = database
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(database_error)?;
        let value = apply(&tx)?;
        tx.commit().map_err(database_error)?;
        Ok(value)
    }
}

fn scope_parts(scope: &ProjectScope) -> [&str; 4] {
    let tenant = scope.tenant_scope();
    [
        tenant.platform_id().as_ref(),
        tenant.company_id().as_ref(),
        tenant.user_id().as_ref(),
        scope.project_id().as_ref(),
    ]
}

fn load(
    database: &Connection,
    scope: &ProjectScope,
    session_id: &str,
) -> Result<RecoveryRecord, Error> {
    let [platform, company, account, project] = scope_parts(scope);
    let snapshot: String = database
        .query_row(
            "SELECT snapshot FROM workbench_recovery
             WHERE platform = ?1 AND company = ?2 AND account = ?3 AND project = ?4
               AND session_id = ?5",
            params![platform, company, account, project, session_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(database_error)?
        .ok_or(Error::NotFound)?;
    decode(&snapshot)
}

fn encode(record: &RecoveryRecord) -> Result<String, Error> {
    serde_json::to_string(record).map_err(|_| Error::Unavailable)
}

fn decode(snapshot: &str) -> Result<RecoveryRecord, Error> {
    let record: RecoveryRecord = serde_json::from_str(snapshot).map_err(|_| Error::Unavailable)?;
    if let RecoveryTarget::Acp { options, .. } = &record.launch.target
        && (!record.launch.target.is_valid()
            || (options.acp_native_selection.is_some()
                && record
                    .reference
                    .as_ref()
                    .is_some_and(|reference| !reference.matches_target(&record.launch.target))))
    {
        return Err(Error::InvalidRecord);
    }
    Ok(record)
}

fn database_error(error: rusqlite::Error) -> Error {
    match error {
        rusqlite::Error::SqliteFailure(code, _)
            if matches!(
                code.extended_code,
                rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
                    | rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
            ) =>
        {
            Error::Conflict
        }
        _ => Error::Unavailable,
    }
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

fn prepare_private_database(state_directory: &Path) -> Result<PathBuf, Error> {
    let directory = state_directory.join(STORE_DIRECTORY);
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
        builder.mode(0o700);
        options.mode(0o600);
    }
    builder.create(&directory).map_err(|_| Error::Unavailable)?;
    let parent = fs::symlink_metadata(&directory).map_err(|_| Error::Unavailable)?;
    if !parent.is_dir() {
        return Err(Error::Unavailable);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if parent.mode() & 0o077 != 0 {
            return Err(Error::Unavailable);
        }
    }
    let directory = directory.canonicalize().map_err(|_| Error::Unavailable)?;
    let path = directory.join(DATABASE_FILE);
    match options.open(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(Error::Unavailable),
    }
    let file = fs::symlink_metadata(&path).map_err(|_| Error::Unavailable)?;
    if !file.is_file() {
        return Err(Error::Unavailable);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if file.mode() & 0o077 != 0 || file.nlink() != 1 {
            return Err(Error::Unavailable);
        }
    }
    Ok(path)
}
