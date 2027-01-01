mod content;
mod editor_popovers;
#[cfg(test)]
#[path = "editor_popovers_tests.rs"]
mod editor_popovers_tests;
mod header_tabs;
mod menus;
mod settings;

#[cfg(test)]
#[path = "content_tests.rs"]
mod content_tests;
#[cfg(test)]
#[path = "header_tabs_tests.rs"]
mod header_tabs_tests;
#[cfg(test)]
#[path = "menus_tests.rs"]
mod menus_tests;
#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;

use crate::app::{App, Message, Screen, message};
#[cfg(all(test, not(target_arch = "wasm32")))]
use crate::app::message::preview::tab as editor;
use iced::Element;

pub use menus::build_menu_ui;
pub use settings::build_settings_overlay;

#[derive(Clone, Copy)]
struct Pane<'a> {
    tabs: &'a [crate::app::PreviewTab],
    path: Option<&'a str>,
    resource: bool,
    standalone: bool,
    focused: bool,
}

impl<'a> Pane<'a> {
    fn standalone_tabs(app: &'a App) -> &'a [crate::app::PreviewTab] {
        let nav = &app.navigation_tabs;
        if nav.project_path.is_some() { &nav.standalone_preview_tabs } else { &nav.preview_tabs }
    }

    fn standalone(app: &'a App) -> Self {
        let tabs = Self::standalone_tabs(app);
        let focused = app.navigation_tabs.screen == Screen::Preview;
        let path = if focused {
            app.navigation_tabs.active_preview_path.as_deref()
        } else {
            app.main_tabs.editor_selection.as_deref()
                .filter(|path| tabs.iter().any(|tab| tab.path == *path))
                .or_else(|| app.navigation_tabs.standalone_preview_document().map(|tab| tab.path.as_str()))
        };
        Self { tabs, path, resource: false, standalone: true, focused }
    }

    fn project(app: &'a App) -> Self {
        Self {
            tabs: &app.navigation_tabs.preview_tabs,
            path: app.navigation_tabs.active_preview_path.as_deref(),
            resource: false, standalone: false,
            focused: app.navigation_tabs.screen == Screen::Project
                && crate::app::resource_tabs::active_promoted(app).is_none(),
        }
    }

    fn file(app: &'a App, path: &'a str, focused: bool) -> Self {
        Self {
            tabs: Self::standalone_tabs(app), path: Some(path),
            resource: true, standalone: false, focused,
        }
    }

    fn document(self) -> Option<&'a crate::app::PreviewTab> {
        let path = self.path?;
        self.tabs.iter().find(|tab| tab.path == path)
    }

    fn notice(self, app: &'a App, path: &str) -> Option<&'a desktop_i18n::format::Message> {
        if self.resource || self.standalone || app.navigation_tabs.project_path.is_none() {
            app.preview_state.standalone_preview_messages.get(path)
        } else {
            app.preview_state.preview_messages.get(path)
        }
    }
}

pub(crate) fn standalone_view(app: &App) -> Element<'_, Message> {
    render(app, Pane::standalone(app))
}

pub(crate) fn project_view(app: &App) -> Element<'_, Message> {
    render(app, Pane::project(app))
}

pub(crate) fn file_view<'a>(app: &'a App, path: &'a str, focused: bool) -> Element<'a, Message> {
    render(app, Pane::file(app, path, focused))
}

pub fn view(app: &App) -> Element<'_, Message> {
    if let Some(path) = crate::app::resource_tabs::active_file_path(app) {
        file_view(app, path, true)
    } else if app.navigation_tabs.screen == Screen::Preview {
        standalone_view(app)
    } else {
        project_view(app)
    }
}

