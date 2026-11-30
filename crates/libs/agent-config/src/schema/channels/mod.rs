//! 通道配置类型、凭据处理与运行期隔离。

pub mod chat;
pub mod email;
pub mod helpers;
pub mod lark;
pub mod other;
pub mod secrets;
mod secrets_isolation;
pub mod types;

#[cfg(test)]
#[path = "chat_tests.rs"]
mod chat_tests;
#[cfg(test)]
#[path = "email_tests.rs"]
mod email_tests;
#[cfg(test)]
#[path = "helpers_tests.rs"]
mod helpers_tests;
#[cfg(test)]
#[path = "lark_tests.rs"]
mod lark_tests;
#[cfg(test)]
#[path = "secrets_tests.rs"]
mod secrets_tests;

pub use chat::*;
pub use email::*;
pub use helpers::*;
pub use lark::*;
pub use other::*;
pub use secrets::*;
pub use secrets_isolation::decrypt_channel_secrets_isolated;
pub use types::*;
