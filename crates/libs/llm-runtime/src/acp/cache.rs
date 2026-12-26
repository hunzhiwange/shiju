use std::{collections::HashMap, sync::{Arc, LazyLock}};
use parking_lot::Mutex;
use tokio::sync::mpsc;
use acp_client::AcpClient;
use acp_types::AcpJsonRpcMessage;
pub static ACP_CLIENT_CACHE: LazyLock<Mutex<HashMap<String, Arc<CachedAcpClient>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub struct CachedAcpClient {
    pub permission_confirmation: Arc<parking_lot::Mutex<Option<acp_host_io::permissions::PermissionConfirmation>>>,
    pub tenant: vw_api_transport::TenantScope,
    pub runtime_identity: Option<String>,
    pub client: Arc<AcpClient>,
    pub(super) validate_skill_view: Option<Box<dyn Fn() -> Result<(), crate::Error> + Send + Sync>>,
    pub prompt_lock: Arc<tokio::sync::Mutex<()>>,
    pub output_tx: Arc<Mutex<Option<mpsc::UnboundedSender<AcpJsonRpcMessage>>>>,
    pub worktree_use: Mutex<Option<Arc<std::fs::File>>>,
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
    pub fn begin(tenant: vw_api_transport::TenantScope, scope: &super::host::DraftScope<'_>) -> Self {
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
