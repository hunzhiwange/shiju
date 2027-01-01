pub use desktop_web_runtime::webview_runtime::*;

use std::cell::RefCell;

use crate::app::{App, Message};
use crate::app::message::view::panel::work_browser;
use iced::{Task, window};

pub(crate) mod download_tab;
pub(crate) use download_tab::open as open_downloads;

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
        || crate::app::views::apps::bookmark_modal_open(app)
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
        || app.workspace_state.session_menu_id.is_some()
        || app.navigation_sidebar.custom_section_modal.is_some()
        || app.navigation_sidebar.snooze_modal.is_some()
        || app.navigation_sidebar.create_project_modal.is_some()
        || app.navigation_sidebar.custom_section_menu.is_some()
        || app.session_state.session_rename_id.is_some()
        || app.main_tabs.rename.is_some()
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

#[derive(Debug, Default)]
pub(crate) struct WindowWebviewOwnership {
    attached_window: Option<window::Id>,
}

impl WindowWebviewOwnership {
    pub(crate) fn attach(&mut self, window_id: window::Id) {
        self.attached_window = Some(window_id);
    }

    pub(crate) fn is_attached_to(&self, window_id: window::Id) -> bool {
        self.attached_window == Some(window_id)
    }

    pub(crate) fn detach_window(&mut self, window_id: window::Id) -> bool {
        if self.attached_window == Some(window_id) {
            self.attached_window = None;
            true
        } else {
            false
        }
    }

    pub(crate) fn owner(&self) -> Option<window::Id> {
        self.attached_window
    }
}

thread_local! {
    static WEBVIEW_OWNERSHIP: RefCell<WindowWebviewOwnership> =
        RefCell::new(WindowWebviewOwnership::default());
}

pub(crate) fn active_main_window_id(app: &App) -> Option<window::Id> {
    app.main_windows.active_id().or(app.main_window_id)
}

pub(crate) fn webview_owner() -> Option<window::Id> {
    WEBVIEW_OWNERSHIP.with(|ownership| ownership.borrow().owner())
}

pub(crate) fn is_webview_attached_to(window_id: window::Id) -> bool {
    WEBVIEW_OWNERSHIP.with(|ownership| ownership.borrow().is_attached_to(window_id))
}

pub(crate) fn attach_webview_owner(window_id: window::Id) {
    WEBVIEW_OWNERSHIP.with(|ownership| ownership.borrow_mut().attach(window_id));
}

pub(crate) fn detach_webview_owner(window_id: window::Id) -> bool {
    WEBVIEW_OWNERSHIP.with(|ownership| ownership.borrow_mut().detach_window(window_id))
}

pub(crate) fn clear_webview_owner() {
    WEBVIEW_OWNERSHIP.with(|ownership| {
        let owner = ownership.borrow().owner();
        if let Some(window_id) = owner {
            ownership.borrow_mut().detach_window(window_id);
        }
    });
}

pub(crate) fn check_main_window(app: &App) -> Task<Message> {
    let Some(id) = webview_owner().or_else(|| active_main_window_id(app)) else {
        return Task::none();
    };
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
    clear_webview_owner();
    let preview = crate::app::shiju_apps::preview::hide(app);
    Task::batch([preview, work_browser::hide_all(app)])
}

pub(crate) fn hide_embedded_webviews_for_window(
    app: &mut App,
    window_id: window::Id,
) -> Task<Message> {
    if detach_webview_owner(window_id) {
        let preview = crate::app::shiju_apps::preview::hide(app);
        Task::batch([preview, work_browser::hide_all(app)])
    } else {
        Task::none()
    }
}
