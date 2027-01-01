pub use desktop_ui_controls::text_editor_context_menu::*;

pub(crate) fn text_context_message(
    effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect,
) -> crate::app::Message {
    use crate::app::{Message, message::{ChatMessage, ViewMessage}};
    use desktop_ui_controls::text_editor_context_menu::TextContextEffect;
    match effect {
        TextContextEffect::Copy(text) => Message::CopyCode(text),
        TextContextEffect::Append(text) => Message::Chat(Box::new(ChatMessage::AppendText(text))),
        TextContextEffect::OpenUrl(url) => Message::View(Box::new(ViewMessage::OpenUrlExternal(url))),
    }
}
