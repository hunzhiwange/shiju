use crate::app::{App, Message, message};
use iced::Element;
#[cfg(test)] use iced::Point;
#[cfg(test)]
pub(super) fn tab_drag_start_message(path: &str) -> Message {
    Message::Project(Box::new(message::ProjectMessage::FileTreeDragStart(path.to_string(), None)))
}

#[cfg(test)]
pub(super) fn tab_drag_end_message() -> Message {
    Message::Project(Box::new(message::ProjectMessage::FileTreeDragEnd))
}

#[cfg(test)]
pub(super) fn tab_close_message(path: &str) -> Message {
    Message::Preview(Box::new(message::PreviewMessage::Close(path.to_string())))
}

#[cfg(test)]
pub(super) fn tab_select_message(path: &str) -> Message {
    Message::Preview(Box::new(message::PreviewMessage::Select(path.to_string())))
}

pub(super) fn open_file_message() -> Message {
    Message::Search(message::SearchMessage::OpenFiles(desktop_search::FileTarget::Preview))
}

#[cfg(test)]
pub(super) fn header_tab_item_count(app: &App) -> usize {
    app.navigation_tabs.preview_tabs.len() + 1
}

#[cfg(test)]
pub(super) fn tab_right_click_message(path: &str, pos: Point) -> Message {
    Message::Preview(Box::new(message::PreviewMessage::TabRightClicked(path.to_string(), pos.x, pos.y)))
}

#[cfg(test)]
pub fn build_header_tabs(app: &App) -> Element<'_, Message> {
    for_pane(app, &app.navigation_tabs.preview_tabs, app.navigation_tabs.active_preview_path.as_deref(),
        app.navigation_tabs.screen == crate::app::Screen::Project, true)
}

pub(super) fn for_pane<'a>(
    app: &'a App, tabs: &'a [crate::app::PreviewTab], path: Option<&'a str>, project: bool, focused: bool,
) -> Element<'a, Message> {
    let menu_path = app.navigation_tabs.preview_tab_menu_path.as_deref().filter(|_| focused);
    let has_file = menu_path.is_some_and(|path| {
        tabs.iter().any(|tab| tab.path == path && !tab.read_only)
    });
    desktop_editor::components::preview_panel::view::header_tabs::build_header_tabs(
        tabs.iter().map(|tab| (tab.path.as_str(), tab.title.as_str())),
        path,
        menu_path,
        app.navigation_tabs.preview_tab_menu_pos,
        has_file,
        project && app.navigation_tabs.project_path.is_some(),
        desktop_i18n::I18n::new(app.general_settings.desktop_locale),
    ).map(map_message)
}
fn map_message(action: desktop_editor::components::preview_panel::view::HeaderMessage) -> Message {
    use desktop_editor::components::preview_panel::view::HeaderMessage as Action;
    match action {
        Action::DragStart(path) => Message::Project(Box::new(message::ProjectMessage::FileTreeDragStart(path, None))),
        Action::DragEnd => Message::Project(Box::new(message::ProjectMessage::FileTreeDragEnd)),
        Action::OpenFile => open_file_message(),
        Action::Close(path) => Message::Preview(Box::new(message::PreviewMessage::Close(path))),
        Action::Select(path) => Message::Preview(Box::new(message::PreviewMessage::Select(path))),
        Action::RightClick(path, x, y) => Message::Preview(Box::new(message::PreviewMessage::TabRightClicked(path, x, y))),
        Action::MenuClose => Message::Preview(Box::new(message::PreviewMessage::TabMenuClose)),
        Action::TabMenu(action) => super::super::tabs::map_message(action),
    }
}
