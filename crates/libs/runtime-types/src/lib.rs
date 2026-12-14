use std::any::Any;
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
pub trait RuntimeBounds: Send + Sync {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> RuntimeBounds for T {}

#[cfg(target_arch = "wasm32")]
pub trait RuntimeBounds {}
#[cfg(target_arch = "wasm32")]
impl<T> RuntimeBounds for T {}

pub trait RuntimeAdapter: RuntimeBounds {
    fn as_any(&self) -> &dyn Any;

    fn name(&self) -> &str;

    fn has_shell_access(&self) -> bool;

    fn has_filesystem_access(&self) -> bool;

    fn storage_path(&self) -> PathBuf;

    fn supports_long_running(&self) -> bool;

    fn memory_budget(&self) -> u64 {
        0
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build_shell_command(
        &self,
        command: &str,
        workspace_dir: &Path,
    ) -> anyhow::Result<tokio::process::Command>;
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
