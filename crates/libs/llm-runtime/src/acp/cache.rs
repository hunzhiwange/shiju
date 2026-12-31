use acp_client::AcpClient;
use acp_types::AcpJsonRpcMessage;
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::mpsc;
use web_time::Instant;

pub const DEFAULT_SESSION_MODEL_IDLE_TTL: Duration = Duration::from_secs(600);

pub static ACP_CLIENT_CACHE: LazyLock<Mutex<HashMap<String, Arc<CachedAcpClient>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub struct CachedAcpClient {
    pub permission_confirmation:
        Arc<parking_lot::Mutex<Option<acp_host_io::permissions::PermissionConfirmation>>>,
    pub tenant: vw_api_transport::TenantScope,
    pub runtime_identity: Option<String>,
    pub client: Arc<AcpClient>,
    pub(super) validate_skill_view: Option<Box<dyn Fn() -> Result<(), crate::Error> + Send + Sync>>,
    pub prompt_lock: Arc<tokio::sync::Mutex<()>>,
    pub output_tx: Arc<Mutex<Option<mpsc::UnboundedSender<AcpJsonRpcMessage>>>>,
    pub worktree_use: Mutex<Option<Arc<std::fs::File>>>,
    pub(super) launch_profile: Option<Arc<super::model_source::profile::AcpLaunchProfile>>,
    pub(super) resolved_acp_cfg: Option<agent_config::schema::AcpAgentConfig>,
    pub(super) session_model_lease_key: Option<String>,
    pub(super) last_used_at: Mutex<Instant>,
    pub(super) idle_ttl: Option<Duration>,
    pub(super) use_generation: AtomicU64,
}

#[allow(dead_code)]
impl CachedAcpClient {
    pub(super) fn touch(&self) -> u64 {
        *self.last_used_at.lock() = Instant::now();
        self.use_generation.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
    }

    pub(super) fn use_generation(&self) -> u64 {
        self.use_generation.load(Ordering::Acquire)
    }

    pub(super) fn idle_ttl(&self) -> Option<Duration> {
        self.idle_ttl
    }

    pub(super) fn is_idle_expired(&self) -> bool {
        let Some(ttl) = self.idle_ttl else {
            return false;
        };
        self.last_used_at.lock().elapsed() >= ttl
    }

    pub(super) fn is_session_model_leased(&self) -> bool {
        self.session_model_lease_key.is_some() && self.launch_profile.is_some()
    }

    pub(super) fn is_lease_valid(&self) -> bool {
        if self.is_idle_expired() {
            return false;
        }
        if let Some(validate) = &self.validate_skill_view
            && validate().is_err()
        {
            return false;
        }
        if let Some(profile) = &self.launch_profile {
            if !profile.binding.accepts(profile.binding.bearer_token(), profile.binding.identity())
            {
                return false;
            }
            if profile.validate_managed_mcp().is_err() {
                return false;
            }
            let lifecycle = self.client.get_agent_lifecycle_snapshot();
            if lifecycle.pid.is_none() && lifecycle.last_exit.is_some() {
                return false;
            }
        }
        true
    }
}

// Keep only in-flight cancellation handles. Draft processes and catalogs never enter the chat cache.
#[derive(Clone, Hash, PartialEq, Eq)]
struct DraftKey {
    tenant: vw_api_transport::TenantScope,
    gateway: String,
    identity: String,
    form: String,
    project: String,
    directory: std::path::PathBuf,
    backend: String,
}

type DraftStop = Arc<tokio_util::sync::CancellationToken>;
static DRAFTS: LazyLock<Mutex<HashMap<DraftKey, DraftStop>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) struct DraftRequest {
    key: DraftKey,
    pub stop: DraftStop,
}

impl DraftRequest {
    pub fn begin(
        tenant: vw_api_transport::TenantScope,
        scope: &super::host::DraftScope<'_>,
    ) -> Self {
        let key = DraftKey {
            tenant,
            gateway: scope.gateway.into(),
            identity: scope.identity.into(),
            form: scope.form.into(),
            project: scope.project.into(),
            directory: scope.directory.into(),
            backend: scope.backend.into(),
        };
        let stop = Arc::new(tokio_util::sync::CancellationToken::new());
        let previous = DRAFTS.lock().insert(key.clone(), stop.clone());
        if let Some(previous) = previous {
            previous.cancel();
        }
        Self { key, stop }
    }
}

impl Drop for DraftRequest {
    fn drop(&mut self) {
        let mut drafts = DRAFTS.lock();
        if drafts.get(&self.key).is_some_and(|stop| Arc::ptr_eq(stop, &self.stop)) {
            drafts.remove(&self.key);
        }
    }
}
