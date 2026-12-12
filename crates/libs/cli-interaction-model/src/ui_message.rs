use session_ui_types as session_ui;

use super::attachment::UiAttachment;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UiMessageId(String);

impl UiMessageId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn local(seed: impl Into<String>) -> Self {
        Self(format!("local:{}", seed.into()))
    }

    pub fn gateway(seed: impl Into<String>) -> Self {
        Self(format!("gateway:{}", seed.into()))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiMessageBase {
    pub id: UiMessageId,
    pub parent_id: Option<UiMessageId>,
    pub session_id: Option<String>,
    pub created_ms: Option<u64>,
    pub origin: Option<UiMessageOrigin>,
}

impl UiMessageBase {
    pub fn new(id: UiMessageId) -> Self {
        Self { id, parent_id: None, session_id: None, created_ms: None, origin: None }
    }

    pub fn with_parent_id(mut self, parent_id: UiMessageId) -> Self {
        self.parent_id = Some(parent_id);
        self
    }

    pub fn with_session_id(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }

    pub fn with_created_ms(mut self, created_ms: u64) -> Self {
        self.created_ms = Some(created_ms);
        self
    }

    pub fn with_origin(mut self, origin: UiMessageOrigin) -> Self {
        self.origin = Some(origin);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiMessageOrigin {
    Gateway { event_type: String },
    Command { name: String },
    Local,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiTokenUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_tokens: i64,
    pub reasoning_tokens: i64,
}

impl From<session_ui::TokenUsage> for UiTokenUsage {
    fn from(value: session_ui::TokenUsage) -> Self {
        Self {
            input_tokens: value.input_tokens,
            output_tokens: value.output_tokens,
            cached_tokens: value.cached_tokens,
            reasoning_tokens: value.reasoning_tokens,
        }
    }
}

impl From<&session_ui::TokenUsage> for UiTokenUsage {
    fn from(value: &session_ui::TokenUsage) -> Self {
        Self {
            input_tokens: value.input_tokens,
            output_tokens: value.output_tokens,
            cached_tokens: value.cached_tokens,
            reasoning_tokens: value.reasoning_tokens,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiThinkingTiming {
    pub start_ms: u64,
    pub end_ms: Option<u64>,
    pub last_update_ms: u64,
}

impl From<session_ui::ThinkTiming> for UiThinkingTiming {
    fn from(value: session_ui::ThinkTiming) -> Self {
        Self {
            start_ms: value.start_ms,
            end_ms: value.end_ms,
            last_update_ms: value.last_update_ms,
        }
    }
}

impl From<&session_ui::ThinkTiming> for UiThinkingTiming {
    fn from(value: &session_ui::ThinkTiming) -> Self {
        Self {
            start_ms: value.start_ms,
            end_ms: value.end_ms,
            last_update_ms: value.last_update_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UiTurnTerminal {
    #[default]
    Pending,
    Streaming,
    Done {
        finish_reason: Option<String>,
    },
    Cancelled {
        reason: Option<String>,
    },
    TimedOut {
        message: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UiToolCallState {
    #[default]
    Queued,
    Running,
    Complete,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UiStepState {
    #[default]
    Pending,
    Running,
    Complete,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiSystemMessageLevel {
    #[default]
    Info,
    Warning,
    Success,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiUserMessage {
    pub base: UiMessageBase,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiAssistantMessage {
    pub base: UiMessageBase,
    pub text: String,
    pub usage: UiTokenUsage,
    pub step_count: usize,
    pub terminal: UiTurnTerminal,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiToolCall {
    pub base: UiMessageBase,
    pub call_id: Option<String>,
    pub tool_name: String,
    pub summary: Option<String>,
    pub arguments: Option<String>,
    pub state: UiToolCallState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiToolResult {
    pub base: UiMessageBase,
    pub call_id: Option<String>,
    pub tool_name: String,
    pub command: Option<String>,
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiThinkingPhase {
    #[default]
    Streaming,
    Closed,
    Redacted,
    HiddenHistory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiThinkingBlock {
    pub base: UiMessageBase,
    pub summary: Option<String>,
    pub content: String,
    pub timing: Vec<UiThinkingTiming>,
    pub collapsed: bool,
    pub phase: UiThinkingPhase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiStep {
    pub base: UiMessageBase,
    pub step_index: u32,
    pub started_ms: u64,
    pub finished_ms: Option<u64>,
    pub usage: UiTokenUsage,
    pub finish_reason: Option<String>,
    pub model: Option<String>,
    pub state: UiStepState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiSystemMessage {
    pub base: UiMessageBase,
    pub text: String,
    pub level: UiSystemMessageLevel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiErrorMessage {
    pub base: UiMessageBase,
    pub message: String,
    pub recoverable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiProgressMessage {
    pub base: UiMessageBase,
    pub label: String,
    pub current: Option<u64>,
    pub total: Option<u64>,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiCompactBoundary {
    pub base: UiMessageBase,
    pub summary: String,
    pub compacted_messages: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiUnknownMessage {
    pub base: UiMessageBase,
    pub external_kind: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiMessage {
    User(UiUserMessage),
    Assistant(UiAssistantMessage),
    ToolCall(UiToolCall),
    ToolResult(UiToolResult),
    Thinking(UiThinkingBlock),
    Step(UiStep),
    System(UiSystemMessage),
    Error(UiErrorMessage),
    Attachment(UiAttachment),
    Progress(UiProgressMessage),
    CompactBoundary(UiCompactBoundary),
    Unknown(UiUnknownMessage),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMessageKind {
    User,
    Assistant,
    ToolCall,
    ToolResult,
    Thinking,
    Step,
    System,
    Error,
    Attachment,
    Progress,
    CompactBoundary,
    Unknown,
}

impl UiMessage {
    pub fn base(&self) -> &UiMessageBase {
        match self {
            Self::User(message) => &message.base,
            Self::Assistant(message) => &message.base,
            Self::ToolCall(message) => &message.base,
            Self::ToolResult(message) => &message.base,
            Self::Thinking(message) => &message.base,
            Self::Step(message) => &message.base,
            Self::System(message) => &message.base,
            Self::Error(message) => &message.base,
            Self::Attachment(message) => &message.base,
            Self::Progress(message) => &message.base,
            Self::CompactBoundary(message) => &message.base,
            Self::Unknown(message) => &message.base,
        }
    }

    pub fn kind(&self) -> UiMessageKind {
        match self {
            Self::User(_) => UiMessageKind::User,
            Self::Assistant(_) => UiMessageKind::Assistant,
            Self::ToolCall(_) => UiMessageKind::ToolCall,
            Self::ToolResult(_) => UiMessageKind::ToolResult,
            Self::Thinking(_) => UiMessageKind::Thinking,
            Self::Step(_) => UiMessageKind::Step,
            Self::System(_) => UiMessageKind::System,
            Self::Error(_) => UiMessageKind::Error,
            Self::Attachment(_) => UiMessageKind::Attachment,
            Self::Progress(_) => UiMessageKind::Progress,
            Self::CompactBoundary(_) => UiMessageKind::CompactBoundary,
            Self::Unknown(_) => UiMessageKind::Unknown,
        }
    }

    pub fn id(&self) -> &UiMessageId {
        &self.base().id
    }
}
