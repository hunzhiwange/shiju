use crate::app::Message;
use desktop_chat_view::message_view::markdown_selection as selection;
impl selection::SelectionMessage for Message {
    fn none() -> Self {
        Self::None
    }
    fn copy(text: String) -> Self {
        Self::CopyCode(text)
    }
    fn context(effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
        crate::app::components::text_editor_context_menu::text_context_message(effect)
    }
    fn file_menu(path: String, point: iced::Point) -> Option<Self> {
        Some(Self::Chat(Box::new(crate::app::message::ChatMessage::OpenFileMenu(
            desktop_chat_tools::card_input::FileMenuRequest { path, point },
        ))))
    }
    fn selection(
        session_id: String,
        message_idx: usize,
        text_idx: usize,
        text: Option<String>,
    ) -> Self {
        Self::ChatMarkdownSelectionChanged {
            session_id: Box::new(session_id),
            message_idx,
            text_idx,
            text: text.map(Box::new),
        }
    }
}
pub(in crate::app::components) use self::selection::selectable_titled_text;
