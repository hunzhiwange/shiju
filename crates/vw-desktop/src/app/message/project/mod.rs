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
    open_existing_checkout, open_project_session, open_session_draft, reset_draft_view,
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
    // Move large payloads straight to their owner. Trying each handler by
    // cloning a history page copies all message text and prepared UI data.
    match &message {
        ProjectMessage::FileTreeSnapshotReady { .. }
        | ProjectMessage::FileIndexReady(_)
        | ProjectMessage::FileIndexLoaded { .. }
        | ProjectMessage::RecentProjectsLoaded(_) => {
            return basic::handle(app, message).unwrap_or_else(Task::none);
        }
        ProjectMessage::SessionsLoaded(_)
        | ProjectMessage::SessionBootstrapLoaded { .. }
        | ProjectMessage::ProjectSessionsLoaded(..)
        | ProjectMessage::ProjectBranchesLoaded { .. } => {
            return session::open::handle(app, message).unwrap_or_else(Task::none);
        }
        ProjectMessage::SessionOpenPrepared { .. }
        | ProjectMessage::SessionHistoryPageLoaded { .. }
        | ProjectMessage::SessionMessagesLoaded(_)
        | ProjectMessage::SessionMessagesRefreshed { .. }
        | ProjectMessage::SessionUiPrepared { .. } => {
            return session::lifecycle::handle(app, message).unwrap_or_else(Task::none);
        }
        _ => {}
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
