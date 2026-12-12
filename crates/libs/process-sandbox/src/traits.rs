use async_trait::async_trait;
use std::process::Command;

#[cfg(not(target_arch = "wasm32"))]
pub trait SandboxBounds: Send + Sync {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> SandboxBounds for T {}

#[cfg(target_arch = "wasm32")]
pub trait SandboxBounds {}
#[cfg(target_arch = "wasm32")]
impl<T> SandboxBounds for T {}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait Sandbox: SandboxBounds {
    fn wrap_command(&self, cmd: &mut Command) -> std::io::Result<()>;

    fn is_available(&self) -> bool;

    fn name(&self) -> &str;

    fn description(&self) -> &str;
}

#[derive(Debug, Clone, Default)]
pub struct NoopSandbox;

impl Sandbox for NoopSandbox {
    fn wrap_command(&self, _cmd: &mut Command) -> std::io::Result<()> {
        Ok(())
    }

    fn is_available(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "none"
    }

    fn description(&self) -> &str {
        "Linux kernel LSM sandboxing (not available on this platform)"
    }
}
#[cfg(test)]
#[path = "traits_tests.rs"]
mod traits_tests;
