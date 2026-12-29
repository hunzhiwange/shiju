pub use vw_api_chat::CollaborationDelta;
pub use vw_api_chat::chat::{GatewayChatStreamEvent, GatewayChatStreamRequest, INHERIT_MCP_TOOLS};

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct GatewayChatUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_tokens: i64,
    #[serde(default)]
    pub reasoning_tokens: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GatewayChatStepStartEvent {
    pub step_index: u32,
    pub created_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GatewayChatStepFinishEvent {
    pub step_index: u32,
    pub finished_ms: u64,
    #[serde(default)]
    pub usage: GatewayChatUsage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GatewayChatPostToolRoundEvent {
    pub step_index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayChatToolEventKind {
    Start,
    Update,
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayChatToolStatus {
    Running,
    Waiting,
    Completed,
    Failed,
    Denied,
    Cancelled,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayChatToolEvent {
    pub step_index: u32,
    pub call_id: String,
    pub name: String,
    pub kind: GatewayChatToolEventKind,
    pub status: GatewayChatToolStatus,
    pub occurred_ms: u64,
    pub payload: serde_json::Value,
}

impl GatewayChatToolEvent {
    pub fn legacy_delta(&self) -> String {
        format!("tool {}\n{}\n", self.name, self.payload)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GatewayModelRecoveryPhase {
    Waiting,
    Recovered,
    Stopped,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GatewayModelRecoveryEvent {
    pub session_id: String,
    pub attempt: u64,
    /// Zero denotes network reconnection outside the service retry budget.
    pub max_attempts: u64,
    pub wait_ms: u64,
    pub phase: GatewayModelRecoveryPhase,
    pub reason: String,
    pub next_action: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayTypedChatStreamEvent {
    Started {
        session_id: Option<String>,
        message_id: Option<String>,
    },
    ModelRecovery(GatewayModelRecoveryEvent),
    Delta(String),
    ContextLoaded {
        paths: Vec<String>,
    },
    StepStart(GatewayChatStepStartEvent),
    StepFinish(GatewayChatStepFinishEvent),
    PostToolRound(GatewayChatPostToolRoundEvent),
    ToolCalls,
    TodoContinuation,
    Compaction {
        phase: Option<String>,
    },
    Knowledge,
    TodoUpdated {
        session_id: Option<String>,
    },
    QuestionRaised {
        session_id: Option<String>,
    },
    QuestionResolved {
        session_id: Option<String>,
    },
    UsageUpdated {
        session_id: Option<String>,
        usage: GatewayChatUsage,
    },
    TitleUpdated {
        session_id: Option<String>,
        title: String,
    },
    SessionUpdated {
        session_id: Option<String>,
        title: Option<String>,
    },
    SessionChangeUpdated {
        session_id: Option<String>,
    },
    TurnPersisted {
        session_id: Option<String>,
        message_id: Option<String>,
        parent_message_id: Option<String>,
        cancelled: bool,
    },
    Done {
        finish_reason: Option<String>,
        usage: Option<GatewayChatUsage>,
        message_id: Option<String>,
        parent_message_id: Option<String>,
    },
    Error(String),
    Unknown {
        event_type: Option<String>,
    },
}

#[deprecated(note = "use GatewayChatStreamEvent")]
pub type ChatStreamEvent = GatewayChatStreamEvent;
#[deprecated(note = "use GatewayChatStreamRequest")]
pub type ChatStreamRequest = GatewayChatStreamRequest;

#[allow(dead_code)]
pub const STREAM_CONNECT_TIMEOUT_SECS: u64 = 30;
#[allow(dead_code)]
pub const STREAM_REQUEST_TIMEOUT_SECS: u64 = 60 * 60 * 3;
pub const STREAM_REQUEST_ID_HEADER: &str = "x-vw-stream-request-id";
pub const LAST_EVENT_ID_HEADER: &str = "last-event-id";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayStreamResume {
    pub request_id: String,
    pub last_event_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GatewayStreamEvent<T> {
    pub id: u64,
    pub event: T,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GatewayJsonSseEvent {
    pub id: Option<u64>,
    pub event: Option<String>,
    pub data: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayStreamAttemptResult {
    Terminated,
    CallerStopped,
    Incomplete,
}
