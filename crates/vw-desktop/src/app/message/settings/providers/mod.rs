//! 处理模型提供商设置子模块的目录、认证和连接状态。

pub(crate) mod catalog_api;
pub(crate) mod discovery;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod managed_shiju;
pub(crate) mod metadata_fill;
mod models;
mod tasks;
mod updates;

use crate::app::{App, Message};
use iced::Task;

use super::messages::SettingsMessage;

pub use tasks::refresh_for_current_project;

pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    updates::update(app, message)
}

#[cfg(test)]
mod model_edits_api_tests;



#[cfg(test)]
mod discovery_tests;
