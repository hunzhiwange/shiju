use crate::app::{Message, message::PreviewMessage};
use desktop_editor::components::preview_panel::tabs;

#[cfg(test)]
pub fn build_preview_tab_menu<'a>(i18n: desktop_i18n::I18n, path: &str) -> iced::Element<'a, Message> {
    tabs::build_preview_tab_menu(i18n, path, true, false).map(map_message)
}
pub(super) fn map_message(action: tabs::Message) -> Message {
    Message::Preview(Box::new(match action {
        tabs::Message::MoveTab { path, to } => PreviewMessage::MoveTab { path, to },
        tabs::Message::Close(path) => PreviewMessage::Close(path),
        tabs::Message::TabMenuCloseLeft(path) => PreviewMessage::TabMenuCloseLeft(path),
        tabs::Message::TabMenuCloseRight(path) => PreviewMessage::TabMenuCloseRight(path),
        tabs::Message::TabMenuCloseAll => PreviewMessage::TabMenuCloseAll,
        tabs::Message::FileAction { path, action } => {
            PreviewMessage::TabMenuFileAction { path, action }
        }
    }))
}
