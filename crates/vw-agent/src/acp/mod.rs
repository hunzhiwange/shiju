//! VibeWindow 原生运行时的 ACP Agent 后端适配。

mod backend;
mod mcp;
mod mount_store;
pub mod mounts;

pub use backend::VibeWindowBackend;

#[cfg(not(target_arch = "wasm32"))]
mod workflow_mcp_stdio;
#[cfg(not(target_arch = "wasm32"))]
pub use acp_client::WORKFLOW_MCP_STDIO_COMMAND;
#[cfg(not(target_arch = "wasm32"))]
pub use workflow_mcp_stdio::run_workflow_mcp_stdio;

#[cfg(test)]
#[path = "backend_tests.rs"]
mod backend_tests;

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod mcp_tests;

#[cfg(test)]
mod mounts_tests;

#[cfg(test)]
mod mount_update_tests;

#[cfg(test)]
mod mount_recovery_tests;

#[cfg(test)]
mod mount_acceptance_tests;

#[cfg(not(target_arch = "wasm32"))]
mod catalog_mounts;
#[cfg(not(target_arch = "wasm32"))]
pub use catalog_mounts::{CatalogMountSelection, CatalogMountSnapshot, read_catalog_mounts};
#[cfg(all(test, target_os = "macos"))]
mod catalog_mounts_tests;
