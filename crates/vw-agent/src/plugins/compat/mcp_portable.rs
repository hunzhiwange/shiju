#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use plugin_mcp::mcp_portable::{SCHEMA, env_names_match, parse_portable_mcp};
