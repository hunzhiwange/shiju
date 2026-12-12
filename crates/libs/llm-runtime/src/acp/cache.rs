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
