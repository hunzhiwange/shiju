use crate::project;
#[cfg(test)]
use agent_gateway::instance::display_directory;
#[cfg(any(test, target_arch = "wasm32"))]
pub use agent_gateway::instance::{
    InstanceQuery, load_local_project, normalize_rel_path, resolve_directory,
};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub use agent_gateway::instance::{InstanceQuery, resolve_directory};
use gateway_types::ApiError;
#[cfg(any(test, target_arch = "wasm32"))]
use std::path::PathBuf;
pub async fn with_instance<T>(
    directory: String,
    f: impl FnOnce() -> project::BoxFuture<Result<T, ApiError>> + Send + 'static,
) -> Result<T, ApiError> {
    agent_gateway::instance::with_instance(
        directory,
        |path| Box::pin(project::instance_bootstrap(path)),
        f,
    )
    .await
}
#[cfg(test)]
#[path = "../../../libs/agent-gateway/src/instance_tests.rs"]
mod instance_tests;

#[cfg(test)]
fn instance_init() -> Box<dyn FnOnce() -> project::BoxFuture<()> + Send + 'static> {
    agent_gateway::instance::instance_init(|path| Box::pin(project::instance_bootstrap(path)))
}
