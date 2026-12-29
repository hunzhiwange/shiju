use vw_api_acp_model::native_options::{ACP_NATIVE_SELECTION, AcpNativeSelection};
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

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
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

impl<'de> Deserialize<'de> for GatewayChatStreamRequest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Validate the intent against the message after both fields are available,
        // independent of their order in the incoming JSON.
        #[derive(Deserialize)]
        #[serde(remote = "GatewayChatStreamRequest", deny_unknown_fields)]
        struct Wire {
            #[serde(default)]
            acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource,
            session_id: Option<SessionId>,
            messages: Vec<serde_json::Value>,
            system: Option<Vec<String>>,
            model: Option<String>,
            reasoning_effort: Option<ReasoningEffortDto>,
            agent: Option<String>,
            allowed_tools: Option<Vec<String>>,
            acp_allowed_tools: Option<Vec<String>>,
            #[serde(default, deserialize_with = "deserialize_chat_options")]
            options: Option<serde_json::Value>,
        }
        let request = Wire::deserialize(deserializer)?;
        request.collaboration().map_err(serde::de::Error::custom)?;
        Ok(request)
    }
}

const DATASET_IDS: &str = "knowledge_dataset_ids";

fn normalize_dataset_ids(mut ids: Vec<String>) -> Result<Vec<String>, &'static str> {
    if ids.iter().any(|id| id.trim().is_empty()) {
        return Err("blank knowledge dataset id");
    }
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    Ok(ids)
}

pub fn read_knowledge_dataset_ids(options: &serde_json::Value) -> Result<Vec<String>, &'static str> {
    let map = options.as_object().ok_or("expected chat options object")?;
    if map.contains_key("knowledge_sources") {
        return Err("knowledge sources are server-only");
    }
    let Some(value) = map.get(DATASET_IDS) else {
        return Ok(Vec::new());
    };
    let ids =
        Vec::<String>::deserialize(value).map_err(|_| "expected knowledge dataset id array")?;
    normalize_dataset_ids(ids)
}

fn deserialize_chat_options<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    let mut options = Option::<serde_json::Value>::deserialize(deserializer)?;
    if let Some(value) = &mut options {
        let ids = read_knowledge_dataset_ids(value).map_err(serde::de::Error::custom)?;
        if let Some(field) = value.get_mut(DATASET_IDS) {
            *field = ids.into();
        }
    }
    Ok(options)
}

/// Missing inherits the session, null clears it, and a value replaces the selection.
pub fn read_acp_native_selection(
    options: &serde_json::Value,
) -> Result<Option<Option<AcpNativeSelection>>, &'static str> {
    options.get(ACP_NATIVE_SELECTION)
        .map(|value| serde_json::from_value(value.clone()).map_err(|_| "invalid acp_native_selection"))
        .transpose()
}

impl GatewayChatStreamRequest {
    pub fn acp_native_selection(&self) -> Result<Option<Option<AcpNativeSelection>>, &'static str> {
        read_acp_native_selection(self.options.as_ref().unwrap_or(&serde_json::Value::Null))
    }

    /// Pass None to explicitly restore the native default.
    pub fn set_acp_native_selection(
        &mut self,
        selection: Option<&AcpNativeSelection>,
    ) -> Result<(), &'static str> {
        if let Some(selection) = selection {
            selection.validate().map_err(|_| "invalid acp_native_selection")?;
        }
        let value = serde_json::to_value(selection).map_err(|_| "invalid acp_native_selection")?;
        self.options.get_or_insert_with(|| serde_json::json!({}))
            .as_object_mut().ok_or("expected chat options object")?
            .insert(ACP_NATIVE_SELECTION.into(), value);
        Ok(())
    }

    pub fn knowledge_dataset_ids(&self) -> Result<Vec<String>, &'static str> {
        self.options
            .as_ref()
            .map_or_else(|| Ok(Vec::new()), read_knowledge_dataset_ids)
    }

    pub fn set_knowledge_dataset_ids(&mut self, ids: Vec<String>) -> Result<(), &'static str> {
        let ids = normalize_dataset_ids(ids)?;
        let options = self.options.get_or_insert_with(|| serde_json::json!({}));
        let map = options
            .as_object_mut()
            .ok_or("expected chat options object")?;
        if map.contains_key("knowledge_sources") {
            return Err("knowledge sources are server-only");
        }
        map.insert(DATASET_IDS.into(), ids.into());
        Ok(())
    }
}

fn knowledge_id<'de, D: serde::Deserializer<'de>, T: From<String>>(
    deserializer: D,
) -> Result<T, D::Error> {
    let id = String::deserialize(deserializer)?;
    if id.trim().is_empty() {
        return Err(serde::de::Error::custom("blank knowledge event id"));
    }
    Ok(id.into())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeSourceDto {
    pub number: std::num::NonZeroU32,
    #[serde(deserialize_with = "knowledge_id")]
    pub dataset_id: String,
    #[serde(deserialize_with = "knowledge_id")]
    pub document_id: String,
    #[serde(deserialize_with = "knowledge_id")]
    pub chunk_id: String,
    pub title: String,
    pub location: String,
}

fn unique_sources<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<KnowledgeSourceDto>, D::Error> {
    let sources = Vec::<KnowledgeSourceDto>::deserialize(deserializer)?;
    let mut numbers = std::collections::HashSet::new();
    let mut chunks = std::collections::HashSet::new();
    for source in &sources {
        if !numbers.insert(source.number)
            || !chunks.insert((&source.dataset_id, &source.document_id, &source.chunk_id))
        {
            return Err(serde::de::Error::custom("duplicate knowledge source"));
        }
    }
    Ok(sources)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeSourcesEvent {
    #[serde(deserialize_with = "knowledge_id")]
    pub message_id: MessageId,
    #[serde(deserialize_with = "unique_sources")]
    pub sources: Vec<KnowledgeSourceDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeRetrievalStatus {
    NoMatch,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeRetrievalEvent {
    #[serde(deserialize_with = "knowledge_id")]
    pub message_id: MessageId,
    pub status: KnowledgeRetrievalStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeIndexStatus {
    Queued,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgeIndexEvent {
    #[serde(deserialize_with = "knowledge_id")]
    pub job_id: String,
    pub status: KnowledgeIndexStatus,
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
    KnowledgeSources(KnowledgeSourcesEvent),
    KnowledgeRetrieval(KnowledgeRetrievalEvent),
    KnowledgeIndex(KnowledgeIndexEvent),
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
