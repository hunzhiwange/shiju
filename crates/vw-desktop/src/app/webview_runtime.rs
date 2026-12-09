//! Desktop compatibility entry point for the web runtime domain.
pub use desktop_web_runtime::webview_runtime::*;

use crate::app::{App, Message};
use crate::app::message::view::panel::work_browser;
use iced::{Task, window};

pub(crate) fn open_downloads(app: &mut App) -> Task<Message> {
    let Some(child) = spawn_downloads_window(app.general_settings.desktop_locale) else {
        return app.show_localized_toast(crate::app::state::ToastKind::Error, "无法打开下载记录", vec![]);
    };
    let children = &mut app.web_navigation.independent_webview_children;
    children.retain_mut(|child| !matches!(child.try_wait(), Ok(Some(_))));
    children.push(child);
    Task::none()
}

// Iced overlays must explicitly hide the separately positioned native WebView.
pub(crate) fn overlay_obscures_webview(app: &App, sidebar_visible: bool) -> bool {
    let install_confirmation = app.update_panel.app_installer_confirmation_request
        == Some(app.desktop_update.request)
        && !app.desktop_update.busy
        && app.desktop_update.ready.is_some();
    let sidebar_popover = sidebar_visible
        && (app.navigation_sidebar.work_sidebar_more_open
            || app.navigation_sidebar.work_sidebar_filter_open
            || app.workspace_state.project_tools_menu_path.is_some()
            || app.workspace_state.session_menu_id.is_some());
    crate::app::digital_employees::is_fullscreen(app)
        || crate::app::resource_tabs::menu_open(app)
        || app.chat_image_preview.is_open()
        || app.navigation_panels.show_system_settings
        || app.navigation_panels.show_about_modal
        || (crate::app::cli_workbench::terminal_panel_visible(app) && app.terminal_ssh.has_dialog())
        || (app.navigation_tabs.screen == crate::app::Screen::Project
            && app.preview_state.show_preview_settings)
        || app.account.details_open
        || app.notification_state.notifications_expanded
        || sidebar_popover
        || app.update_panel.show_cli_install_modal
        || install_confirmation
        || app.web_install.visible
        || app.input_feedback.error_message.is_some()
        || app.search.show_search_overlay
        || app.voice.insertion.onboarding
        || (app.voice.local_conversation.is_none() && app.voice.conversation.is_some())
        || app.pet_state.task_pet_size_draft.is_some()
        || app.skills_settings.plugin_install.is_some()
        || app.file_tree_interaction.file_tree_pending_delete.is_some()
        || app.project_editor.project_edit_path.is_some()
        || app.git.file_to_discard.is_some()
        || app.git.git_diff_comment_draft.is_some()
        || app.workspace_state.recent_project_remove_confirm_path.is_some()
        || app.session_state.session_rename_id.is_some()
        || app
            .session_state
            .chat_reset_menu_idx
            .is_some_and(|index| index < app.chat_view.chat.len())
        || app.session_state.chat_fork_dialog.as_ref().is_some_and(|dialog| {
            crate::app::message::chat::fork_session_anchor_is_current(&dialog.anchor, app)
        })
        || app.session_state.question_modal_request.is_some()
        || app.session_state.permission_modal_request.is_some()
}

pub(crate) fn check_main_window(app: &App) -> Task<Message> {
    let Some(id) = app.main_window_id else { return Task::none() };
    if app.work_browser.window_focused
        || !(work_browser::any_visible(app)
            || crate::app::shiju_apps::preview::is_visible(app))
    {
        return Task::none();
    }

    let hide_if = move |unavailable| {
        if unavailable {
            Task::done(Message::EmbeddedWebviewMainWindowUnavailable(id))
        } else {
            Task::none()
        }
    };
    Task::batch([
        window::is_minimized(id).then(move |minimized| hide_if(minimized == Some(true))),
        window::mode(id).then(move |mode| hide_if(mode == window::Mode::Hidden)),
    ])
}

pub(crate) fn hide_embedded_webviews(app: &mut App) -> Task<Message> {
    let preview = crate::app::shiju_apps::preview::hide(app);
    Task::batch([preview, work_browser::hide_all(app)])
}
