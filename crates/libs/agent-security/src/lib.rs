//! 安全沙箱选择与策略控制，复用独立基础库的唯一类型所有者。

mod redact;
pub use redact::redact;
pub use pairing::PairingGuard;
pub use traits::{NoopSandbox, Sandbox};
pub use prompt_guard::{GuardAction, GuardResult, PromptGuard};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use process_sandbox::{docker, traits};
pub use content_guard::leak_detector;
pub use gateway_pairing::pairing;
pub use secret_store::secrets;
#[cfg(not(target_arch = "wasm32"))]
pub use secret_store::gateway_skey_store;

pub use secrets::SecretStore;

pub mod policy;
pub mod shell;
pub use policy::{AutonomyLevel, SecurityPolicy, ShellRedirectPolicy};

pub use content_guard::prompt_guard;

#[cfg(test)]
#[path = "prompt_guard_reexport_tests.rs"]
mod prompt_guard_reexport_tests;
