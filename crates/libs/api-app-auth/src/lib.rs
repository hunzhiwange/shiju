//! 应用认证契约。

pub mod agent_apps_auth;
pub use agent_apps_auth::*;

mod kimi_windows_login;
pub use kimi_windows_login::*;

#[cfg(test)]
mod agent_apps_auth_tests;
