use super::{PreviewMessage, tab};
use crate::app::{App, Message, Screen};
use iced::Task;

pub(super) fn open(
    app: &mut App,
    key: String,
    path: String,
    title: String,
    content: String,
) -> Task<Message> {
    if app.navigation_tabs.screen != Screen::Project {
        app.navigation_tabs.switch_preview_project(None);
    }
    insert(app, key.clone(), path, title, content);
    tab::update(app, PreviewMessage::Open(key))
}

pub(crate) fn open_standalone(
    app: &mut App,
    key: String,
    path: String,
    title: String,
    content: String,
) -> Task<Message> {
    super::dismiss_preview_popup_menus(app);
    app.navigation_tabs.switch_preview_project(None);
    app.navigation_tabs.preview_tabs.retain(|tab| tab.path != key || tab.content == content);
    insert(app, key.clone(), path, title, content);
    tab::open_standalone(app, key, None, None, None)
}

fn insert(app: &mut App, key: String, path: String, title: String, content: String) {
    let theme = app.effective_editor_theme();
    desktop_editor::preview::snapshot::open(
        &mut app.navigation_tabs.preview_tabs,
        key,
        path,
        title,
        content,
        theme,
        app.preview_state.current_font_size,
        app.preview_state.current_line_height,
        app.general_settings.desktop_locale,
    );
}
