#[cfg(any(test, target_arch = "wasm32"))]
pub use plugin_hooks::hook_permission::*;
