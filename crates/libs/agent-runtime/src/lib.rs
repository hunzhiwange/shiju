//! Shell 运行时适配器。
pub mod docker;
pub mod native;
pub mod traits {
    pub use runtime_types::{RuntimeAdapter, RuntimeBounds};
}

pub use docker::DockerRuntime;
pub use native::NativeRuntime;
pub use runtime_types::RuntimeAdapter;

pub fn create_runtime(sandbox: &config_security::SandboxConfig) -> std::sync::Arc<dyn RuntimeAdapter> {
    if sandbox.enabled {
        std::sync::Arc::new(DockerRuntime::new(sandbox.docker.clone()))
    } else {
        std::sync::Arc::new(NativeRuntime::new())
    }
}

#[cfg(test)]
mod tests;
