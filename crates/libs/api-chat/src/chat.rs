use vw_api_transport::common::{JsonMap, TimestampMs};
use vw_api_transport::id::{MessageId, ProjectId, RequestId, SessionId, WorktreeId};
use vw_api_session::session::{SessionDto, SessionUsageDto};
use vw_api_todo::todo::TodoDto;
use serde::{Deserialize, Serialize};
use vw_api_question::QuestionDto;

pub const SCHEDULER_EXECUTION_SESSION_PREFIX: &str = "agent-scheduler-";

pub const SCHEDULER_HANDOFF_OPTION: &str = "_vw_scheduler_handoff";

pub const TASK_REPLY_SESSION_PREFIX: &str = "task-reply-";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Streaming,
    Completed,
    Error,
}

pub use vw_api_chat_identity::{ReasoningEffortDto, SessionAgentIdentity};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessagePartDto {
    Text { text: String },
    Image { url: String },
    ToolCall { tool_call_id: String, tool_name: String, arguments_json: String },
    ToolResult { tool_call_id: String, content: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageDto {
    pub id: MessageId,
    pub session_id: SessionId,
    pub role: ChatRole,
    pub created_at_ms: TimestampMs,
    pub parts: Vec<MessagePartDto>,
    pub status: MessageStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<SessionUsageDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputMessageDto {
    pub parts: Vec<MessagePartDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChatOptionsDto {
    #[serde(default)]
    pub acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_id: Option<WorktreeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffortDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChatContextDto {
    #[serde(default)]
    pub selected_file_paths: Vec<String>,
    #[serde(flatten)]
    pub extra: JsonMap,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatStreamRequest {
    pub session_id: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    pub input: InputMessageDto,
    #[serde(default)]
    pub options: ChatOptionsDto,
    #[serde(default)]
    pub context: ChatContextDto,
}

pub const INHERIT_MCP_TOOLS: &str = "mcp__*";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct GatewayChatStreamRequest {
    #[serde(default)]
    pub acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionId>,
    pub messages: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_allowed_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GatewayChatStreamEvent {
    Delta(String),
    Done {
        finish_reason: Option<String>,
        usage: Option<serde_json::Value>,
        message_id: Option<String>,
        parent_message_id: Option<String>,
    },
    Error(String),
    Other(serde_json::Value),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionStartedEvent {
    pub session_id: SessionId,
    pub request_id: RequestId,
    pub started_at_ms: TimestampMs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssistantDeltaEvent {
    pub session_id: SessionId,
    pub message_id: MessageId,
    pub delta: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssistantMessageCompletedEvent {
    pub session_id: SessionId,
    pub message: MessageDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolStartedEvent {
    pub session_id: SessionId,
    pub message_id: MessageId,
    pub tool_call_id: String,
    pub tool_name: String,
    pub display_title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolUpdatedEvent {
    pub session_id: SessionId,
    pub message_id: MessageId,
    pub tool_call_id: String,
    pub delta: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCompletedEvent {
    pub session_id: SessionId,
    pub message_id: MessageId,
    pub tool_call_id: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TodoUpdatedEvent {
    pub session_id: SessionId,
    pub todo: TodoDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionRaisedEvent {
    pub session_id: SessionId,
    pub question: QuestionDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionResolvedEvent {
    pub session_id: SessionId,
    pub question: QuestionDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageUpdatedEvent {
    pub session_id: SessionId,
    pub usage: SessionUsageDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleUpdatedEvent {
    pub session_id: SessionId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionUpdatedEvent {
    pub session_id: SessionId,
    pub session: SessionDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatErrorEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<SessionId>,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DoneEvent {
    pub session_id: SessionId,
    pub message_id: MessageId,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum ChatEvent {
    SessionStarted(SessionStartedEvent),
    AssistantDelta(AssistantDeltaEvent),
    AssistantMessageCompleted(AssistantMessageCompletedEvent),
    ToolStarted(ToolStartedEvent),
    ToolUpdated(ToolUpdatedEvent),
    ToolCompleted(ToolCompletedEvent),
    TodoUpdated(TodoUpdatedEvent),
    QuestionRaised(QuestionRaisedEvent),
    QuestionResolved(QuestionResolvedEvent),
    UsageUpdated(UsageUpdatedEvent),
    TitleUpdated(TitleUpdatedEvent),
    SessionUpdated(SessionUpdatedEvent),
    Error(ChatErrorEvent),
    Done(DoneEvent),
}
