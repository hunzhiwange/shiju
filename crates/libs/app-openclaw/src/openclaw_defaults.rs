pub use app_openclaw_config_rules::defaults::*;
use app_provider_native::providers::{
    live::{commit::{AppState, ProviderTransactions}, write_guard::WriteError},
    openclaw::OpenClawFiles,
};
use vw_api_transport::id::TenantScope;

pub fn set_agents_defaults(
    files: &mut OpenClawFiles,
    tx: &ProviderTransactions,
    tenant: &TenantScope,
    expected: &AppState,
    defaults: &OpenClawAgentsDefaults,
    unchanged: impl Fn() -> bool,
) -> Result<(), WriteError> {
    let (name, pre) = files.snapshot()?;
    let next = prepare_agents_defaults(pre.as_deref(), defaults)?;
    files.apply(tx, tenant, expected, name, pre.as_deref(), next, unchanged)
}