fn render<'a>(app: &'a App, pane: Pane<'a>) -> Element<'a, Message> {
    use desktop_editor::components::preview_panel::view::layout::{self, ViewInput, ViewParts, ViewMessage};
    let active_path = pane.path;
    let resource_file = pane.resource;
    #[cfg(not(target_arch = "wasm32"))]
    let lsp_overlay_show = pane.focused && active_path.is_some()
        && app.preview_state.lsp_overlay_path.as_deref() == active_path
        && (app.preview_state.lsp_overlay.hover_visible || app.preview_state.lsp_overlay.completion_visible);
    #[cfg(not(target_arch = "wasm32"))]
    tracing::debug!(
        "[LSP OVERLAY] lsp_overlay_show={}, hover_visible={}, completion_visible={}, context_menu={}, nav_popup={}",
        lsp_overlay_show,
        app.preview_state.lsp_overlay.hover_visible,
        app.preview_state.lsp_overlay.completion_visible,
        app.preview_state.show_preview_context_menu,
        app.preview_state.preview_nav_popup.is_some()
    );

    let tab = pane.document();
    layout::view(ViewInput {
        active_path, project_path: app.navigation_tabs.project_path.as_deref().filter(|_| !pane.standalone),
        read_only_title: tab.filter(|tab| tab.read_only).map(|tab| tab.title.as_str()),
        show_header_background: pane.standalone,
        show_fullscreen_controls: false, fullscreen: app.git.git_diff_fullscreen,
        show_changes: !resource_file && !pane.standalone && app.file_manager.file_manager_show_changes,
        show_context_menu: pane.focused && app.preview_state.show_preview_context_menu,
        context_menu_pos: app.preview_state.preview_context_menu_pos, i18n: desktop_i18n::I18n::new(app.general_settings.desktop_locale),
    }, ViewParts {
        header_tabs: if resource_file { iced::widget::Space::new().into() } else { header_tabs::for_pane(app, pane.tabs, pane.path, !pane.standalone, pane.focused).map(ViewMessage::External) },
        tools: editor_popovers::tools(app, pane).map(ViewMessage::External),
        content: content::for_pane(app, pane).map(ViewMessage::External),
        menu_ui: if pane.focused { build_menu_ui(app).map(ViewMessage::External) } else { iced::widget::Space::new().into() },
        #[cfg(not(target_arch = "wasm32"))]
        lsp_badge: lsp_badge(app, tab).map(|badge| badge.map(ViewMessage::External)),
    }).map(|action| match action {
        ViewMessage::External(message) => message,
        ViewMessage::OpenPathInFinder(path) => Message::View(Box::new(message::ViewMessage::OpenPathInFinder(path))),
        ViewMessage::ToggleHalfFullscreen => Message::Git(Box::new(message::GitMessage::ToggleHalfFullscreen)),
        ViewMessage::ToggleFullscreen => Message::Git(Box::new(message::GitMessage::ToggleFullscreen)),
        ViewMessage::ContextMenuClose => Message::Preview(Box::new(message::PreviewMessage::ContextMenuClose)),
    })
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
fn active_preview_lsp_badge(app: &App) -> Option<Element<'_, Message>> {
    lsp_badge(app, editor::active_document(app))
}

#[cfg(not(target_arch = "wasm32"))]
fn lsp_badge<'a>(app: &'a App, tab: Option<&'a crate::app::PreviewTab>) -> Option<Element<'a, Message>> {
    let tab = tab?;
    let path = &tab.path;
    if tab.read_only {
        return None;
    }
    let language = crate::app::lsp::config::lsp_language_for_path(std::path::Path::new(path));
    let progress = tab.lsp_server_key.is_some_and(|key| app.preview_state.lsp_progress.get(key).is_some_and(|entries| !entries.is_empty()));
    Some(desktop_editor::components::preview_panel::view::layout::lsp_badge(
        tab.lsp_server_key, progress, language.is_some(), &app.effective_editor_theme(),
        desktop_i18n::I18n::new(app.general_settings.desktop_locale)))
}



#[cfg(test)]
#[path = "editor_search_tests.rs"]
mod editor_search_tests;

#[cfg(test)]
#[path = "editor_tools_acceptance_tests.rs"]
mod editor_tools_acceptance_tests;

fn map_editor_view_message(action: desktop_editor::components::preview_panel::view::Message) -> Message {
    use desktop_editor::components::preview_panel::view::Message as Action;
    use crate::app::message::editor::EditorMessage;
    let message = match action {
        Action::EditorEvent(event) => return Message::Preview(Box::new(message::PreviewMessage::EditorEvent(event))),
        Action::SetOption(option, enabled) => EditorMessage::SetOption(option, enabled),
        Action::SetIndentStyle(style) => EditorMessage::SetIndentStyle(style),
        Action::ToggleSettings => EditorMessage::ToggleSettings,
        Action::ClosePopover => EditorMessage::ClosePopover,
        Action::OpenSearch => EditorMessage::OpenSearch,
        Action::OpenReplace => EditorMessage::OpenReplace,
        Action::ToggleMarkdownPreview => {
            return Message::Preview(Box::new(message::PreviewMessage::ToggleMarkdownPreview));
        }
        Action::TogglePopover(kind) => EditorMessage::TogglePopover(kind),
        Action::OpenStandalone => return Message::Preview(Box::new(message::PreviewMessage::OpenStandalone)),
    };
    Message::Editor(Box::new(message))
}
