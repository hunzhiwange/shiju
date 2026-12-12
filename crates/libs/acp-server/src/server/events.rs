use agent_client_protocol::{
    ContentBlock, ContentChunk, Error, Plan, PlanEntry, PlanEntryPriority, PlanEntryStatus,
    RequestPermissionRequest, RequestPermissionResponse, SessionNotification, SessionUpdate,
    TextContent, ToolCall, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields,
};
use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendToolStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendPlanStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendPlanEntry {
    pub content: String,
    pub status: BackendPlanStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendTermination {
    EndTurn,
    MaxTokens,
    MaxTurnRequests,
    Refusal,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BackendEvent {
    Text(String),
    ToolStart {
        call_id: String,
        title: String,
        raw_input: serde_json::Value,
    },
    ToolUpdate {
        call_id: String,
        status: BackendToolStatus,
        content: Option<String>,
        raw_output: Option<serde_json::Value>,
    },
    ToolComplete {
        call_id: String,
        status: BackendToolStatus,
        content: Option<String>,
        raw_output: Option<serde_json::Value>,
    },
    Plan(Vec<BackendPlanEntry>),
    Status(String),
    Terminal(BackendTermination),
    Error(String),
}

#[async_trait(?Send)]
pub trait SessionUpdateSink: 'static {
    async fn send(&self, notification: SessionNotification) -> agent_client_protocol::Result<()>;

    async fn write_text_file(
        &self,
        _request: agent_client_protocol::WriteTextFileRequest,
    ) -> agent_client_protocol::Result<agent_client_protocol::WriteTextFileResponse> {
        Err(Error::method_not_found())
    }

    async fn request_permission(
        &self,
        _request: RequestPermissionRequest,
    ) -> agent_client_protocol::Result<RequestPermissionResponse> {
        Ok(RequestPermissionResponse::new(
            agent_client_protocol::RequestPermissionOutcome::Cancelled,
        ))
    }
}

pub(crate) struct NoopUpdateSink;

#[async_trait(?Send)]
impl SessionUpdateSink for NoopUpdateSink {
    async fn send(&self, _notification: SessionNotification) -> agent_client_protocol::Result<()> {
        Ok(())
    }
}

fn tool_status(status: BackendToolStatus) -> ToolCallStatus {
    match status {
        BackendToolStatus::Pending => ToolCallStatus::Pending,
        BackendToolStatus::Running => ToolCallStatus::InProgress,
        BackendToolStatus::Completed => ToolCallStatus::Completed,
        BackendToolStatus::Failed | BackendToolStatus::Cancelled => ToolCallStatus::Failed,
    }
}

fn tool_content(content: Option<String>) -> Option<Vec<agent_client_protocol::ToolCallContent>> {
    content.map(|text| vec![text.into()])
}

fn tool_update(
    call_id: String,
    status: BackendToolStatus,
    content: Option<String>,
    raw_output: Option<serde_json::Value>,
) -> SessionUpdate {
    let mut fields = ToolCallUpdateFields::new().status(tool_status(status));
    if let Some(content) = tool_content(content) {
        fields = fields.content(content);
    }
    if let Some(raw_output) = raw_output {
        fields = fields.raw_output(raw_output);
    }
    SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(call_id, fields))
}

pub(crate) fn session_update(event: BackendEvent) -> Result<Option<SessionUpdate>, Error> {
    match event {
        BackendEvent::Text(text) => Ok(Some(SessionUpdate::AgentMessageChunk(ContentChunk::new(
            ContentBlock::Text(TextContent::new(text)),
        )))),
        BackendEvent::ToolStart { call_id, title, raw_input } => Ok(Some(SessionUpdate::ToolCall(
            ToolCall::new(call_id, title).status(ToolCallStatus::InProgress).raw_input(raw_input),
        ))),
        BackendEvent::ToolUpdate { call_id, status, content, raw_output }
        | BackendEvent::ToolComplete { call_id, status, content, raw_output } => {
            Ok(Some(tool_update(call_id, status, content, raw_output)))
        }
        BackendEvent::Plan(entries) => Ok(Some(SessionUpdate::Plan(Plan::new(
            entries
                .into_iter()
                .map(|entry| {
                    let status = match entry.status {
                        BackendPlanStatus::Pending => PlanEntryStatus::Pending,
                        BackendPlanStatus::InProgress => PlanEntryStatus::InProgress,
                        BackendPlanStatus::Completed => PlanEntryStatus::Completed,
                    };
                    PlanEntry::new(entry.content, PlanEntryPriority::Medium, status)
                })
                .collect(),
        )))),
        BackendEvent::Status(status) => Ok(Some(SessionUpdate::AgentThoughtChunk(
            ContentChunk::new(ContentBlock::Text(TextContent::new(status))),
        ))),
        BackendEvent::Terminal(_) => Ok(None),
        BackendEvent::Error(error) => {
            Err(Error::internal_error().data(serde_json::json!({ "reason": error })))
        }
    }
}
