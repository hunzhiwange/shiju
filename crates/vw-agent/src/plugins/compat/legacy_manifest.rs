#[cfg(any(test, target_arch = "wasm32"))]
pub use agent_plugins::legacy_manifest::*;
