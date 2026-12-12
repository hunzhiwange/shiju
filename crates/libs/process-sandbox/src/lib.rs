//! 可插拔的进程沙箱接口与操作系统隔离后端。

pub mod traits;
#[cfg(windows)]
pub mod windows;
pub mod docker;
#[cfg(feature = "sandbox-bubblewrap")]
pub mod bubblewrap;
pub use traits::{NoopSandbox, Sandbox, SandboxBounds};

#[cfg(test)]
#[path = "tests/traits.rs"]
mod legacy_traits_tests;
