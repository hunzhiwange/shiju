use super::event::V3Attachment;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct V3SelectionItem {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub search_value: Option<String>,
    pub disabled: bool,
    pub disabled_reason: Option<String>,
    pub is_current: bool,
    pub is_default: bool,
}

impl V3SelectionItem {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id: id.into(), label: label.into(), ..Self::default() }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct V3FileSearchMatch {
    pub id: String,
    pub path: String,
    pub match_indices: Vec<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V3ApprovalKind {
    Command,
    FileChange,
    Network,
    Permissions,
    Elicitation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum V3ApprovalDecision {
    Allow,
    AllowForSession,
    Deny,
    Cancel,
    Custom(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3ApprovalRequest {
    pub id: String,
    pub kind: V3ApprovalKind,
    pub title: String,
    pub detail: String,
    pub choices: Vec<V3ApprovalChoice>,
}

impl V3ApprovalRequest {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        kind: V3ApprovalKind,
        title: impl Into<String>,
        detail: impl Into<String>,
        choices: Vec<V3ApprovalChoice>,
    ) -> Self {
        Self { id: id.into(), kind, title: title.into(), detail: detail.into(), choices }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3ApprovalChoice {
    pub id: String,
    pub label: String,
    pub decision: V3ApprovalDecision,
}

impl V3ApprovalChoice {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        decision: V3ApprovalDecision,
    ) -> Self {
        Self { id: id.into(), label: label.into(), decision }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3UserInputQuestion {
    pub id: String,
    pub header: String,
    pub question: String,
    pub options: Vec<V3UserInputOption>,
    pub allow_other: bool,
    pub secret: bool,
}

impl V3UserInputQuestion {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        header: impl Into<String>,
        question: impl Into<String>,
        options: Vec<V3UserInputOption>,
    ) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            question: question.into(),
            options,
            allow_other: false,
            secret: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3UserInputOption {
    pub label: String,
    pub description: String,
}

impl V3UserInputOption {
    #[must_use]
    pub fn new(label: impl Into<String>, description: impl Into<String>) -> Self {
        Self { label: label.into(), description: description.into() }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3UserInputRequest {
    pub id: String,
    pub questions: Vec<V3UserInputQuestion>,
}

impl V3UserInputRequest {
    #[must_use]
    pub fn new(id: impl Into<String>, questions: Vec<V3UserInputQuestion>) -> Self {
        Self { id: id.into(), questions }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3UserInputAnswer {
    pub question_id: String,
    pub values: Vec<String>,
}

pub const V3_NON_SECURITY_SELECTION_SURFACES: &[&str] = &[
    "search",
    "todo",
    "task",
    "command_palette",
    "report",
    "mcp",
    "memory",
    "settings",
    "permissions",
    "integration",
    "background_tasks",
    "agents",
    "workflows",
    "schedules",
];

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct V3FooterData {
    pub model: Option<String>,
    pub permission: Option<String>,
    pub directory: Option<String>,
    pub context_window_percent: Option<u8>,
    pub context_window_used_tokens: Option<u64>,
    pub is_task_running: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum V3Action {
    BoundPrompt { message: Box<crate::presentation::UserMessage>, queue: bool },
    None,
    FileSearchQueryChanged {
        query: Option<String>,
    },
    Select {
        surface: String,
        item_id: String,
    },
    Submit {
        text: String,
        attachments: Vec<V3Attachment>,
    },
    Queue {
        text: String,
        attachments: Vec<V3Attachment>,
    },
    Interrupt,
    Cancel,
    HistoryPrevious,
    HistoryNext,
    Attach(V3Attachment),
    RemoveAttachment {
        index: usize,
    },
    ToggleShortcuts,
    OpenExternalEditor,
    ShowTranscript,
    InsertNewline,
    ResolveApproval {
        request_id: String,
        decision: V3ApprovalDecision,
    },
    AnswerUserInput {
        request_id: String,
        answers: Vec<V3UserInputAnswer>,
    },
}
