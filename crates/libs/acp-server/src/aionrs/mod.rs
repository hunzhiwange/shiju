//! Isolated JSON Stream adapter for aionrs revision 8e61a903.
mod backend;
mod failure;
#[cfg(unix)]
mod mcp;
mod process;
mod protocol;
pub use backend::AionrsBackend;
#[cfg(test)]
mod protocol_tests;

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod linux;

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod host_fs;
