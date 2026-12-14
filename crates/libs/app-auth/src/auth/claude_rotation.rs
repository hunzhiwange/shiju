use crate::providers::live::{commit::ProviderTransactions, write_guard::WriteError};
use vw_api_app_identity::AppId;
use vw_api_transport::id::TenantScope;

pub fn default_login_available(
    tx: &ProviderTransactions,
    tenant: &TenantScope,
    state: &crate::providers::live::commit::AppState,
) -> Result<bool, WriteError> {
    if state.pointer.as_ref().is_some_and(|p| &p.tenant != tenant)
        || state.mode_tenant.as_ref().is_some_and(|owner| owner != tenant)
        || tx.pending(AppId::Claude)?.is_some()
    {
        return Err(WriteError::Conflict);
    }
    Ok(tx.claude_directory(tenant)?.is_none() && std::env::var_os("CLAUDE_CONFIG_DIR").is_none())
}

pub(crate) use app_auth_claude::claude_rotation::check_generation;
pub use app_auth_claude::claude_rotation::expiry;
