#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub use plugin_mcp::mcp_resources::call;
#[cfg(any(test, target_arch = "wasm32"))]
pub use plugin_mcp::mcp_resources::{
    RawResponse, call, list_entries, meta, request, string, uri, validate_contents,
};
