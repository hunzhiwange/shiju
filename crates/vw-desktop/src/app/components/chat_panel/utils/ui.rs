pub use desktop_chat_view::utils::ui::{bold_font, capped_scroll_height, chat_context_target_key, copy_tooltip_content};
use crate::app::{Message, message::ChatMessage};
use crate::app::components::text_editor_context_menu::{NoteTarget, TextContextAction};
pub fn chat_context_menu<'a>(i18n: crate::app::i18n::I18n, is_open: bool) -> Option<iced::Element<'a, Message>> {
    desktop_chat_view::utils::ui::chat_context_menu(i18n, is_open).map(|menu| menu.map(|action| Message::Chat(Box::new(match action {
        TextContextAction::Copy => ChatMessage::CopyContextMenuText,
        TextContextAction::Append => ChatMessage::AppendContextMenuText,
        TextContextAction::AddNote(NoteTarget::Memo) => ChatMessage::AddContextMenuTextToMemos,
        TextContextAction::AddNote(NoteTarget::Sticky) => ChatMessage::AddContextMenuTextToStickies,
        TextContextAction::Baidu => ChatMessage::SearchContextMenuWithBaidu,
        TextContextAction::Google => ChatMessage::SearchContextMenuWithGoogle,
        TextContextAction::Bing => ChatMessage::SearchContextMenuWithBing,
    }))))
}
