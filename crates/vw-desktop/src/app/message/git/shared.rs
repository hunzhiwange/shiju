//! 提供 Git 消息处理之间共享的状态更新和任务构造辅助逻辑。

use crate::app::message::project::ProjectMessage;
use crate::app::{App, Message};
use iced::Task;
use std::time::Duration;

pub(super) fn schedule_commit_button_animation_tick() -> iced::Task<Message> {
    crate::app::message::after(
        Duration::from_millis(90),
        Message::Project(ProjectMessage::FileManagerRefreshAnimationTick),
    )
}

pub(super) fn dismiss_preview_transient_ui(app: &mut App) {
    crate::app::message::preview::dismiss_preview_popup_menus(app);

    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::app::message::preview::lsp::clear_lsp_hover(app);
        crate::app::message::preview::lsp::clear_lsp_completion(app, false);
    }
}

pub(crate) fn git_context_path_for_app(app: &App) -> Option<String> {
    let active_directory = app.session_state.active_session_id
        .as_ref()
        .and_then(|id| app.session_state.sessions.iter().find(|session| &session.id == id))
        .map(|session| session.directory.as_str());
    desktop_git_ui::message_git::shared::git_context_path(
        app.git.selected_git_worktree_directory.as_deref(),
        active_directory,
        app.navigation_tabs.project_path.as_deref(),
    )
}

pub(super) fn persist_file_tree_expanded(app: &mut App) -> Task<Message> {
    app.save_desktop_preference("file_tree_expanded", serde_json::json!(app.workspace_state.file_tree_expanded))
}
