//! Linux isolation for ACP stdio processes.

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
mod isolated_stdio;
#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub use isolated_stdio::{
    ISOLATED_UNIX_RELAY_MODEL_CONFIG, ISOLATED_UNIX_RELAY_SOCKET, ISOLATED_UNIX_RELAY_WORKSPACE,
    RESTRICTED_STDIO_CONFIG, RESTRICTED_STDIO_HOME, RESTRICTED_STDIO_LIBRARIES,
    RESTRICTED_STDIO_MCP_SOCKET, RESTRICTED_STDIO_MODEL_SOCKET, RESTRICTED_STDIO_PACKAGE,
    RESTRICTED_STDIO_SKILLS, RESTRICTED_STDIO_WORKSPACE, RestrictedStdioPaths,
    RestrictedWorkspaceWrite, isolated_stdio_command, isolated_unix_relay_command,
    isolated_unix_relay_with_model_config_command, isolated_vtcode_command,
    lock_restricted_stdio_exec, open_private_stdio_directory, restricted_stdio_command,
};
