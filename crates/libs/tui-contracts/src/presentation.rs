use crate::event::V3Attachment;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UserMessage {
    pub text: String,
    pub attachments: Vec<V3Attachment>,
}

impl UserMessage {
    pub fn new(text: impl Into<String>, attachments: Vec<V3Attachment>) -> Self {
        Self { text: text.into(), attachments }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MentionBinding {
    Agent { element_id: u64, key: String, label: String },
    File { element_id: u64, path: String },
}

impl MentionBinding {
    pub fn element_id(&self) -> u64 {
        match self {
            Self::Agent { element_id, .. } | Self::File { element_id, .. } => *element_id,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct V3ChatStatus {
    pub label: Option<String>,
    pub detail: Option<String>,
    pub is_task_running: bool,
}

impl V3ChatStatus {
    #[must_use]
    pub fn running(label: impl Into<String>, detail: Option<String>) -> Self {
        Self { label: Some(label.into()), detail, is_task_running: true }
    }

    #[must_use]
    pub fn idle() -> Self {
        Self::default()
    }

    pub fn is_running(&self) -> bool {
        self.is_task_running
    }
}
