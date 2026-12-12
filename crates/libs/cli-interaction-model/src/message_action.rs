use super::UiMessageId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageActionKind {
    Browse,
    Rewind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageActionIntent {
    Copy { message_id: UiMessageId, text: String },
    Edit { message_id: UiMessageId, text: String, cancel_active_turn: bool },
    Fork { message_id: UiMessageId },
    Restore { message_id: UiMessageId },
    Summarize { message_id: UiMessageId },
    Rewind { message_id: UiMessageId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageActionState {
    pub active: bool,
    pub selected_id: Option<UiMessageId>,
    pub expanded: bool,
    pub kind: MessageActionKind,
    pub preserved_prompt_draft: String,
}

impl Default for MessageActionState {
    fn default() -> Self {
        Self {
            active: false,
            selected_id: None,
            expanded: false,
            kind: MessageActionKind::Browse,
            preserved_prompt_draft: String::new(),
        }
    }
}
