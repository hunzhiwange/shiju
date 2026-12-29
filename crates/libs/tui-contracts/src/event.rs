#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V3AttachmentKind {
    File,
    Image,
    PastedText,
    Resource,
}

#[derive(Clone, Eq, PartialEq)]
pub struct V3Attachment {
    pub kind: V3AttachmentKind,
    pub label: String,
    pub path: Option<String>,
    pub media_type: Option<String>,
    pub text: Option<String>,
    pub bytes: Option<Vec<u8>>,
}

impl std::fmt::Debug for V3Attachment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("V3Attachment")
            .field("kind", &self.kind)
            .field("label", &self.label)
            .field("path", &self.path)
            .field("media_type", &self.media_type)
            .field("text", &self.text)
            .field("bytes_len", &self.bytes.as_ref().map(Vec::len))
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum V3FileChange {
    Add { content: String },
    Delete { content: String },
    Update { unified_diff: String },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3FileDiffEntry {
    pub path: String,
    pub change: V3FileChange,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3FileDiff {
    pub files: Vec<V3FileDiffEntry>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum V3DisplayEvent {
    /// Public display text only. Session IDs and controls stay in the host.
    Collaboration {
        rows: Vec<String>,
    },
    User {
        text: String,
        attachments: Vec<V3Attachment>,
    },
    Assistant {
        markdown: String,
    },
    ToolCall {
        call_id: String,
        tool: String,
        command: String,
    },
    ToolResult {
        call_id: String,
        tool: String,
        command: String,
        output: String,
        exit_code: i32,
        duration_ms: u64,
    },
    FileDiff {
        diff: V3FileDiff,
    },
    Thinking {
        text: String,
    },
    Step {
        title: String,
        status: V3StepStatus,
    },
    System {
        text: String,
    },
    Error {
        message: String,
    },
    Attachment {
        attachment: V3Attachment,
    },
    Progress {
        label: String,
        detail: Option<String>,
    },
    CompactBoundary {
        summary: String,
    },
    Unknown {
        type_name: String,
        detail: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum V3Event {
    TurnStarted {
        turn_id: String,
    },
    ThinkingDelta {
        turn_id: String,
        delta: String,
    },
    TextDelta {
        turn_id: String,
        delta: String,
    },
    ToolStarted {
        turn_id: String,
        call_id: String,
        tool: String,
        command: String,
    },
    ToolOutputDelta {
        turn_id: String,
        call_id: String,
        delta: String,
    },
    ToolCompleted {
        turn_id: String,
        call_id: String,
        output: String,
        exit_code: i32,
        duration_ms: u64,
    },
    FileDiff {
        turn_id: String,
        diff: V3FileDiff,
    },
    ToolFailed {
        turn_id: String,
        call_id: String,
        message: String,
        duration_ms: u64,
    },
    ToolCancelled {
        turn_id: String,
        call_id: String,
        reason: String,
        duration_ms: u64,
    },
    TurnCompleted {
        turn_id: String,
    },
    TurnFailed {
        turn_id: String,
        message: String,
    },
    TurnCancelled {
        turn_id: String,
        reason: String,
    },
    Unknown {
        type_name: String,
        detail: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V3StepStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

pub use vw_api_session::{CollaborationAgent, CollaborationMention, CollaborationModelSource};
