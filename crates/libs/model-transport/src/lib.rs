//! Authorized model HTTP transport and account-scoped wire policies.
mod auggie_subscription;
pub mod binding;
pub mod upstream;
pub mod quota_gate;
mod codex_oauth_transport;
pub mod xai_oauth_transport;
pub mod copilot_transport;
pub use binding::{RelayBinding, RelayIdentity};
pub use model_relay_state::ConnectionRelayIdentity;
pub use upstream::upstream_http_client;
#[cfg(test)]
mod binding_tests;
#[cfg(all(test, feature = "test-support"))]
mod claude_chatgpt_relay_tests;
#[cfg(all(test, target_os = "macos"))]
mod copilot_transport_tests;

pub mod stream_observer;

pub mod gemini_oauth_transport;

pub mod credential;

pub mod routing_selection;
pub mod relay_diagnostics;

pub mod execution;
pub mod tencent_coding;
pub mod provider_transport;
pub mod xiaomi_token;
pub mod vertex;
