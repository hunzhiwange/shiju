#![allow(
	// 测试目录沿用 `tests/tests.rs` 结构，暂不将 module_inception 作为阻塞项
	clippy::module_inception
)]

//! 共享职责库的历史公开路径兼容门面。
//!
//! 所有类型与实现均由职责库重导出；仓库内部消费者直接依赖对应职责库。

pub mod auth;
pub use build_identity;
pub use ordered_id as id;
pub mod json;
pub use local_app_auth as local_apps;
pub mod message;
pub use pasted_text_cache as pasted_text;
pub mod patch;
pub mod permission;
pub mod project;
pub mod provider;
pub mod question;
#[cfg(not(target_arch = "wasm32"))]
pub use runtime_log;
pub mod session;
pub mod shell;
pub mod snapshot;
pub mod task;
pub use runtime_time as time;
pub mod todo;
pub mod update;
pub mod util;
