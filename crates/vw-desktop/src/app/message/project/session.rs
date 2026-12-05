//! 汇总项目会话消息处理子模块，并提供会话消息分发入口。

use crate::app::message::project::ProjectMessage;
use crate::app::{App, Message};

mod common;
mod edit;
mod lifecycle;
mod open;
mod worktree;

pub(crate) use lifecycle::cache_external_session;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use open::open_employee_session_draft;
pub(crate) use open::{open_existing_checkout, open_project_session, open_session_draft};

#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;

pub(crate) fn handle(app: &mut App, message: ProjectMessage) -> Option<iced::Task<Message>> {
    if let Some(task) = open::handle(app, message.clone()) {
        return Some(task);
    }
    if let Some(task) = edit::handle(app, message.clone()) {
        return Some(task);
    }
    if let Some(task) = worktree::handle(app, message.clone()) {
        return Some(task);
    }
    lifecycle::handle(app, message)
}
