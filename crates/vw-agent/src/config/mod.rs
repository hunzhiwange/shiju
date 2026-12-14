use std::path::Path;
pub use agent_config::runtime::*;
pub mod schema;
pub mod traits;
#[cfg(not(target_arch = "wasm32"))]
pub use agent_config::store;

pub(crate) async fn get_current() -> Result<Config, Error> {
    let tenant = crate::session::ui_store::current_tenant_scope();
    let directory = crate::project::instance::directory();
    if directory.is_empty() {
        get_global_for_tenant(&tenant).await
    } else {
        get_project_for_tenant(&tenant, Path::new(&directory)).await
    }
}
