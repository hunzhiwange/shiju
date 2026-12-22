use vw_gateway_client::GatewayChatUsage;

use crate::UiMessage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiRuntimeTerminalEvent {
    Done {
        finish_reason: Option<String>,
        usage: Option<GatewayChatUsage>,
        message_id: Option<String>,
        parent_message_id: Option<String>,
    },
    Cancelled {
        reason: Option<String>,
        usage: Option<GatewayChatUsage>,
        message_id: Option<String>,
        parent_message_id: Option<String>,
    },
    TimedOut {
        message: String,
        usage: Option<GatewayChatUsage>,
        message_id: Option<String>,
        parent_message_id: Option<String>,
    },
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiRuntimeEvent {
    PlanRunTaskStarted { task_id: String },
    Delta(String),
    ContextLoaded { paths: Vec<String> },
    Message(UiMessage),
    StepStart { step_index: u32, created_ms: u64, model: Option<String> },
    StepFinish {
        step_index: u32,
        finished_ms: u64,
        usage: GatewayChatUsage,
        finish_reason: Option<String>,
        model: Option<String>,
    },
    PostToolRound,
    NoOp,
    TurnPersisted {
        session_id: Option<String>,
        message_id: Option<String>,
        parent_message_id: Option<String>,
        cancelled: bool,
    },
    Terminal(UiRuntimeTerminalEvent),
    TaskStateChanged { session_id: Option<String> },
    SessionMetadataChanged { session_id: Option<String>, title: Option<String> },
    UsageUpdated { session_id: Option<String>, usage: GatewayChatUsage },
    Unknown { event_type: Option<String> },
}
