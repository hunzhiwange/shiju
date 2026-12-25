use crate::app::{App, Message};
use iced::Task;

mod basic;
pub(crate) mod file_tree;
mod find;
pub(crate) mod helpers;
mod session;

#[cfg(target_arch = "wasm32")]
pub(crate) use helpers::refresh_file_index;
pub(crate) use helpers::{
    prepare_session_ui_chunks_task, prepare_session_ui_task, prepare_stream_message_ui_task,
};
pub(crate) use session::{
    apply_new_session_placement, archive_sessions_batch, cache_external_session,
    open_existing_checkout, open_project_session, open_session_draft,
};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use session::open_employee_session_draft;

pub use desktop_workspace::project_message::message::{
    FileTreeAction, LoadedProjectInfo, PreparedSessionOpenSource,
};

pub type ProjectMessage = desktop_workspace::project_message::message::ProjectMessage<
    crate::app::session::PreparedSessionOpen,
    crate::app::session::chat_timeline::TimelinePage,
    crate::app::session::PreparedChatUiPhase,
>;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
mod tests;

pub fn update(app: &mut App, message: ProjectMessage) -> Task<Message> {
    // Hand the full tree to its owner without cloning every directory and file path.
    if matches!(&message, ProjectMessage::FileTreeSnapshotReady { .. }) {
        return basic::handle(app, message).unwrap_or_else(Task::none);
    }
    if let Some(task) = basic::handle(app, message.clone()) {
        return task;
    }
    if let Some(task) = find::handle(app, message.clone()) {
        return task;
    }
    if let Some(task) = file_tree::handle(app, message.clone()) {
        return task;
    }
    if let Some(task) = session::handle(app, message) {
        return task;
    }
    Task::none()
}
