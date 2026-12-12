#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use shiju_client::{account, apps};
