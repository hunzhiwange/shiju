//! Private snapshots, separate from messages, model output and stream events.
use crate::turn_diff::TurnDiffTracker;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex, Weak},
};
use tool_types::CommittedFileDelta;
use vw_api_session::{SessionChangeCoverage, SessionChangeFileDetail};
use vw_api_transport::TenantScope;

#[derive(Default, Serialize, Deserialize)]
struct History {
    revision: u64,
    session: TurnDiffTracker,
    turns: BTreeMap<String, TurnDiffTracker>,
}

pub struct Snapshot {
    pub revision: u64,
    pub coverage: SessionChangeCoverage,
    pub files: Vec<SessionChangeFileDetail>,
}

#[derive(Default)]
struct Active {
    parents: BTreeMap<String, String>,
    revisions: BTreeMap<String, u64>,
    deleted: bool,
}

struct Store {
    path: PathBuf,
    active: Mutex<Active>,
}

static STORES: LazyLock<Mutex<BTreeMap<PathBuf, Weak<Store>>>> = LazyLock::new(Default::default);

fn store(tenant: &TenantScope, project: &str, directory: &str, session: &str) -> Arc<Store> {
    let scope = crate::compaction_checkpoint::scope_for_directory(tenant, directory);
    let key = serde_json::json!([scope, project, session]).to_string();
    let path =
        agent_paths::paths().state.join("turn_history").join(hex::encode(Sha256::digest(key)));
    let mut stores = STORES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = stores.get(&path).and_then(Weak::upgrade) {
        return existing;
    }
    stores.retain(|_, entry| entry.strong_count() != 0);
    let store = Arc::new(Store { path: path.clone(), active: Mutex::default() });
    stores.insert(path, Arc::downgrade(&store));
    store
}

impl Store {
    fn load(&self) -> anyhow::Result<History> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(History::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn save(&self, history: &History) -> anyhow::Result<()> {
        let parent = self.path.parent().expect("history directory");
        let mut directory = fs::DirBuilder::new();
        directory.recursive(true);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
            directory.mode(0o700);
            options.mode(0o600);
        }
        directory.create(parent)?;
        let temp = self.path.with_extension(uuid::Uuid::new_v4().to_string());
        let mut file = io::BufWriter::new(options.open(&temp)?);
        let result = (|| -> anyhow::Result<()> {
            serde_json::to_writer(&mut file, history)?;
            file.flush()?;
            file.get_ref().sync_all()?;
            drop(file);
            fs::rename(&temp, &self.path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

// The gateway allocates both IDs before the assistant message exists on disk.
pub struct TurnBinding {
    store: Arc<Store>,
    assistant: String,
}

pub fn bind_turn(
    tenant: &TenantScope,
    project: &str,
    directory: &str,
    session: &str,
    user: &str,
    assistant: &str,
) -> TurnBinding {
    let store = store(tenant, project, directory, session);
    store
        .active
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .parents
        .insert(assistant.into(), user.into());
    TurnBinding { store, assistant: assistant.into() }
}

impl Drop for TurnBinding {
    fn drop(&mut self) {
        let mut active = self.store.active.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(user) = active.parents.remove(&self.assistant)
            && !active.parents.values().any(|id| id == &user)
        {
            active.revisions.remove(&user);
        }
    }
}

impl TurnBinding {
    /// Only visible after the atomic rename has succeeded.
    pub fn committed_revision(&self) -> Option<u64> {
        let active = self.store.active.lock().unwrap_or_else(|e| e.into_inner());
        active.revisions.get(active.parents.get(&self.assistant)?).copied()
    }

    pub fn incomplete(&self) {
        if let Some(batch) = begin(self.store.clone(), &self.assistant) {
            batch.incomplete();
        }
    }
}

pub(crate) fn collect(
    tenant: &TenantScope,
    project: &str,
    directory: &str,
    session: &str,
    assistant: &str,
) -> Option<Batch> {
    begin(store(tenant, project, directory, session), assistant)
}

fn begin(store: Arc<Store>, assistant: &str) -> Option<Batch> {
    let user =
        store.active.lock().unwrap_or_else(|e| e.into_inner()).parents.get(assistant)?.clone();
    Some(Batch(Arc::new(Pending { store, user, deltas: Mutex::default() })))
}

#[derive(Clone)]
pub(crate) struct Batch(Arc<Pending>);

impl Batch {
    pub(crate) fn record(&self, delta: CommittedFileDelta) {
        self.0.deltas.lock().unwrap_or_else(|e| e.into_inner()).push(delta);
    }

    pub(crate) fn incomplete(&self) {
        self.record(CommittedFileDelta {
            root: PathBuf::new(),
            call_id: String::new(),
            sequence: 0,
            change: None,
        });
    }
}

struct Pending {
    store: Arc<Store>,
    user: String,
    deltas: Mutex<Vec<CommittedFileDelta>>,
}

// The last worker owns the flush even when the caller cancels or unwinds.
impl Drop for Pending {
    fn drop(&mut self) {
        let deltas = std::mem::take(self.deltas.get_mut().unwrap_or_else(|e| e.into_inner()));
        if deltas.is_empty() {
            return;
        }
        let mut active = self.store.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.deleted {
            return;
        }
        let result = self.store.load().and_then(|mut history| {
            history
                .turns
                .entry(self.user.clone())
                .or_default()
                .track_batch("local", deltas.iter().cloned());
            history.session.track_batch("local", deltas);
            history.revision += 1;
            self.store.save(&history)?;
            active.revisions.insert(self.user.clone(), history.revision);
            Ok(())
        });
        if result.is_err() {
            tracing::warn!("failed to persist session change history");
        }
    }
}

pub(crate) fn active_user(
    tenant: &TenantScope,
    project: &str,
    directory: &str,
    session: &str,
    message: &str,
) -> Option<String> {
    let store = store(tenant, project, directory, session);
    let active = store.active.lock().unwrap_or_else(|e| e.into_inner());
    active
        .parents
        .get(message)
        .or_else(|| active.parents.values().find(|id| id.as_str() == message))
        .cloned()
}

pub fn read_history(
    tenant: &TenantScope,
    project: &str,
    directory: &str,
    session: &str,
    user: Option<&str>,
) -> anyhow::Result<Option<Snapshot>> {
    Ok(read_tracker(tenant, project, directory, session, user)?.map(|(revision, mut tracker)| {
        Snapshot { revision, coverage: tracker.coverage(), files: tracker.files() }
    }))
}

pub(crate) fn read_tracker(
    tenant: &TenantScope,
    project: &str,
    directory: &str,
    session: &str,
    user: Option<&str>,
) -> anyhow::Result<Option<(u64, TurnDiffTracker)>> {
    let store = store(tenant, project, directory, session);
    let active = store.active.lock().unwrap_or_else(|e| e.into_inner());
    if active.deleted {
        return Ok(None);
    }
    let mut history = store.load()?;
    if history.revision == 0 {
        return Ok(None);
    }
    drop(active);
    let tracker = match user {
        Some(id) => history.turns.remove(id),
        None => Some(history.session),
    };
    Ok(tracker.map(|tracker| (history.revision, tracker)))
}

pub(crate) fn remove_history(
    tenant: &TenantScope,
    project: &str,
    directory: &str,
    session: &str,
) -> anyhow::Result<()> {
    let store = store(tenant, project, directory, session);
    let mut active = store.active.lock().unwrap_or_else(|e| e.into_inner());
    active.deleted = true;
    active.parents.clear();
    match fs::remove_file(&store.path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
