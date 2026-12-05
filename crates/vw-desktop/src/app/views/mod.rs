//! 桌面视图入口。

pub mod apps;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod expert_hub;

pub mod home;

pub mod knowledge;

pub mod project;

pub mod task_board;

pub mod workflow_manager;

pub mod usage;

pub mod mobile;
