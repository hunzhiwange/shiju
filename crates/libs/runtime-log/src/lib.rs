#![cfg(not(target_arch = "wasm32"))]

mod runtime_log;
pub use runtime_log::*;
