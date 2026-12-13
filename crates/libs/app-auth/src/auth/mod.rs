#[cfg(not(target_arch = "wasm32"))]
pub mod codex_refresh;

#[cfg(all(test, unix, not(target_arch = "wasm32")))]
mod codex_refresh_tests;

#[cfg(not(target_arch = "wasm32"))]
pub mod copilot;

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) mod copilot_tests;

#[cfg(not(target_arch = "wasm32"))]
pub mod copilot_token;

#[cfg(all(test, unix, not(target_arch = "wasm32")))]
mod copilot_token_tests;

pub mod credential_file;

#[cfg(all(test, unix))]
mod credential_file_tests;

pub mod credential_lease;

#[cfg(all(test, unix))]
mod credential_lease_tests;

pub use app_auth_core::flow;

#[cfg(all(test, unix))]
mod flow_tests;

#[cfg(target_os = "macos")]
pub use app_auth_claude::claude_keychain;
#[cfg(target_os = "macos")]
pub(crate) use app_auth_claude::claude_login_files;
#[cfg(all(test, target_os = "macos"))]
mod claude_recover_tests;
#[cfg(target_os = "macos")]
pub mod claude_rotation;
#[cfg(all(test, target_os = "macos"))]
mod claude_rotation_tests;

#[cfg(not(target_arch = "wasm32"))]
pub mod xai_refresh;

#[cfg(all(test, unix, not(target_arch = "wasm32")))]
mod xai_refresh_tests;

#[cfg(not(target_arch = "wasm32"))]
pub mod kimi;

#[cfg(target_os = "macos")]
pub mod kimi_account;

#[cfg(all(test, target_os = "macos"))]
mod claude_snapshot_tests;

#[cfg(not(target_arch = "wasm32"))]
pub use app_auth_agy::agy_account;

#[cfg(target_os = "macos")]
pub use app_auth_agy::agy_refresh;

#[cfg(all(any(test, feature = "test-support"), not(target_arch = "wasm32")))]
pub mod test_support;
#[cfg(all(any(test, feature = "test-support"), target_os = "macos"))]
pub mod kimi_test_support;
