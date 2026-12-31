use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::extract::Query;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use serde_json::{Map, Value};
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_acp_model::native_options::ACP_NATIVE_SELECTION;
use vw_api_chat::chat::SCHEDULER_HANDOFF_OPTION;
use vw_api_chat::chat::{
    GatewayChatStreamRequest, INHERIT_MCP_TOOLS, SCHEDULER_EXECUTION_SESSION_PREFIX,
    TASK_REPLY_SESSION_PREFIX,
};
use vw_api_chat_identity::ReasoningEffortDto;
use vw_api_transport::id::TenantScope;

use crate::raw_commit;
use crate::stream_host::{EmployeeAuthorization, PromptInput, StreamHost};
use agent_project::instance;
use agent_provider::provider;
use agent_snapshot as snapshot;
use gateway_instance::host::InstanceQuery;
use gateway_resumable_stream::{
    STREAM_REQUEST_ID_HEADER, StreamKind, StreamOpenError, global_stream_store, last_event_id,
    sse_response, sse_response_until, stream_request_id,
};
use gateway_types::ApiError;
use ordered_id as id;
use session_engine::{admission::EmployeeAdmission, agent_binding::EmployeeTarget, message};
use session_port::PromptEvent;
use session_port::child_agent::ChildAgentTerminalState;
use session_ui_types as ui_models;

#[path = "acp_history.rs"]
pub(crate) mod acp_history;
#[path = "stream_transcript.rs"]
mod stream_transcript;

use stream_transcript::StreamTranscript;

pub(crate) const COLLECTED_CHILD_SUCCEEDED: &str = "child_agent_succeeded";

tokio::task_local! {
    static SUBAGENT_CHAT_TURN: u64;
}

pub async fn start_subagent_chat_stream<H: StreamHost>(
    tenant: TenantScope,
    dir: String,
    body: GatewayChatStreamRequest,
    cancellation: tokio_util::sync::CancellationToken,
) -> Result<UnboundedReceiver<Value>, ApiError> {
    let turn = body.session_id.as_ref().and_then(|child| {
        session_engine::child_agent::coordinator::global_child_agent_coordinator().running_child_turn(&child.0)
    });
    let stream = start_gateway_chat_stream::<H>(tenant, dir, body, None, Some(cancellation));
    match turn {
        Some(turn) => SUBAGENT_CHAT_TURN.scope(turn, stream).await,
        None => stream.await,
    }
}

#[derive(Debug, Clone)]
pub struct StreamTurnMessageIds {
    pub assistant_id: String,
    pub user_id: String,
    pub(crate) append_user: bool,
    knowledge: stream_transcript::KnowledgeHistory,
}

impl StreamTurnMessageIds {
    pub fn new(assistant_id: impl Into<String>, user_id: impl Into<String>) -> Self {
        Self {
            assistant_id: assistant_id.into(),
            user_id: user_id.into(),
            append_user: true,
            knowledge: Default::default(),
        }
    }
}

#[derive(Debug)]
pub struct StreamStepSnapshot {
    pub step_index: u32,
    pub snapshot: Option<String>,
}

#[derive(Debug)]
pub struct StreamTrajectoryRecorder {
    pub turn_id: String,
    pub steps: Vec<ui_models::ChatSessionStep>,
    pub tool_results: Vec<session_port::ToolEvent>,
    pub response_text: String,
    pub final_step_has_text: bool,
    collected_terminal: bool,
    transcript: StreamTranscript,
    processing_timing: Option<ui_models::ProcessingTiming>,
}

impl StreamTrajectoryRecorder {
    pub fn new(turn_id: String) -> Self {
        Self {
            turn_id,
            steps: Vec::new(),
            tool_results: Vec::new(),
            response_text: String::new(),
            final_step_has_text: false,
            collected_terminal: false,
            transcript: StreamTranscript::default(),
            processing_timing: None,
        }
    }

    fn record_processing_time(&mut self, time: message::AssistantTime) -> message::AssistantTime {
        self.processing_timing = Some(ui_models::ProcessingTiming {
            started_ms: time.created,
            completed_ms: time.completed,
            processing_elapsed_ms: time.processing_elapsed_ms,
            llm_elapsed_ms: time.llm_elapsed_ms,
        });
        time
    }

    fn step_mut(&mut self, step_index: u32, occurred_ms: u64) -> &mut ui_models::ChatSessionStep {
        if let Some(position) = self.steps.iter().position(|step| step.index == step_index) {
            return &mut self.steps[position];
        }
        self.steps.push(ui_models::ChatSessionStep {
            index: step_index,
            turn_id: Some(self.turn_id.clone()),
            started_ms: occurred_ms,
            finished_ms: None,
            start_snapshot_path: None,
            finish_snapshot_path: None,
            usage: ui_models::TokenUsage::default(),
            cost_usd: None,
            finish_reason: None,
            model: None,
            tool_timings: Vec::new(),
        });
        self.steps.last_mut().expect("stream trajectory step was just inserted")
    }

    fn record_collected_terminal(&mut self, state: ChildAgentTerminalState, observed_ms: u64) {
        self.collected_terminal = true;
        self.step_mut(0, observed_ms).finish_reason = Some(
            match state {
                ChildAgentTerminalState::Succeeded => COLLECTED_CHILD_SUCCEEDED,
                ChildAgentTerminalState::Failed => "error",
                ChildAgentTerminalState::Cancelled => "cancelled",
            }
            .to_owned(),
        );
    }

    pub fn record(&mut self, event: &session_engine::processor_events::StreamEvent) {
        match event {
            session_engine::processor_events::StreamEvent::StepStart {
                step_index,
                created_ms,
                model,
            } => {
                self.final_step_has_text = false;
                let step = self.step_mut(*step_index, *created_ms);
                step.started_ms = *created_ms;
                if model.is_some() {
                    step.model.clone_from(model);
                }
            }
            session_engine::processor_events::StreamEvent::Delta(text) => {
                self.response_text.push_str(text);
                self.final_step_has_text |= !text.trim().is_empty();
            }
            session_engine::processor_events::StreamEvent::Tool(event) => {
                let step_index = event_step_index(self.steps.as_slice());
                let step = self.step_mut(step_index, event.occurred_ms);
                let timing = if let Some(position) =
                    step.tool_timings.iter().position(|timing| timing.call_id == event.call_id)
                {
                    &mut step.tool_timings[position]
                } else {
                    step.tool_timings.push(ui_models::ToolTiming {
                        call_id: event.call_id.clone(),
                        name: event.name.clone(),
                        started_ms: None,
                        finished_ms: None,
                    });
                    step.tool_timings.last_mut().expect("stream tool timing was just inserted")
                };
                match event.kind {
                    session_port::ToolEventKind::Start => {
                        timing.started_ms.get_or_insert(event.occurred_ms);
                    }
                    session_port::ToolEventKind::Update => {}
                    session_port::ToolEventKind::Complete => {
                        timing.started_ms.get_or_insert(event.occurred_ms);
                        if timing.finished_ms.replace(event.occurred_ms).is_none() {
                            self.tool_results.push(event.clone());
                        }
                    }
                }
            }
            session_engine::processor_events::StreamEvent::StepFinish {
                step_index,
                finished_ms,
                usage,
                finish_reason,
                model,
            } => {
                let step = self.step_mut(*step_index, *finished_ms);
                step.finished_ms = Some(*finished_ms);
                step.usage = usage.clone();
                step.finish_reason.clone_from(finish_reason);
                if model.is_some() {
                    step.model.clone_from(model);
                }
            }
            _ => {}
        }
    }

    pub fn append_tool_parts(
        &self,
        session_id: &str,
        parts: &mut Vec<message::Part>,
    ) -> anyhow::Result<()> {
        use message::{
            Part, PartTime, ToolPart, ToolState, ToolStateCompleted, ToolStateCompletedTime,
            ToolStateError,
        };
        use session_port::ToolCallStatus;

        for event in &self.tool_results {
            let payload = &event.payload;
            let title = payload["title"].as_str().filter(|title| !title.trim().is_empty());
            let input = payload["input"]
                .as_object()
                .cloned()
                .or_else(|| {
                    payload["input"].as_str().and_then(|input| serde_json::from_str(input).ok())
                })
                .unwrap_or_default();
            let output = payload["output"]
                .as_str()
                .or_else(|| payload["error"].as_str())
                .unwrap_or_default()
                .to_owned();
            let state = if event.status == ToolCallStatus::Completed {
                ToolState::Completed(ToolStateCompleted {
                    input,
                    output,
                    title: title.unwrap_or(&event.name).to_owned(),
                    metadata: Map::new(),
                    time: ToolStateCompletedTime {
                        start: event.occurred_ms,
                        end: event.occurred_ms,
                        compacted: None,
                    },
                    attachments: None,
                })
            } else {
                ToolState::Error(ToolStateError {
                    input,
                    error: output,
                    metadata: None,
                    time: PartTime { start: event.occurred_ms, end: Some(event.occurred_ms) },
                })
            };
            let part_id = id::ascending(id::Prefix::Part, None)?;
            parts.push(Part::Tool(ToolPart {
                base: stream_part_base(session_id, &self.turn_id, part_id),
                call_id: event.call_id.clone(),
                tool: event.name.clone(),
                state,
                metadata: None,
            }));
        }
        Ok(())
    }
}

pub(crate) fn event_step_index(steps: &[ui_models::ChatSessionStep]) -> u32 {
    steps.last().map(|step| step.index).unwrap_or_default()
}

#[derive(serde::Serialize)]
struct ChatDeltaEvent<'a> {
    r#type: &'static str,
    delta: &'a str,
}

pub(crate) fn serialize_chat_delta_json(delta: &str) -> Arc<str> {
    let json = serde_json::to_string(&ChatDeltaEvent { r#type: "chat.delta", delta })
        .expect("ChatDeltaEvent serialization is infallible");
    Arc::from(json)
}

enum StreamOutbound {
    Delta { delta: String, json: Arc<str> },
    Value(Value),
}

impl StreamOutbound {
    fn into_value(self) -> Value {
        match self {
            Self::Delta { delta, .. } => serde_json::json!({ "type": "chat.delta", "delta": delta }),
            Self::Value(value) => value,
        }
    }

    fn to_shared_json(&self) -> Arc<str> {
        match self {
            Self::Delta { json, .. } => Arc::clone(json),
            Self::Value(value) => Arc::from(value.to_string()),
        }
    }
}

struct Sha256Writer {
    hasher: sha2::Sha256,
}

impl Sha256Writer {
    fn new() -> Self {
        Self { hasher: <sha2::Sha256 as sha2::Digest>::new() }
    }

    fn update(&mut self, bytes: &[u8]) {
        sha2::Digest::update(&mut self.hasher, bytes);
    }

    fn finalize_hex(self) -> String {
        hex::encode(sha2::Digest::finalize(self.hasher))
    }
}

impl std::io::Write for Sha256Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(crate) fn streaming_request_signature<T: serde::Serialize>(
    value: &T,
    extra: Option<&[u8]>,
) -> Result<String, serde_json::Error> {
    let mut writer = Sha256Writer::new();
    serde_json::to_writer(&mut writer, value)?;
    if let Some(extra) = extra {
        writer.update(extra);
    }
    Ok(writer.finalize_hex())
}

pub fn is_read_only_snapshot_tool(tool_name: &str) -> bool {
    matches!(
        tool_name.trim().to_ascii_lowercase().as_str(),
        "read"
            | "file_read"
            | "read_file"
            | "grep"
            | "glob"
            | "list"
            | "ls"
            | "list_files"
            | "code_search"
            | "search"
            | "web_fetch"
            | "webfetch"
            | "web_search"
            | "websearch"
            | "todo_read"
            | "todoread"
            | "load_skill"
            | "load_skill_resource"
            | "rustcodegraph_query"
            | "rustcodegraph_callers"
            | "rustcodegraph_node"
            | "knowledge_search"
            | "knowledge_read"
    )
}

#[derive(Debug, Default)]
pub(crate) struct LazyStreamPatchRecorder {
    pub(crate) inner: StreamPatchRecorder,
    pending_step_index: Option<u32>,
}

impl LazyStreamPatchRecorder {
    pub(crate) fn begin_step_eager(
        &mut self,
        session_id: &str,
        assistant_id: &str,
        root: &str,
        step_index: u32,
    ) {
        self.pending_step_index = None;
        self.inner.begin_step(session_id, assistant_id, root, step_index);
    }

    pub(crate) fn begin_step_deferred(&mut self, step_index: u32) {
        self.pending_step_index = Some(step_index);
        self.inner.active_step = None;
    }

    pub(crate) fn note_tool_start(
        &mut self,
        session_id: &str,
        assistant_id: &str,
        root: &str,
        tool_name: &str,
    ) {
        if is_read_only_snapshot_tool(tool_name) {
            return;
        }
        if self.inner.active_step.is_none()
            && let Some(step_index) = self.pending_step_index.take()
        {
            self.inner.begin_step(session_id, assistant_id, root, step_index);
        }
    }

    pub(crate) fn finish_tool_round(
        &mut self,
        session_id: &str,
        assistant_id: &str,
        root: &str,
        step_index: u32,
    ) {
        if self.pending_step_index == Some(step_index) {
            self.pending_step_index = None;
        }
        self.inner.finish_tool_round(session_id, assistant_id, root, step_index);
    }

    pub(crate) fn finish_active_step(&mut self, session_id: &str, assistant_id: &str, root: &str) {
        self.pending_step_index = None;
        self.inner.finish_active_step(session_id, assistant_id, root);
    }

    pub(crate) fn take_parts(&mut self) -> Vec<message::Part> {
        self.pending_step_index = None;
        self.inner.take_parts()
    }
}

#[derive(Debug, Default)]
pub struct StreamPatchRecorder {
    pub active_step: Option<StreamStepSnapshot>,
    pub parts: Vec<message::Part>,
}

impl StreamPatchRecorder {
    pub fn begin_step(
        &mut self,
        session_id: &str,
        assistant_id: &str,
        root: &str,
        step_index: u32,
    ) {
        let snapshot = snapshot::track(root).ok().flatten();
        self.active_step = Some(StreamStepSnapshot { step_index, snapshot: snapshot.clone() });

        let Some(part) = new_stream_step_start_part(session_id, assistant_id, snapshot) else {
            return;
        };
        self.parts.push(part);
    }

    pub fn finish_tool_round(
        &mut self,
        session_id: &str,
        assistant_id: &str,
        root: &str,
        step_index: u32,
    ) {
        let Some(active_step) = self.active_step.take() else {
            return;
        };
        if active_step.step_index != step_index {
            return;
        }
        let Some(start_snapshot) = active_step.snapshot else {
            return;
        };
        let Ok(Some(summary)) = snapshot::track_and_diff(root, &start_snapshot) else {
            return;
        };
        if summary.files.is_empty() {
            return;
        }

        if let Some(part) = new_stream_step_finish_part(session_id, assistant_id, summary.hash) {
            self.parts.push(part);
        }

        let Some(part) = new_stream_patch_part(
            session_id,
            assistant_id,
            start_snapshot,
            summary.files,
            Some((summary.additions, summary.deletions)),
        ) else {
            return;
        };
        self.parts.push(part);
    }

    pub fn take_parts(&mut self) -> Vec<message::Part> {
        std::mem::take(&mut self.parts)
    }

    pub fn finish_active_step(&mut self, session_id: &str, assistant_id: &str, root: &str) {
        if let Some(step) = &self.active_step {
            self.finish_tool_round(session_id, assistant_id, root, step.step_index);
        }
    }
}

pub(crate) fn tool_event_kind_name(kind: session_port::ToolEventKind) -> &'static str {
    match kind {
        session_port::ToolEventKind::Start => "start",
        session_port::ToolEventKind::Update => "update",
        session_port::ToolEventKind::Complete => "complete",
    }
}

pub(crate) fn tool_call_status_name(status: &session_port::ToolCallStatus) -> &str {
    match status {
        session_port::ToolCallStatus::Running => "running",
        session_port::ToolCallStatus::Waiting => "waiting",
        session_port::ToolCallStatus::Completed => "completed",
        session_port::ToolCallStatus::Failed => "failed",
        session_port::ToolCallStatus::Denied => "denied",
        session_port::ToolCallStatus::Cancelled => "cancelled",
        session_port::ToolCallStatus::Other(status) => status,
    }
}

pub fn patch_line_stats(diffs: &[snapshot::FileDiff]) -> (i64, i64) {
    diffs.iter().fold((0_i64, 0_i64), |(additions, deletions), diff| {
        (additions.saturating_add(diff.additions), deletions.saturating_add(diff.deletions))
    })
}

pub fn stream_empty_token_info() -> message::TokenInfo {
    message::TokenInfo {
        total: Some(0),
        input: 0,
        output: 0,
        reasoning: 0,
        cache: message::TokenCacheInfo { read: 0, write: 0 },
    }
}

pub fn stream_part_base(
    session_id: &str,
    assistant_id: &str,
    part_id: String,
) -> message::PartBase {
    message::PartBase {
        id: part_id,
        session_id: session_id.to_string(),
        message_id: assistant_id.to_string(),
    }
}

pub fn build_stream_step_start_part(
    session_id: &str,
    assistant_id: &str,
    part_id: String,
    snapshot: Option<String>,
) -> message::Part {
    message::Part::StepStart(message::StepStartPart {
        base: stream_part_base(session_id, assistant_id, part_id),
        snapshot,
    })
}

pub fn new_stream_step_start_part(
    session_id: &str,
    assistant_id: &str,
    snapshot: Option<String>,
) -> Option<message::Part> {
    let part_id = id::ascending(id::Prefix::Part, None).ok()?;
    Some(build_stream_step_start_part(session_id, assistant_id, part_id, snapshot))
}

pub fn build_stream_step_finish_part(
    session_id: &str,
    assistant_id: &str,
    part_id: String,
    snapshot: String,
) -> message::Part {
    message::Part::StepFinish(message::StepFinishPart {
        base: stream_part_base(session_id, assistant_id, part_id),
        reason: "tool_round".to_string(),
        snapshot: Some(snapshot),
        cost: 0.0,
        tokens: stream_empty_token_info(),
    })
}

pub fn new_stream_step_finish_part(
    session_id: &str,
    assistant_id: &str,
    snapshot: String,
) -> Option<message::Part> {
    let part_id = id::ascending(id::Prefix::Part, None).ok()?;
    Some(build_stream_step_finish_part(session_id, assistant_id, part_id, snapshot))
}

pub fn build_stream_patch_part(
    session_id: &str,
    assistant_id: &str,
    part_id: String,
    hash: String,
    files: Vec<String>,
    line_stats: Option<(i64, i64)>,
) -> message::Part {
    let (additions, deletions) = line_stats
        .map_or((None, None), |(additions, deletions)| (Some(additions), Some(deletions)));
    message::Part::Patch(message::PatchPart {
        base: stream_part_base(session_id, assistant_id, part_id),
        hash,
        files,
        additions,
        deletions,
    })
}

pub fn new_stream_patch_part(
    session_id: &str,
    assistant_id: &str,
    hash: String,
    files: Vec<String>,
    line_stats: Option<(i64, i64)>,
) -> Option<message::Part> {
    let part_id = id::ascending(id::Prefix::Part, None).ok()?;
    Some(build_stream_patch_part(session_id, assistant_id, part_id, hash, files, line_stats))
}

pub fn tool_content_to_session_text(content: &str) -> String {
    let parsed = serde_json::from_str::<Value>(content).ok();
    let tool_call_id =
        parsed.as_ref().and_then(|value| value.get("tool_call_id")).and_then(Value::as_str);
    let tool_output = parsed
        .as_ref()
        .and_then(|value| value.get("content"))
        .and_then(Value::as_str)
        .unwrap_or(content);

    match tool_call_id {
        Some(tool_call_id) => {
            format!(
                "[Tool results]\n<tool_result id=\"{tool_call_id}\">\n{tool_output}\n</tool_result>"
            )
        }
        None => format!("[Tool results]\n<tool_result>\n{tool_output}\n</tool_result>"),
    }
}

pub fn merge_gateway_request_options(
    options: Option<Value>,
    agent: Option<String>,
    allowed_tools: Option<Vec<String>>,
    chat_system_prompt: Option<String>,
    top_p: Option<f64>,
    acp_agent: Option<String>,
    acp_allowed_tools: Option<Vec<String>>,
    reasoning_effort: Option<ReasoningEffortDto>,
) -> Value {
    let mut merged = match options {
        Some(Value::Object(map)) => map,
        Some(_) | None => Map::new(),
    };

    if let Some(agent) = agent {
        merged.insert("agent".to_string(), Value::String(agent));
    }

    let allowed_tools_for_acp = allowed_tools.clone();
    if let Some(allowed_tools) = allowed_tools {
        merged.insert(
            "allowed_tools".to_string(),
            Value::Array(allowed_tools.into_iter().map(Value::String).collect()),
        );
    }

    if let Some(chat_system_prompt) = chat_system_prompt
        && !merged.contains_key("chat_system_prompt")
    {
        merged.insert("chat_system_prompt".to_string(), Value::String(chat_system_prompt));
    }

    if let Some(top_p) = top_p
        && !merged.contains_key("top_p")
    {
        merged.insert("top_p".to_string(), Value::from(top_p));
    }

    if let Some(acp_agent) = acp_agent {
        merged.insert("acp_test".to_string(), Value::Bool(true));
        merged.insert("acp_agent".to_string(), Value::String(acp_agent));
        if let Some(acp_allowed_tools) = acp_allowed_tools.or(allowed_tools_for_acp) {
            merged.insert(
                "acp_allowed_tools".to_string(),
                Value::Array(acp_allowed_tools.into_iter().map(Value::String).collect()),
            );
        }
    } else {
        merged.remove("acp_allowed_tools");
    }

    merged.remove("reasoning_effort");
    merged.remove("thought_level");
    if let Some(reasoning_effort) = reasoning_effort {
        merged.insert(
            "reasoning_effort".to_string(),
            serde_json::to_value(reasoning_effort)
                .expect("ReasoningEffortDto always serializes to a string"),
        );
    }

    Value::Object(merged)
}

#[derive(Debug, Clone, Default)]
pub struct DelegateRequestOverrides {
    pub employee_target: Option<EmployeeTarget>,
    pub acp_backend: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub allowed_tools: Option<Vec<String>>,
    pub chat_system_prompt: Option<String>,
    pub top_p: Option<f64>,
    pub default_allowed_skills: Option<Vec<String>>,
    pub trusted_user_selected_skills: Option<Vec<String>>,
}

#[derive(Debug)]
pub struct PreparedStreamHistory {
    pub history: Vec<ui_models::ChatMessage>,
    pub query: String,
    pub preview: String,
}

pub use session_port::chat_stream::GatewayChatStreamCollected;

pub fn normalize_tool_ids(tools: Vec<String>) -> Option<Vec<String>> {
    let mut normalized = Vec::new();
    for tool in tools {
        let trimmed = tool.trim();
        if trimmed.is_empty() || normalized.iter().any(|existing| existing == trimmed) {
            continue;
        }
        normalized.push(trimmed.to_string());
    }
    (!normalized.is_empty()).then_some(normalized)
}

pub fn prepare_stream_history(
    history_messages: Vec<Value>,
    resume_history_only: bool,
    preserve_structured_prompt: bool,
) -> PreparedStreamHistory {
    let total_messages = history_messages.len();
    let mut history = Vec::new();
    let mut query = String::new();
    let mut preview = String::new();
    let mut prior_user_content = None;

    for (idx, message) in history_messages.iter().enumerate() {
        let role = message.get("role").and_then(Value::as_str).unwrap_or("user");
        let source = message.get("content").unwrap_or(&Value::Null);
        let content = gateway_content_to_prompt_text(source, preserve_structured_prompt);

        let normalized_content =
            if role == "tool" { tool_content_to_session_text(&content) } else { content };

        if !resume_history_only && idx + 1 == total_messages && role == "user" {
            query = normalized_content;
            preview = gateway_content_to_title_source(source);
            continue;
        }

        let mapped_role = match role {
            "assistant" => ui_models::ChatRole::Assistant,
            "system" => ui_models::ChatRole::System,
            "developer" => ui_models::ChatRole::Developer,
            "tool" | "native" => ui_models::ChatRole::Tool,
            _ => ui_models::ChatRole::User,
        };

        if mapped_role == ui_models::ChatRole::User {
            prior_user_content = message.get("content");
        }
        history.push(ui_models::ChatMessage {
            role: mapped_role,
            content: normalized_content,
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        });
    }

    if !resume_history_only
        && query.is_empty()
        && let Some(last_user_idx) =
            history.iter().rposition(|message| matches!(message.role, ui_models::ChatRole::User))
    {
        query = history.remove(last_user_idx).content;
        if let Some(content) = prior_user_content {
            preview = gateway_content_to_title_source(content);
        }
    }

    PreparedStreamHistory { history, query, preview }
}

pub(crate) fn gateway_content_to_title_source(content: &Value) -> String {
    let text = match content {
        Value::String(text) => std::borrow::Cow::Borrowed(text.as_str()),
        Value::Array(blocks) => std::borrow::Cow::Owned(
            blocks
                .iter()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => return String::new(),
    };
    session_engine::title::first_response_source(&text)
}

pub(crate) fn gateway_content_to_prompt_text(content: &Value, preserve_structured: bool) -> String {
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    let Some(blocks) = content.as_array() else {
        return String::new();
    };
    if preserve_structured {
        return serde_json::to_string(blocks).unwrap_or_default();
    }

    blocks
        .iter()
        .filter_map(|block| match block.get("type").and_then(Value::as_str) {
            Some("text") => block.get("text").and_then(Value::as_str).map(ToOwned::to_owned),
            Some("image") => {
                let mime_type = block.get("mimeType").and_then(Value::as_str)?;
                let data = block.get("data").and_then(Value::as_str)?;
                Some(format!("[IMAGE:data:{mime_type};base64,{data}]"))
            }
            Some("resource_link") => {
                block.get("uri").and_then(Value::as_str).map(|uri| format!("[Resource: {uri}]"))
            }
            Some("resource") => {
                let resource = block.get("resource")?;
                let uri = resource.get("uri").and_then(Value::as_str).unwrap_or_default();
                let text = resource.get("text").and_then(Value::as_str).unwrap_or_default();
                Some(if text.is_empty() {
                    format!("[Resource: {uri}]")
                } else {
                    format!("[Resource: {uri}]\n{text}")
                })
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn stream_payload_for_non_done_event(
    ev: session_engine::processor_events::StreamEvent,
    assistant_text: &mut String,
    assistant_finish_reason: &mut Option<String>,
    assistant_model: &mut Option<String>,
    current_step_index: &mut Option<u32>,
    stream_session_id: &str,
) -> Option<Value> {
    match ev {
        session_engine::processor_events::StreamEvent::KnowledgeSources(event) => {
            Some(serde_json::json!({
                "type": "chat.knowledge_sources", "message_id": event.message_id, "sources": event.sources
            }))
        }
        session_engine::processor_events::StreamEvent::KnowledgeRetrieval(event) => {
            Some(serde_json::json!({
                "type": "chat.knowledge_retrieval", "message_id": event.message_id, "status": event.status
            }))
        }
        session_engine::processor_events::StreamEvent::LlmRawArtifact(_) => None,
        session_engine::processor_events::StreamEvent::ModelToolCalls(calls) => {
            Some(serde_json::json!({
                "type": "chat.tool_calls", "tool_calls": calls,
            }))
        }
        session_engine::processor_events::StreamEvent::ModelRecovery(state) => {
            let phase = match state.phase {
                session_port::RecoveryPhase::Waiting => "waiting",
                session_port::RecoveryPhase::Recovered => "recovered",
                session_port::RecoveryPhase::Stopped => "stopped",
                session_port::RecoveryPhase::Cancelled => "cancelled",
            };
            Some(serde_json::json!({
                "type": "chat.model_recovery", "session_id": stream_session_id,
                "attempt": state.attempt, "max_attempts": state.max_attempts,
                "wait_ms": state.wait_ms, "phase": phase,
                "reason": state.reason, "next_action": state.next_action,
            }))
        }
        session_engine::processor_events::StreamEvent::ContextLoaded { paths } => {
            Some(serde_json::json!({
                "type": "chat.context_loaded",
                "paths": paths
            }))
        }
        session_engine::processor_events::StreamEvent::Delta(delta) => {
            assistant_text.push_str(&delta);
            Some(serde_json::json!({ "type": "chat.delta", "delta": delta }))
        }
        session_engine::processor_events::StreamEvent::Tool(event) => {
            let separator =
                if assistant_text.is_empty() || assistant_text.ends_with('\n') { "" } else { "\n" };
            let delta = format!("{separator}tool {}\n{}\n", event.name, event.payload);
            assistant_text.push_str(&delta);
            let Some(step_index) = *current_step_index else {
                return Some(serde_json::json!({ "type": "chat.delta", "delta": delta }));
            };
            Some(serde_json::json!({
                "type": "chat.tool",
                "step_index": step_index,
                "call_id": event.call_id,
                "name": event.name,
                "kind": tool_event_kind_name(event.kind),
                "status": tool_call_status_name(&event.status),
                "occurred_ms": event.occurred_ms,
                "payload": event.payload,
            }))
        }
        session_engine::processor_events::StreamEvent::TodoContinuation => {
            Some(serde_json::json!({"type": "chat.todo_continuation"}))
        }
        session_engine::processor_events::StreamEvent::Compaction { phase } => {
            let phase = match phase {
                session_port::CompactionPhase::Started => "started",
                session_port::CompactionPhase::Completed => "completed",
            };
            Some(serde_json::json!({
                "type": "chat.compaction",
                "phase": phase,
            }))
        }
        session_engine::processor_events::StreamEvent::StepStart {
            step_index,
            created_ms,
            model,
        } => {
            *current_step_index = Some(step_index);
            *assistant_finish_reason = None;
            Some(serde_json::json!({
                "type": "chat.step_start",
                "step_index": step_index,
                "created_ms": created_ms,
                "model": model
            }))
        }
        session_engine::processor_events::StreamEvent::StepFinish {
            step_index,
            finished_ms,
            usage,
            finish_reason,
            model,
        } => {
            if finish_reason.is_some() {
                *assistant_finish_reason = finish_reason.clone();
            }
            if model.is_some() {
                *assistant_model = model.clone();
            }
            Some(serde_json::json!({
                "type": "chat.step_finish",
                "step_index": step_index,
                "finished_ms": finished_ms,
                "usage": usage,
                "finish_reason": finish_reason,
                "model": model
            }))
        }
        session_engine::processor_events::StreamEvent::PostToolRound { step_index } => {
            Some(serde_json::json!({
                "type": "chat.post_tool_round",
                "step_index": step_index
            }))
        }
        session_engine::processor_events::StreamEvent::Error(err) => {
            Some(serde_json::json!({ "type": "chat.error", "error": err }))
        }
        session_engine::processor_events::StreamEvent::Done(_) => None,
    }
}

pub fn processor_event_from_prompt_event(
    event: session_port::PromptEvent,
) -> session_engine::processor_events::StreamEvent {
    match event {
        session_port::PromptEvent::KnowledgeSources(event) => {
            session_engine::processor_events::StreamEvent::KnowledgeSources(event)
        }
        session_port::PromptEvent::KnowledgeRetrieval(event) => {
            session_engine::processor_events::StreamEvent::KnowledgeRetrieval(event)
        }
        session_port::PromptEvent::LlmRawArtifact(artifact) => {
            session_engine::processor_events::StreamEvent::LlmRawArtifact(artifact)
        }
        session_port::PromptEvent::ContextLoaded { paths } => {
            session_engine::processor_events::StreamEvent::ContextLoaded { paths }
        }
        session_port::PromptEvent::ModelRecovery(state) => {
            session_engine::processor_events::StreamEvent::ModelRecovery(state)
        }
        session_port::PromptEvent::Text(text) => {
            session_engine::processor_events::StreamEvent::Delta(text)
        }
        session_port::PromptEvent::Tool(event) => {
            session_engine::processor_events::StreamEvent::Tool(event)
        }
        session_port::PromptEvent::TodoContinuation => {
            session_engine::processor_events::StreamEvent::TodoContinuation
        }
        session_port::PromptEvent::Compaction { phase } => {
            session_engine::processor_events::StreamEvent::Compaction { phase }
        }
        session_port::PromptEvent::StepStart { step_index, created_ms, model } => {
            session_engine::processor_events::StreamEvent::StepStart {
                step_index,
                created_ms,
                model,
            }
        }
        session_port::PromptEvent::StepFinish {
            step_index,
            finished_ms,
            usage,
            finish_reason,
            model,
        } => session_engine::processor_events::StreamEvent::StepFinish {
            step_index,
            finished_ms,
            usage,
            finish_reason,
            model,
        },
        session_port::PromptEvent::PostToolRound { step_index } => {
            session_engine::processor_events::StreamEvent::PostToolRound { step_index }
        }
        session_port::PromptEvent::Terminated(termination) => match termination {
            session_port::PromptTermination::Completed(usage) => {
                session_engine::processor_events::StreamEvent::Done(usage)
            }
            session_port::PromptTermination::Cancelled => {
                session_engine::processor_events::StreamEvent::Error("cancelled".to_string())
            }
            session_port::PromptTermination::Failed(error) => {
                session_engine::processor_events::StreamEvent::Error(error)
            }
        },
    }
}

pub async fn resolve_delegate_request_overrides<H: StreamHost>(
    agent_name: Option<String>,
    allowed_tools: Option<Vec<String>>,
    explicit_model: Option<String>,
) -> Result<DelegateRequestOverrides, ApiError> {
    let agent_name = agent_name.and_then(|value| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    });
    let explicit_allowed_tools =
        allowed_tools.map(|tools| normalize_tool_ids(tools).unwrap_or_default());

    let Some(agent_name) = agent_name else {
        return Ok(DelegateRequestOverrides {
            model: explicit_model,
            allowed_tools: explicit_allowed_tools,
            ..DelegateRequestOverrides::default()
        });
    };

    let Some(config) = H::agent(&agent_name).await else {
        return Err(ApiError::bad_request(format!("unknown agent: {}", agent_name)));
    };

    let runtime_config =
        H::config().await.map_err(|error| ApiError::bad_request(error.to_string()))?;
    resolve_delegate_overrides_from_config::<H>(
        agent_name,
        config,
        &runtime_config,
        explicit_allowed_tools,
        explicit_model,
    )
    .await
}

pub(crate) async fn resolve_delegate_overrides_from_config<H: StreamHost>(
    agent_name: String,
    config: config_agent::AgentDefinitionConfig,
    runtime_config: &config_aggregate::Config,
    explicit_allowed_tools: Option<Vec<String>>,
    explicit_model: Option<String>,
) -> Result<DelegateRequestOverrides, ApiError> {
    let explicit_model = explicit_model
        .filter(|model| !model.trim().is_empty());
    let workspace = instance::directory();
    let defaults = H::native_agent_defaults(
        runtime_config,
        &agent_name,
        explicit_model.as_deref(),
        Path::new(&workspace),
    )
    .await
    .map_err(|error| ApiError::bad_request(error.to_string()))?;
    resolve_delegate_policy(agent_name, config, defaults, explicit_allowed_tools, explicit_model)
}

pub fn resolve_delegate_policy(
    agent_name: String,
    config: config_agent::AgentDefinitionConfig,
    defaults: Option<session_engine::capability_policy::NativeAgentDefaults>,
    explicit_allowed_tools: Option<Vec<String>>,
    explicit_model: Option<String>,
) -> Result<DelegateRequestOverrides, ApiError> {
    if config.force_model_selection
        && explicit_model.as_ref().is_some_and(|model| {
            model != &format!("{}/{}", config.provider, config.model)
        })
    {
        return Err(ApiError::bad_request(
            "explicit model conflicts with forced agent model binding",
        ));
    }
    let fixed_model = match &config.defaults.model {
        config_agent_profile::AgentDefault::Fixed(model) => {
            Some(format!("{}/{}", model.provider, model.model))
        }
        config_agent_profile::AgentDefault::Inherit => None,
    };
    let model = defaults
        .as_ref()
        .and_then(|defaults| defaults.effective.model.as_ref())
        .map(|model| format!("{}/{}", model.provider, model.model))
        .or_else(|| delegated_model_override(&config, explicit_model.or(fixed_model)));
    let chat_system_prompt = config
        .system_prompt
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);

    let has_fixed_mcp = defaults
        .as_ref()
        .is_some_and(|defaults| defaults.mcp_fixed && !defaults.effective.mcp.is_empty());
    let default_tools = |mut configured: Vec<String>| {
        if has_fixed_mcp && configured.iter().all(|tool| !tool.starts_with("mcp__")) {
            configured.push(INHERIT_MCP_TOOLS.to_string());
        }
        configured
    };

    if config_agent::can_delegate_from_agent(&agent_name) {
        let allowed_tools = if agent_name == config_agent::SHIJU_BUTLER_AGENT_KEY
            && !config.allowed_tools.is_empty()
        {
            let configured = normalize_tool_ids(config.allowed_tools).unwrap_or_default();
            let can_inherit_mcp = matches!(config.runtime, config_agent_profile::AgentRuntime::Native)
                && configured.iter().all(|tool| !tool.starts_with("mcp__"));
            Some(match explicit_allowed_tools {
                Some(mut requested) => {
                    requested.retain(|tool| {
                        configured.contains(tool) || (can_inherit_mcp && tool == INHERIT_MCP_TOOLS)
                    });
                    requested
                }
                None => default_tools(configured),
            })
        } else {
            explicit_allowed_tools
        };
        return Ok(DelegateRequestOverrides {
            agent: Some(agent_name),
            model,
            allowed_tools,
            default_allowed_skills: normalize_tool_ids(config.allowed_skills),
            chat_system_prompt,
            top_p: config.top_p,
            ..DelegateRequestOverrides::default()
        });
    }

    let mut registered_tools = explicit_allowed_tools.unwrap_or_else(|| {
        default_tools(normalize_tool_ids(config.allowed_tools).unwrap_or_default())
    });
    registered_tools.retain(|tool| {
        !matches!(tool.trim().to_ascii_lowercase().as_str(), "agenttool" | "agent_tool" | "agent")
    });

    Ok(DelegateRequestOverrides {
        employee_target: None,
        acp_backend: None,
        agent: Some(agent_name),
        model,
        allowed_tools: Some(registered_tools),
        default_allowed_skills: normalize_tool_ids(config.allowed_skills),
        trusted_user_selected_skills: None,
        chat_system_prompt,
        top_p: config.top_p,
    })
}

pub fn merge_delegate_skill_options(
    mut options: Value,
    default_allowed_skills: Option<Vec<String>>,
    trusted_user_selected_skills: Option<Vec<String>>,
) -> Value {
    if let Some(options) = options.as_object_mut() {
        if let Some(default_allowed_skills) = default_allowed_skills {
            options.insert(
                "delegate_default_allowed_skills".to_string(),
                Value::Array(default_allowed_skills.into_iter().map(Value::String).collect()),
            );
        }
        if let Some(trusted_user_selected_skills) = trusted_user_selected_skills
            && !options.contains_key("delegate_trusted_user_selected_skills")
        {
            options.insert(
                "delegate_trusted_user_selected_skills".to_string(),
                Value::Array(trusted_user_selected_skills.into_iter().map(Value::String).collect()),
            );
        }
    }
    options
}

pub fn delegated_model_override(
    config: &config_agent::DelegateAgentConfig,
    explicit_model: Option<String>,
) -> Option<String> {
    if config.force_model_selection && config.has_complete_model_binding() {
        return Some(format!("{}/{}", config.provider.trim(), config.model.trim()));
    }
    explicit_model
}

pub async fn start_gateway_chat_stream<H: StreamHost>(
    tenant: TenantScope,
    dir: String,
    body: GatewayChatStreamRequest,
    background_full_access: Option<bool>,
    abort_token: Option<tokio_util::sync::CancellationToken>,
) -> Result<UnboundedReceiver<Value>, ApiError> {
    let (tx, rx) = mpsc::unbounded_channel::<Value>();
    start_gateway_chat_producer::<H>(
        tenant,
        dir,
        body,
        background_full_access,
        abort_token,
        None,
        move |payload, _terminal| tx.send(payload).is_ok(),
    )
    .await?;
    Ok(rx)
}

pub async fn start_employee_chat_stream<H: StreamHost>(
    tenant: TenantScope,
    dir: String,
    body: GatewayChatStreamRequest,
    authorization: EmployeeAuthorization,
    abort: tokio_util::sync::CancellationToken,
) -> Result<UnboundedReceiver<Value>, ApiError> {
    let (tx, rx) = mpsc::unbounded_channel();
    let revoked = authorization.revoked.clone();
    start_chat_producer::<H>(
        tenant, dir, body, None, Some(abort), None, Some(authorization),
        H::tool_context(), false,
        move |payload, _terminal| !revoked.is_cancelled() && tx.send(payload.into_value()).is_ok(),
    ).await?;
    Ok(rx)
}

fn validate_agent_selection_options(options: Option<&Value>) -> Result<(), ApiError> {
    if options.is_some_and(|options| options.get("agent_binding").is_some()) {
        return Err(ApiError::bad_request("agent_binding is server-owned"));
    }
    if ["acp_agent", "acp_test"].iter().any(|key| {
        options.is_some_and(|options| options.get(*key).is_some())
    }) {
        return Err(ApiError::bad_request("select the ACP backend through agent"));
    }
    Ok(())
}

pub(crate) fn validate_public_acp_chat_options(options: Option<&Value>) -> Result<(), ApiError> {
    validate_agent_selection_options(options)?;
    let Some(options) = options else { return Ok(()) };
    vw_api_chat::chat::read_acp_native_selection(options).map_err(ApiError::bad_request)?;
    validate_acp_fields(options, true)
}

fn validate_acp_fields(value: &Value, root: bool) -> Result<(), ApiError> {
    match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                match key.as_str() {
                    "acp_session_mode" | "acp_session_config" | "acp_session_model"
                    | "acp_native_model" | "acp_model" | "acp_auth_policy" => {
                        return Err(ApiError::bad_request(format!("{key} is private")));
                    }
                    ACP_NATIVE_SELECTION if root => continue,
                    "acp_permission_mode" | "acp_non_interactive_permissions" | "full_access"
                        if !root => {
                            return Err(ApiError::bad_request("nested ACP permissions are not allowed"));
                        }
                    ACP_NATIVE_SELECTION | "acp_agent" | "acp_test" | "agent_binding" => {
                        return Err(ApiError::bad_request("nested ACP overrides are not allowed"));
                    }
                    _ => validate_acp_fields(child, false)?,
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                validate_acp_fields(item, false)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn validate_native_binding(
    body: &GatewayChatStreamRequest,
    backend: Option<&str>,
    forced: bool,
) -> Result<(), ApiError> {
    let Some(selection) = body.acp_native_selection().map_err(ApiError::bad_request)? else {
        return Ok(());
    };
    if backend.is_none() || forced || body.acp_model_source != AcpModelSource::CliLocal
        || body.model.is_some()
        || selection.is_some_and(|value| Some(value.backend.as_str()) != backend)
    {
        return Err(ApiError::bad_request("native selection requires its bound CLI-local ACP backend"));
    }
    Ok(())
}

// Only the admitted scheduler handoff may supply a nested selection. Strip the
// duplicate before forwarding options so later merges cannot resurrect it.
pub(crate) fn normalize_handoff_selection(body: &mut GatewayChatStreamRequest) -> Result<(), ApiError> {
    let direct = body.acp_native_selection().map_err(ApiError::bad_request)?;
    let Some(handoff) = body.options.as_mut()
        .and_then(|options| options.get_mut(SCHEDULER_HANDOFF_OPTION)) else {
        return Ok(());
    };
    let selection = vw_api_chat::chat::read_acp_native_selection(handoff)
        .map_err(ApiError::bad_request)?;
    if direct.is_some() && direct != selection {
        return Err(ApiError::bad_request("native selection conflicts with scheduler handoff"));
    }
    if let Some(selection) = selection {
        if !handoff["reasoning_effort"].is_null() {
            return Err(ApiError::bad_request("native selection conflicts with scheduler effort"));
        }
        if let Some(fields) = handoff.as_object_mut() {
            fields.remove(ACP_NATIVE_SELECTION);
        }
        body.set_acp_native_selection(selection.as_ref()).map_err(ApiError::bad_request)?;
    }
    Ok(())
}

pub fn merge_acp_model_source(body: &mut GatewayChatStreamRequest) -> Result<(), ApiError> {
    validate_public_acp_chat_options(body.options.as_ref())?;
    if body.model.as_deref().is_some_and(|model| model.trim().starts_with("acp://") || model.trim().starts_with("acp/")) {
        return Err(ApiError::bad_request("ACP source markers are not chat models"));
    }
    for message in &body.messages {
        for key in ["metadata", "options"] {
            if let Some(value) = message.get(key) {
                validate_acp_fields(value, false)?;
            }
        }
    }
    let mut options = match body.options.take() {
        None => Map::new(),
        Some(Value::Object(options)) => options,
        Some(_) => return Err(ApiError::bad_request("chat options must be an object")),
    };
    let source = match options.get("acp_model_source") {
        Some(value) => {
            let source: AcpModelSource = serde_json::from_value(value.clone())
                .map_err(|_| ApiError::bad_request("invalid acp_model_source"))?;
            if (body.acp_model_source != AcpModelSource::SessionModel || options.contains_key(ACP_NATIVE_SELECTION))
                && body.acp_model_source != source
            {
                return Err(ApiError::bad_request("conflicting ACP model sources"));
            }
            source
        }
        None => body.acp_model_source,
    };
    if options.contains_key(ACP_NATIVE_SELECTION) {
        if source != AcpModelSource::CliLocal || body.model.is_some()
            || ["model", "provider_id", "model_id"].iter().any(|key| options.contains_key(*key))
            || options.get(SCHEDULER_HANDOFF_OPTION).is_some_and(|handoff| {
                handoff["acp_model_source"] != "cli_local" || !handoff["model"].is_null()
            })
        {
            return Err(ApiError::bad_request("conflicting native ACP model or source"));
        }
        body.reasoning_effort = None;
        options.remove("reasoning_effort");
        options.remove("thought_level");
    }
    body.acp_model_source = source;
    options.insert("acp_model_source".into(), serde_json::json!(source));
    body.options = Some(Value::Object(options));
    Ok(())
}

pub async fn prepare_gateway_agent_request<H: StreamHost>(
    body: &mut GatewayChatStreamRequest,
    background_full_access: Option<bool>,
) -> Result<DelegateRequestOverrides, ApiError> {
    prepare_gateway_agent_request_with_employee::<H>(body, background_full_access, None, false).await
}

async fn prepare_gateway_agent_request_with_employee<H: StreamHost>(
    body: &mut GatewayChatStreamRequest,
    background_full_access: Option<bool>,
    employee_account_scope: Option<&str>,
    cron_run: bool,
) -> Result<DelegateRequestOverrides, ApiError> {
    let employee_verified = employee_account_scope.is_some();
    if body.options.as_ref().is_some_and(|options| options.get(SCHEDULER_HANDOFF_OPTION).is_some()) {
        let session = body.session_id.as_ref().map(|id| id.0.as_str()).unwrap_or_default();
        if background_full_access != Some(false)
            || !(session.starts_with(SCHEDULER_EXECUTION_SESSION_PREFIX)
                || session.starts_with(TASK_REPLY_SESSION_PREFIX))
            || !H::scheduler_owns_session(session)
        {
            return Err(ApiError::bad_request("scheduler handoff options are server-owned"));
        }
        normalize_handoff_selection(body)?;
    }
    merge_acp_model_source(body)?;
    let target = body.options.as_mut().and_then(Value::as_object_mut)
        .and_then(|options| options.remove("employee_target"));
    let employee_admission = if employee_verified {
        let target = target.map(serde_json::from_value::<EmployeeTarget>).transpose()
            .map_err(|_| ApiError::bad_request("invalid employee_target"))?;
        Some(target)
    } else {
        if target.is_some() {
            return Err(ApiError::bad_request("employee_target requires the employee ACP backend"));
        }
        None
    };
    if employee_verified {
        let invalid_text = || ApiError::bad_request("Employee ACP requires a non-empty text message");
        let content = body.messages.last_mut()
            .filter(|message| message["role"] == "user")
            .and_then(|message| message.get_mut("content"))
            .ok_or_else(invalid_text)?;
        if let Value::Array(blocks) = content {
            let text = blocks.iter().map(|block| {
                (block["type"] == "text").then(|| block["text"].as_str()).flatten()
            }).collect::<Option<String>>().ok_or_else(invalid_text)?;
            *content = Value::String(text);
        }
        if content.as_str().is_none_or(|text| text.trim().is_empty()) {
            return Err(invalid_text());
        }
        body.allowed_tools = Some(Vec::new());
        body.acp_allowed_tools = Some(Vec::new());
        if let Some(options) = body.options.as_mut().and_then(Value::as_object_mut) {
            for key in ["tool_ids", "skill_ids", "mcp_tool_ids"] {
                options.remove(key);
            }
        }
        body.model = None;
        body.reasoning_effort = None;
    }
    let options = body.options.as_ref();
    let ephemeral =
        options.and_then(|options| options.get("goal_evaluation")).and_then(Value::as_bool)
            == Some(true)
            && body.session_id.as_ref().is_none_or(|id| id.0.trim().is_empty());
    if !ephemeral && body.session_id.as_ref().is_none_or(|id| id.0.trim().is_empty()) {
        body.session_id = Some(
            id::ascending(id::Prefix::Session, None)
                .map_err(|error| ApiError::internal(error.to_string()))?
                .into(),
        );
    }
    let session = body.session_id.as_ref().map(|id| id.0.as_str()).unwrap_or_default();
    let handoff = body.options.as_ref().and_then(|options| options.get(SCHEDULER_HANDOFF_OPTION));
    let task_reply = session.starts_with(TASK_REPLY_SESSION_PREFIX);
    let (binding, config) = H::prepare_binding(
        session,
        body.agent.as_deref(),
        body.model.as_deref(),
        Path::new(&instance::directory()),
        match (employee_account_scope, &employee_admission) {
            (Some(account_scope), Some(target)) => EmployeeAdmission::Verified {
                target: target.as_ref(),
                account_scope,
            },
            _ => EmployeeAdmission::Unverified,
        },
    )
    .await
    .map_err(|error| ApiError::bad_request(error.to_string()))?;
    let employee_target = binding.employee_target().cloned();
    let acp_backend = match &binding.runtime {
        config_agent_profile::AgentRuntime::Native => None,
        config_agent_profile::AgentRuntime::Acp { backend } => Some(backend.clone()),
    };
    let employee = acp_backend.as_deref() == Some("employee-acp");
    let native = body.options.as_ref().is_some_and(|options| options.get(ACP_NATIVE_SELECTION).is_some());
    if native {
        validate_native_binding(body, acp_backend.as_deref(), binding.force_model_selection)?;
    }
    if native && (employee != employee_verified
        || employee && (employee_target.is_none()
            || background_full_access.is_some()
            || cron_run
            || !employee_account_scope.is_some_and(|scope| binding.employee_account_matches(scope))))
    {
        return Err(ApiError::bad_request("native selection requires the verified employee session"));
    }
    if let Some(handoff) = handoff {
        if employee {
            return Err(ApiError::bad_request("employee ACP does not support workflow scheduling"));
        }
        let explicit_source = handoff.get("acp_model_source").is_some();
        if acp_backend.is_none() && explicit_source {
            return Err(ApiError::bad_request("ACP model source requires an ACP workflow agent"));
        }
        if let Some(backend) = &acp_backend {
            if ["tool_ids", "skill_ids", "mcp_tool_ids"]
                .iter()
                .any(|key| handoff.get(key).is_some())
            {
                return Err(ApiError::bad_request(
                    "this ACP scheduler path does not support an explicit tool, skill or MCP selection",
                ));
            }
            let requested = if explicit_source {
                Some(body.acp_model_source)
            } else if body.model.is_some() || binding.force_model_selection
                || matches!(binding.defaults.model, config_agent_profile::AgentDefault::Fixed(_))
            {
                Some(AcpModelSource::SessionModel)
            } else {
                None
            };
            if requested == Some(AcpModelSource::CliLocal)
                && (body.model.is_some() || binding.force_model_selection)
            {
                return Err(ApiError::bad_request(
                    "CLI-local model source conflicts with a ShiJu model binding",
                ));
            }
            body.acp_model_source = H::scheduler_acp_source(backend, requested)
                .map_err(ApiError::bad_request)?;
        }
    }
    let scheduler_handoff_acp = handoff.is_some() && acp_backend.is_some();
    let cron_acp = cron_run && acp_backend.is_some();
    if let Some(backend) = acp_backend.as_deref().filter(|_| cron_acp)
        && body.acp_model_source == AcpModelSource::CliLocal
    {
        if binding.force_model_selection || body.model.is_some() {
            return Err(ApiError::bad_request(
                "CLI-local model source conflicts with a ShiJu model binding",
            ));
        }
        let resolved = H::scheduler_acp_source(backend, Some(AcpModelSource::CliLocal))
            .map_err(ApiError::bad_request)?;
        validate_session_model_source(AcpModelSource::CliLocal, resolved)?;
    }
    if employee {
        body.acp_model_source = AcpModelSource::CliLocal;
    } else if acp_backend.is_some() && binding.force_model_selection {
        body.acp_model_source = AcpModelSource::SessionModel;
    }
    let model = if employee {
        None
    } else if cron_run {
        body.model.clone()
    } else {
        let inherit_source = is_scheduler_followup(session, background_full_access);
        let (model, source) = session_model::<H>(
            body.model.as_deref(), body.acp_model_source, &body.messages, &mut body.options,
            &binding, session, inherit_source,
        ).await?;
        body.acp_model_source = source;
        model
    };
    if native {
        validate_session_model_source(body.acp_model_source, AcpModelSource::CliLocal)?;
        if model.is_some() {
            return Err(ApiError::bad_request("native selection conflicts with the locked model"));
        }
        if let Some(backend) = acp_backend.as_deref() {
            if !scheduler_handoff_acp && !cron_acp {
                let supported = H::resolve_acp_source(backend, Some(body.acp_model_source))
                    .map_err(ApiError::bad_request)?;
                validate_session_model_source(body.acp_model_source, supported)?;
            }
            if (employee || cron_run)
                && let Some(locked) = H::locked_acp_model(session, &instance::directory())
                    .map_err(ApiError::bad_request)?
            {
                validate_session_model_source(body.acp_model_source, locked.source)?;
            }
        }
    }
    let explicit_full_access = body.options.as_ref()
        .and_then(|options| options.get("full_access"))
        .map(|value| {
            value.as_bool().ok_or_else(|| ApiError::bad_request("full_access must be a boolean"))
        })
        .transpose()?;
    let background_acp_access = background_full_access.filter(|_| acp_backend.is_some());
    let full_access = if employee {
        false
    } else {
        match background_acp_access {
            Some(granted) => granted || (scheduler_handoff_acp && !task_reply),
            None => {
                let initial_access = binding.defaults.full_access
                    && !session.starts_with(TASK_REPLY_SESSION_PREFIX);
                H::resolve_full_access(session, explicit_full_access, initial_access)
                    .await
                    .map_err(|error| ApiError::bad_request(error.to_string()))?
            }
        }
    };
    let mut options = body.options.take().unwrap_or_else(|| serde_json::json!({}));
    let values = options
        .as_object_mut()
        .ok_or_else(|| ApiError::bad_request("options must be an object"))?;
    values.insert("full_access".into(), Value::Bool(full_access));
    values.insert("acp_model_source".into(), serde_json::json!(body.acp_model_source));
    if scheduler_handoff_acp {
        for (key, value) in [
            ("acp_force_new_session", serde_json::json!(!task_reply)),
            ("acp_close_client_after_request", serde_json::json!(true)),
            ("acp_history_strategy", serde_json::json!("discard")),
            ("acp_history_recent_count", serde_json::json!(1)),
            ("acp_permission_mode", serde_json::json!(if task_reply {
                "approve-reads"
            } else {
                "approve-all"
            })),
            ("acp_non_interactive_permissions", serde_json::json!("deny")),
        ] {
            values.insert(key.into(), value);
        }
        if let Some(effort) = body.reasoning_effort {
            values.insert("acp_session_config".into(), serde_json::json!({"reasoning_effort": effort}));
        }
    }
    if background_acp_access.is_some() {
        values
            .entry("acp_non_interactive_permissions")
            .or_insert_with(|| serde_json::json!("deny"));
    }
    body.options = Some(options);
    body.agent = Some(binding.agent.clone());
    let definition = config
        .agents
        .get(&binding.agent)
        .cloned()
        .ok_or_else(|| ApiError::internal("bound agent definition missing"))?;
    let mut requested_tools =
        body.allowed_tools.clone().map(|tools| normalize_tool_ids(tools).unwrap_or_default());
    if cron_run && let Some(tools) = requested_tools.as_mut() {
        if acp_backend.is_some() {
            return Err(ApiError::bad_request("this ACP scheduler path does not support an explicit tool selection"));
        }
        let use_live_catalog = binding.agent == config_agent::SHIJU_BUTLER_AGENT_KEY
            && definition.allowed_tools.is_empty();
        tools.retain(|id| {
            !id.starts_with("mcp__") && id != INHERIT_MCP_TOOLS
                && (use_live_catalog || definition.allowed_tools.contains(id))
        });
    }
    let mut overrides = resolve_delegate_overrides_from_config::<H>(
        binding.agent,
        definition,
        &config,
        requested_tools,
        model,
    )
    .await?;
    if employee || native
        || ((scheduler_handoff_acp || cron_acp) && body.acp_model_source == AcpModelSource::CliLocal)
    {
        overrides.model = None;
    }
    overrides.acp_backend = acp_backend;
    overrides.employee_target = employee_target;
    Ok(overrides)
}

fn is_scheduler_followup(session: &str, background_full_access: Option<bool>) -> bool {
    background_full_access.is_none()
        && (session.starts_with(SCHEDULER_EXECUTION_SESSION_PREFIX)
            || session.starts_with(TASK_REPLY_SESSION_PREFIX))
}

async fn session_model<H: StreamHost>(
    requested: Option<&str>,
    mut source: AcpModelSource,
    messages: &[Value],
    options: &mut Option<Value>,
    binding: &session_engine::agent_binding::AgentBinding,
    session: &str,
    inherit_source: bool,
) -> Result<(Option<String>, AcpModelSource), ApiError> {
    if session.is_empty() {
        return Ok((requested.map(str::to_owned), source));
    }
    let mut select_source = |locked| {
        if inherit_source {
            source = locked;
            Ok(())
        } else {
            validate_session_model_source(source, locked)
        }
    };
    let fork_execution = if let Some(project) = instance::project() {
        H::fork_execution(&project.id, session)
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?
    } else {
        None
    };
    let fork_selectable = fork_execution.as_ref().is_some_and(|state| !state.started);
    let acp = matches!(&binding.runtime, config_agent_profile::AgentRuntime::Acp { .. });
    let locked = if !fork_selectable
        && acp
        && let Some(locked) =
            H::locked_acp_model(session, &instance::directory()).map_err(ApiError::bad_request)?
    {
        select_source(locked.source)?;
        locked.provider_id.zip(locked.model).map(|(provider, model)| format!("{provider}/{model}"))
    } else {
        let history = if fork_selectable {
            Vec::new()
        } else {
            message::messages(session, Some(2))
                .await
                .map_err(|error| ApiError::internal(error.to_string()))?
                .into_iter()
                .filter(|entry| {
                    fork_execution.as_ref().is_none_or(|state| {
                        !state.inherited_message_ids.iter().any(|id| id == entry.info.id())
                    })
                })
                .collect()
        };
        let previous = history.iter().find_map(|entry| {
            let (provider, model) = match &entry.info {
                message::Info::Assistant(assistant) => {
                    (&assistant.provider_id, &assistant.model_id)
                }
                message::Info::User(user) => (&user.model.provider_id, &user.model.model_id),
            };
            (!provider.is_empty() && !model.is_empty()).then_some((provider, model))
        });
        match previous {
            Some((provider, _)) if acp && provider == "acp" => {
                select_source(AcpModelSource::CliLocal)?;
                None
            }
            Some((provider, model)) => {
                if acp {
                    select_source(AcpModelSource::SessionModel)?;
                }
                Some(format!("{provider}/{model}"))
            }
            None if acp => return Ok((requested.map(str::to_owned), source)),
            None => match &binding.defaults.model {
                config_agent_profile::AgentDefault::Fixed(model) => {
                    Some(format!("{}/{}", model.provider, model.model))
                }
                config_agent_profile::AgentDefault::Inherit => None,
            },
        }
    };
    if !acp
        && !binding.force_model_selection
        && !inherit_source
        && options.as_ref().and_then(|options| options["desktop_resume_history_only"].as_bool())
            != Some(true)
    {
        let content = messages.last()
            .filter(|message| message["role"] == "user")
            .map(|message| gateway_content_to_prompt_text(&message["content"], false));
        if let Some(content) = content.filter(|content| !content.trim().is_empty())
            && let Some(route) = H::repair_native_media_model(
                locked.as_deref(),
                requested,
                content.contains("[IMAGE:"),
            ).await
        {
            use vw_api_media::{
                IMAGE_EDIT_OPTION, IMAGE_GENERATION_AUTO_OPTION, MEDIA_MODEL_SELECTION_OPTION,
                MEDIA_WORKFLOW_OPERATION_OPTION, VIDEO_UNDERSTANDING_AUTO_OPTION,
            };
            let options = options.get_or_insert_with(|| serde_json::json!({}));
            let options = options.as_object_mut()
                .ok_or_else(|| ApiError::bad_request("options must be an object"))?;
            if !route.workflow && (options.contains_key(MEDIA_WORKFLOW_OPERATION_OPTION)
                || route.selection.operation == vw_api_media::MediaOperation::ImageEdit)
            {
                return Err(ApiError::bad_request("请为媒体工作流配置支持工具调用的会话模型"));
            }
            if ![
                IMAGE_EDIT_OPTION, IMAGE_GENERATION_AUTO_OPTION, MEDIA_MODEL_SELECTION_OPTION,
                MEDIA_WORKFLOW_OPERATION_OPTION, VIDEO_UNDERSTANDING_AUTO_OPTION,
            ].iter().any(|key| options.contains_key(*key)) {
                if route.workflow {
                    options.insert(MEDIA_WORKFLOW_OPERATION_OPTION.into(), serde_json::json!(route.selection.operation));
                }
                options.insert(MEDIA_MODEL_SELECTION_OPTION.into(), serde_json::json!(route.selection));
            }
            return Ok((Some(route.model), source));
        }
    }
    if let Some(locked) = &locked
        && requested.map(str::trim).is_some_and(|model| {
            !model.is_empty() && model != locked
        })
    {
        return Err(ApiError::bad_request("changing a session model requires a new session"));
    }
    Ok((locked, source))
}

pub(crate) fn validate_session_model_source(
    requested: vw_api_acp_model::acp_model_source::AcpModelSource,
    locked: vw_api_acp_model::acp_model_source::AcpModelSource,
) -> Result<(), ApiError> {
    if requested != locked {
        return Err(ApiError::bad_request(
            "changing a session model source requires a new session",
        ));
    }
    Ok(())
}

type SharedPromptCancel = Arc<Mutex<Option<session_port::PromptCancelHandle>>>;

pub async fn start_gateway_chat_producer<H: StreamHost>(
    tenant: TenantScope,
    dir: String,
    body: GatewayChatStreamRequest,
    background_full_access: Option<bool>,
    abort_token: Option<tokio_util::sync::CancellationToken>,
    prompt_cancel: Option<SharedPromptCancel>,
    mut send: impl FnMut(Value, bool) -> bool + Send + 'static,
) -> Result<(), ApiError> {
    start_chat_producer::<H>(
        tenant,
        dir,
        body,
        background_full_access,
        abort_token,
        prompt_cancel,
        None,
        H::tool_context(),
        false,
        move |payload, terminal| send(payload.into_value(), terminal),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn start_chat_producer<H: StreamHost>(
    tenant: TenantScope,
    dir: String,
    mut body: GatewayChatStreamRequest,
    background_full_access: Option<bool>,
    abort_token: Option<tokio_util::sync::CancellationToken>,
    prompt_cancel: Option<SharedPromptCancel>,
    employee: Option<EmployeeAuthorization>,
    delegated_context: H::ToolContext,
    publish_cron_session: bool,
    send: impl FnMut(StreamOutbound, bool) -> bool + Send + 'static,
) -> Result<(), ApiError> {
    let fork = match body.session_id.as_ref().map(|id| id.0.trim()).filter(|id| !id.is_empty()) {
        Some(id) => {
            H::forked_session(id).await.map_err(|error| ApiError::internal(error.to_string()))?
        }
        None => None,
    };
    let project = instance::project()
        .ok_or_else(|| ApiError::internal("chat stream is missing project context"))?;
    let prompt_guard = match body.session_id.as_ref().map(|id| id.0.trim()) {
        Some(session_id) if !session_id.is_empty() => {
            Some(message::lock_stream_prompt(&tenant, &project.id, session_id).await)
        }
        _ => None,
    };
    let (dir, fork_history) = match fork {
        Some(info) => {
            let history = H::load_fork_history(&info)
                .await
                .map_err(|error| ApiError::bad_request(error.to_string()))?;
            (info.directory, Some(history))
        }
        None => (dir, None),
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let metadata = tokio::fs::metadata(&dir).await.map_err(|error| {
            ApiError::bad_request(format!("无法访问会话工作目录 {dir}：{error}"))
        })?;
        if !metadata.is_dir() {
            return Err(ApiError::bad_request(format!("会话工作目录不是目录：{dir}")));
        }
    }
    let (session_project, _) = H::project_from_directory(&tenant, &dir)
        .await
        .map_err(|error| ApiError::bad_request(format!("无法解析会话项目：{error}")))?;
    if employee.as_ref().is_some_and(|auth| auth.revoked.is_cancelled()) {
        return Err(ApiError {
            status: StatusCode::UNAUTHORIZED,
            message: "Employee account authorization changed".into(),
        });
    }
    let delegate_overrides =
        prepare_gateway_agent_request_with_employee::<H>(
            &mut body,
            background_full_access,
            employee.as_ref().map(|auth| auth.account_scope.as_str()),
            publish_cron_session,
        ).await?;
    let employee = employee.zip(delegate_overrides.employee_target.clone());
    let GatewayChatStreamRequest {
        acp_model_source,
        session_id,
        messages,
        system: _,
        model: _,
        reasoning_effort,
        agent: _,
        allowed_tools: _,
        acp_allowed_tools,
        options,
    } = body;

    let persisted_acp_history = acp_history::requires_persisted_history(
        acp_model_source, delegate_overrides.acp_backend.as_deref(),
    );
    let harn_gateway_history = persisted_acp_history && delegate_overrides.acp_backend.as_deref() == Some("harn");
    let model = delegate_overrides.model.clone();
    let message_agent = delegate_overrides.agent.clone().unwrap_or_else(|| "gateway".to_string());
    let employee_revoked = employee.as_ref().map(|(auth, _)| auth.revoked.clone());
    let employee_prompt = employee.map(|(auth, target)| (target, auth));
    let employee = employee_prompt.is_some();
    let preserve_structured_prompt = delegate_overrides.acp_backend.is_some();
    let background_acp = background_full_access.is_some() && preserve_structured_prompt;
    let options = merge_gateway_request_options(
        options,
        delegate_overrides.agent,
        delegate_overrides.allowed_tools,
        delegate_overrides.chat_system_prompt,
        delegate_overrides.top_p,
        delegate_overrides.acp_backend,
        acp_allowed_tools,
        reasoning_effort,
    );
    let options = merge_delegate_skill_options(
        options,
        delegate_overrides.default_allowed_skills,
        delegate_overrides.trusted_user_selected_skills,
    );
    let direct_file_media = cfg!(not(target_arch = "wasm32"))
        && (options.get(vw_api_media::VIDEO_UNDERSTANDING_AUTO_OPTION).and_then(Value::as_bool)
            == Some(true)
            || matches!(
                options.get(vw_api_media::MEDIA_MODEL_SELECTION_OPTION)
                    .and_then(|selection| selection.get("operation"))
                    .and_then(Value::as_str),
                Some("audio_transcribe" | "video_understand")
            ));
    let resume_history_only =
        options.get("desktop_resume_history_only").and_then(Value::as_bool).unwrap_or(false);
    if harn_gateway_history && resume_history_only {
        return Err(ApiError::bad_request("Harn continuation requires a new user message"));
    }
    let approval_manager = H::approval_manager().await;

    let root_dir = dir;
    let project_context = instance::Context {
        directory: instance::directory(),
        worktree: instance::worktree(),
        project,
    };
    let goal_evaluation = options.get("goal_evaluation").and_then(Value::as_bool).unwrap_or(false);
    let stream_session_id =
        match session_id.as_ref().map(|value| value.0.trim()).filter(|value| !value.is_empty()) {
            Some(session_id) => session_id.to_string(),
            None if goal_evaluation => String::new(),
            None => id::ascending(id::Prefix::Session, None)
                .map_err(|error| ApiError::internal(error.to_string()))?,
        };
    let should_persist_app_session_artifacts = !goal_evaluation;
    let app_session_scope = Some(session_project.id);
    let stream_message_ids = if !should_persist_app_session_artifacts {
        None
    } else if resume_history_only {
        let mut ids = preallocate_stream_turn_message_ids()?;
        ids.user_id = resume_stream_parent::<H>(
            &tenant,
            app_session_scope.as_deref().expect("persistent stream has project scope"),
            &stream_session_id,
        ).await?;
        ids.append_user = false;
        Some(ids)
    } else {
        Some(preallocate_stream_turn_message_ids()?)
    };
    let scheduler_followup = is_scheduler_followup(&stream_session_id, background_full_access);
    let count_scheduler_llm_time = !preserve_structured_prompt && background_full_access.is_some()
        && stream_session_id.starts_with(SCHEDULER_EXECUTION_SESSION_PREFIX);
    let use_persisted_history = persisted_acp_history || scheduler_followup;
    let fork_history = if use_persisted_history && fork_history.is_none() {
        Some(acp_history::load::<H>(
            &tenant, app_session_scope.as_deref().expect("persisted history project scope"),
            &root_dir, &stream_session_id,
        ).await?)
    } else {
        fork_history
    };
    let (history, query, preview, persisted_history) = match fork_history {
        Some((history, persisted)) => {
            let (query, preview) = if resume_history_only {
                (String::new(), String::new())
            } else {
                let message = if use_persisted_history {
                    acp_history::latest_user(&messages)?
                } else {
                    messages.last().filter(|msg| msg["role"] == "user").ok_or_else(|| {
                        ApiError::bad_request("fork continuation requires a new user message")
                    })?
                };
                (
                    gateway_content_to_prompt_text(&message["content"], preserve_structured_prompt),
                    gateway_content_to_title_source(&message["content"]),
                )
            };
            (history, query, preview, Some(persisted))
        }
        None => {
            let PreparedStreamHistory { history, query, preview } = prepare_stream_history(
                messages,
                resume_history_only,
                preserve_structured_prompt,
            );
            (history, query, preview, None)
        }
    };
    if should_persist_app_session_artifacts {
        let reservation_tenant = tenant.clone();
        let project_id = app_session_scope.clone().expect("persistent stream has project scope");
        let session_id = stream_session_id.clone();
        let directory = root_dir.clone();
        agent_database::run_isolated(move || {
            reserve_stream_agent_session(
                &reservation_tenant,
                &project_id,
                &session_id,
                &directory,
                H::now_ms(),
            )
        })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .map_err(|error| ApiError::bad_request(error.to_string()))?;
    }
    if !stream_session_id.is_empty() {
        H::start_fork_execution(&project_context.project.id, &stream_session_id)
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?;
    }
    if let Some(ids) = stream_message_ids.as_ref().filter(|ids| ids.append_user) {
        session_engine::child_agent::coordinator::record_followup_user_message(&stream_session_id, &ids.user_id);
    }
    let subagent_delivery = SUBAGENT_CHAT_TURN.try_with(|turn| *turn).ok().zip(stream_message_ids.as_ref()).and_then(|(turn, ids)| {
        global_stream_store().open_subagent_chat(
            tenant.clone(), stream_session_id.clone(), turn, ids.assistant_id.clone(),
        ).ok()?.producer
    });
    let scheduler_session = scheduler_followup || H::scheduler_owns_session(&stream_session_id);
    let scheduler_delivery = stream_message_ids.as_ref().filter(|_| scheduler_session).and_then(|ids| {
        global_stream_store().open_scheduler_chat(
            tenant.clone(), app_session_scope.clone()?, stream_session_id.clone(), ids.assistant_id.clone(),
        )
    });
    let mut send = send;
    if let Some(ids) = stream_message_ids.as_ref().filter(|_| scheduler_session || subagent_delivery.is_some()) {
        let started = serde_json::json!({
            "type": "chat.started",
            "message_id": ids.assistant_id,
            "parent_message_id": ids.user_id,
            "preview_id": session_engine::child_agent::coordinator::followup_preview_id(&stream_session_id, &ids.user_id),
            "query": query,
            "model": model,
            "started_ms": H::now_ms(),
        });
        let started_json = Arc::<str>::from(started.to_string());
        if let Some(delivery) = &subagent_delivery {
            delivery.publish_shared(Arc::clone(&started_json), false);
        }
        if let Some(delivery) = &scheduler_delivery {
            delivery.publish_shared(Arc::clone(&started_json), false);
        }
        if scheduler_session {
            send(StreamOutbound::Value(started), false);
        }
    }
    let send = move |payload: StreamOutbound, terminal| match payload {
        StreamOutbound::Delta { delta, json } => {
            if let Some(delivery) = &subagent_delivery {
                delivery.publish_shared(Arc::clone(&json), terminal);
            }
            if let Some(delivery) = &scheduler_delivery {
                delivery.publish_shared(Arc::clone(&json), terminal);
            }
            send(StreamOutbound::Delta { delta, json }, terminal)
        }
        StreamOutbound::Value(payload) => {
            let shared_json = if subagent_delivery.is_some() || scheduler_delivery.is_some() {
                Some(Arc::<str>::from(payload.to_string()))
            } else {
                None
            };
            if let Some(delivery) = &subagent_delivery {
                delivery.publish_shared(
                    Arc::clone(shared_json.as_ref().expect("shared json constructed")),
                    terminal,
                );
            }
            if let Some(delivery) = &scheduler_delivery {
                if let Some(error) = payload.get("error").and_then(Value::as_str) {
                    let mut scrubbed = payload.clone();
                    scrubbed["error"] =
                        Value::String(agent_util::credentials::scrub_credentials(error));
                    delivery.publish(scrubbed.to_string(), terminal);
                } else {
                    delivery.publish_shared(
                        Arc::clone(shared_json.as_ref().expect("shared json constructed")),
                        terminal,
                    );
                }
            }
            send(StreamOutbound::Value(payload), terminal)
        }
    };
    let runtime_handle = tokio::runtime::Handle::current();
    std::thread::spawn(move || {
        let _prompt_guard = prompt_guard;
        struct Sink<F> {
            send: F,
            sent_terminal: bool,
        }

        let sink = Arc::new(Mutex::new(Sink { send, sent_terminal: false }));
        let sink_for_run = Arc::clone(&sink);
        let outcome = catch_unwind(AssertUnwindSafe(move || {
            let processing_started_ms = H::now_ms();
            let mut processing_timer = runtime_time::ActiveTimer::default();
            processing_timer.start_at(web_time::Instant::now());
            let mut assistant_text = String::new();
            let mut assistant_finish_reason: Option<String> = None;
            let mut assistant_model = if direct_file_media { None } else { model.clone() };
            let patch_recorder = Arc::new(Mutex::new(LazyStreamPatchRecorder::default()));
            let _raw_commit_guard = stream_message_ids.as_ref().map(|ids| {
                raw_commit::PendingTurnGuard::new(
                    tenant.clone(),
                    app_session_scope.clone(),
                    stream_session_id.clone(),
                    ids.assistant_id.clone(),
                )
            });
            let mut current_step_index = None;
            let mut stream_message_ids = stream_message_ids;
            let mut trajectory_recorder = StreamTrajectoryRecorder::new(
                stream_message_ids.as_ref().map(|ids| ids.assistant_id.clone()).unwrap_or_default(),
            );
            let mut llm_timer = runtime_time::ActiveTimer::default();
            let mut llm_started_at_ms = None;
            let approval_reply_target = if stream_session_id.trim().is_empty() {
                "desktop".to_string()
            } else {
                stream_session_id.clone()
            };
            let publication_cancellation = abort_token.clone();
            let recorder = Arc::clone(&patch_recorder);
            let event_session = stream_session_id.clone();
            let event_root = root_dir.clone();
            let event_assistant = stream_message_ids.as_ref().map(|ids| ids.assistant_id.clone());
            let change_binding = stream_message_ids.as_ref().map(|ids| {
                let binding = session_engine::turn_history::bind_turn(
                    &tenant,
                    app_session_scope.as_deref().expect("persistent stream has project scope"),
                    &root_dir,
                    &stream_session_id,
                    &ids.user_id,
                    &ids.assistant_id,
                );
                // ACP can write outside the native tool executor.
                if preserve_structured_prompt || employee {
                    binding.incomplete();
                }
                binding
            });
            let turn = H::start_prompt(
                tenant.clone(),
                &delegated_context,
                approval_manager,
                PromptInput {
                    session: stream_session_id.clone(),
                    query: query.clone(),
                    root: root_dir.clone(),
                    model: model.clone(),
                    options: options.clone(),
                    background_acp,
                    approval_reply_target,
                    assistant_message_id: event_assistant.clone(),
                    history,
                    persisted_history,
                    persist_app_session_artifacts: should_persist_app_session_artifacts,
                    app_session_scope: app_session_scope.clone(),
                    abort_token,
                    employee: employee_prompt,
                },
                move |event| {
                    if let Some(assistant_id) = &event_assistant {
                        let mut recorder =
                            recorder.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        match event {
                            PromptEvent::StepStart { step_index, .. } => {
                                if preserve_structured_prompt {
                                    recorder.begin_step_eager(
                                        &event_session,
                                        assistant_id,
                                        &event_root,
                                        *step_index,
                                    );
                                } else {
                                    recorder.begin_step_deferred(*step_index);
                                }
                            }
                            PromptEvent::Tool(tool)
                                if tool.kind == session_port::ToolEventKind::Start =>
                            {
                                recorder.note_tool_start(
                                    &event_session,
                                    assistant_id,
                                    &event_root,
                                    &tool.name,
                                );
                            }
                            PromptEvent::PostToolRound { step_index } => recorder
                                .finish_tool_round(
                                    &event_session,
                                    assistant_id,
                                    &event_root,
                                    *step_index,
                                ),
                            PromptEvent::StepFinish { step_index, .. }
                                if preserve_structured_prompt =>
                            {
                                recorder.finish_tool_round(
                                    &event_session,
                                    assistant_id,
                                    &event_root,
                                    *step_index,
                                )
                            }
                            _ => {}
                        }
                    }
                },
            );
            let cancel = turn.cancel.clone();
            if let Some(handle) = prompt_cancel {
                *handle.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(cancel.clone());
            }
            let diff_refresh_notify = Arc::new(tokio::sync::Notify::new());
            let diff_refresh_stop = tokio_util::sync::CancellationToken::new();
            let _diff_refresh_stop_guard = diff_refresh_stop.clone().drop_guard();
            let _diff_refresh_task = change_binding.as_ref().map(|_| {
                let notify = Arc::clone(&diff_refresh_notify);
                let stop = diff_refresh_stop.clone();
                let sink_for_diff = Arc::clone(&sink_for_run);
                let tenant_for_diff = tenant.clone();
                let context_for_diff = project_context.clone();
                let session_for_diff = stream_session_id.clone();
                runtime_handle.spawn(async move {
                    const DIFF_REFRESH_DEBOUNCE: std::time::Duration =
                        std::time::Duration::from_millis(80);
                    loop {
                        tokio::select! {
                            biased;
                            () = stop.cancelled() => break,
                            () = notify.notified() => {}
                        }
                        tokio::select! {
                            biased;
                            () = stop.cancelled() => break,
                            () = tokio::time::sleep(DIFF_REFRESH_DEBOUNCE) => {}
                        }
                        let refreshed = tokio::select! {
                            biased;
                            () = stop.cancelled() => break,
                            res = H::with_tenant_scope(
                                tenant_for_diff.clone(),
                                instance::provide_context(
                                    context_for_diff.clone(),
                                    H::refresh_stream_diff_summary(&session_for_diff),
                                ),
                            ) => res,
                        };
                        match refreshed {
                            Ok(Some(summary)) => {
                                let mut sink = sink_for_diff
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                if !sink.sent_terminal {
                                    let _ = (sink.send)(
                                        StreamOutbound::Value(serde_json::json!({
                                            "type": "chat.session_updated",
                                            "session_id": session_for_diff,
                                            "session": { "id": session_for_diff, "summary": summary },
                                        })),
                                        false,
                                    );
                                }
                            }
                            Ok(None) => {}
                            Err(error) => tracing::warn!(
                                session_id = %session_for_diff,
                                %error,
                                "failed to update running session diff summary"
                            ),
                        }
                    }
                })
            });
            while let Ok(prompt_event) = turn.events.recv() {
                if employee_revoked.as_ref().is_some_and(|token| token.is_cancelled()) {
                    cancel.interrupt();
                    break;
                }
                let mut ev = processor_event_from_prompt_event(prompt_event);
                if let session_engine::processor_events::StreamEvent::LlmRawArtifact(artifact) = ev
                {
                    match raw_commit::register(&tenant, app_session_scope.as_deref(), *artifact) {
                        Ok(()) => continue,
                        Err(error) => {
                            tracing::error!(
                                target: "vw_agent",
                                session_id = %stream_session_id,
                                error = %error,
                                "failed to buffer raw LLM artifact"
                            );
                            ev = session_engine::processor_events::StreamEvent::Error(
                                "failed to buffer raw LLM artifact".to_string(),
                            );
                        }
                    }
                }
                if matches!(&ev, session_engine::processor_events::StreamEvent::KnowledgeSources(_)
                    | session_engine::processor_events::StreamEvent::KnowledgeRetrieval(_))
                    && !stream_message_ids.as_mut().is_some_and(|ids| ids.accept_knowledge(&ev))
                {
                    continue;
                }
                trajectory_recorder.transcript.record(&ev, assistant_text.len());
                trajectory_recorder.record(&ev);
                let timer_now = web_time::Instant::now();
                match &ev {
                    session_engine::processor_events::StreamEvent::StepStart { created_ms, .. } => {
                        llm_started_at_ms.get_or_insert(*created_ms);
                        llm_timer.start_at(timer_now);
                    }
                    session_engine::processor_events::StreamEvent::StepFinish { .. } => {
                        llm_timer.pause_at(timer_now);
                    }
                    _ => {}
                }
                let terminal = matches!(
                    ev,
                    session_engine::processor_events::StreamEvent::Done(_)
                        | session_engine::processor_events::StreamEvent::Error(_)
                );
                let patch_parts = if terminal {
                    processing_timer.pause_at(timer_now);
                    llm_timer.pause_at(timer_now);
                    let mut recorder =
                        patch_recorder.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    if matches!(ev, session_engine::processor_events::StreamEvent::Error(_))
                        && let Some(ids) = &stream_message_ids
                    {
                        recorder.finish_active_step(
                            &stream_session_id,
                            &ids.assistant_id,
                            &root_dir,
                        );
                    }
                    recorder.take_parts()
                } else {
                    Vec::new()
                };
                let mut summary_update = None;
                let mut failed_turn_ids = None;
                let refresh_changes = matches!(ev, session_engine::processor_events::StreamEvent::PostToolRound { .. })
                    || (preserve_structured_prompt
                        && matches!(ev, session_engine::processor_events::StreamEvent::StepFinish { .. }));
                if refresh_changes && change_binding.is_some() {
                    diff_refresh_notify.notify_one();
                }
                if terminal {
                    diff_refresh_stop.cancel();
                }
                let history_model = if direct_file_media {
                    model.as_deref()
                } else {
                    assistant_model.as_deref()
                };
                let mut payload = match ev {
                    session_engine::processor_events::StreamEvent::Delta(delta) => {
                        assistant_text.push_str(&delta);
                        let json = serialize_chat_delta_json(&delta);
                        StreamOutbound::Delta { delta, json }
                    }
                    session_engine::processor_events::StreamEvent::Done(usage) => {
                        let processing_completed_ms = H::now_ms();
                        let employee_cancelled = employee && assistant_finish_reason.as_deref() == Some("cancelled");
                        let persisted_turn = if should_persist_app_session_artifacts
                            && !employee_cancelled
                        {
                            let stream_message_ids = stream_message_ids.clone();
                            let mut patch_parts = patch_parts;
                            if let Err(error) = trajectory_recorder
                                .append_tool_parts(&stream_session_id, &mut patch_parts)
                            {
                                let mut sink = sink_for_run
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                sink.sent_terminal = (sink.send)(
                                    StreamOutbound::Value(
                                        serde_json::json!({"type": "chat.error", "error": error.to_string()}),
                                    ),
                                    true,
                                );
                                break;
                            }
                            let processing_time = trajectory_recorder.record_processing_time(message::AssistantTime {
                                created: processing_started_ms,
                                completed: Some(processing_completed_ms),
                                processing_elapsed_ms: Some(processing_timer.elapsed_ms_at(timer_now)),
                                llm_elapsed_ms: Some(llm_timer.elapsed_ms_at(timer_now)),
                            });
                            let native_text = if trajectory_recorder.tool_results.is_empty() {
                                &assistant_text
                            } else {
                                &trajectory_recorder.response_text
                            };
                            let persist = persist_stream_chat_turn_for_agent::<H>(
                                &stream_session_id,
                                &query,
                                native_text,
                                history_model,
                                &usage,
                                assistant_finish_reason.as_deref(),
                                stream_message_ids.as_ref(),
                                &patch_parts,
                                &message_agent,
                                None,
                                Some(processing_time),
                            );
                            match runtime_handle.block_on(H::with_tenant_scope(
                                tenant.clone(),
                                instance::provide_context(project_context.clone(), persist),
                            )) {
                                Ok((assistant_id, user_id, summary)) => {
                                    summary_update = summary;
                                    let ids = stream_message_ids
                                        .as_ref()
                                        .expect("persistent streams preallocate message ids");
                                    let media_submission = assistant_finish_reason.as_deref() == Some("media")
                                        && trajectory_recorder.tool_results.iter().any(|event| {
                                            event.name == tool_assembly::MEDIA_SUBMIT_TOOL_ID
                                                && event.status == session_port::ToolCallStatus::Completed
                                                && event.payload.pointer("/metadata/media_job/session_id")
                                                    .and_then(Value::as_str) == Some(stream_session_id.as_str())
                                        });
                                    let complete_response = (trajectory_recorder.final_step_has_text || media_submission)
                                        && trajectory_recorder.steps.iter().all(|step| {
                                            step.tool_timings
                                                .iter()
                                                .all(|tool| tool.finished_ms.is_some())
                                        })
                                        && H::is_successful_finish_reason(assistant_finish_reason.as_deref());
                                    let eligible = !resume_history_only
                                        && !query.trim().is_empty()
                                        && publication_cancellation
                                            .as_ref()
                                            .is_none_or(|token| !token.is_cancelled())
                                        && (publish_cron_session || complete_response);
                                    match commit_stream_session_trajectory(
                                        &tenant,
                                        app_session_scope.as_deref(),
                                        &stream_session_id,
                                        &query,
                                        &assistant_text,
                                        assistant_model.as_deref(),
                                        ids,
                                        &trajectory_recorder,
                                        processing_started_ms,
                                        processing_completed_ms,
                                        eligible.then_some(preview.as_str()),
                                    ) {
                                        Ok(first_preview) => {
                                            if !employee && !media_submission && !direct_file_media
                                                && let Some(preview) = first_preview
                                            {
                                                let title_model = if preserve_structured_prompt {
                                                    None
                                                } else {
                                                    assistant_model.clone()
                                                };
                                                H::spawn_first_response_title(
                                                    &runtime_handle,
                                                    &delegated_context,
                                                    tenant.clone(),
                                                    project_context.clone(),
                                                    stream_session_id.clone(),
                                                    preview,
                                                    title_model,
                                                );
                                            }
                                            Ok((Some(assistant_id), Some(user_id)))
                                        }
                                        Err(error) => {
                                            tracing::error!(
                                                target: "vw_agent",
                                                session_id = %stream_session_id,
                                                error = %error,
                                                "failed to commit streamed session trajectory"
                                            );
                                            Err(error.to_string())
                                        }
                                    }
                                }
                                Err(error) => {
                                    tracing::error!(
                                        target: "vw_agent",
                                        session_id = %stream_session_id,
                                        error = %error.message,
                                        "failed to persist streamed chat turn"
                                    );
                                    Err(error.message)
                                }
                            }
                        } else {
                            Ok((None, None))
                        };
                        match persisted_turn {
                            Ok((message_id, parent_message_id)) => {
                                let mut done = serde_json::json!({
                                "type": "chat.done",
                                "session_id": stream_session_id,
                                "usage": usage,
                                "message_id": message_id,
                                "parent_message_id": parent_message_id
                                });
                                if employee {
                                    done["finish_reason"] = serde_json::json!(assistant_finish_reason);
                                }
                                StreamOutbound::Value(done)
                            }
                            Err(error) => StreamOutbound::Value(
                                serde_json::json!({ "type": "chat.error", "session_id": stream_session_id, "error": error }),
                            ),
                        }
                    }
                    session_engine::processor_events::StreamEvent::Error(error) => {
                        let processing_completed_ms = H::now_ms();
                        let first_response_preview = (publish_cron_session
                            && !query.trim().is_empty()
                            && publication_cancellation.as_ref().is_none_or(|token| !token.is_cancelled()))
                            .then_some(preview.as_str());
                        if should_persist_app_session_artifacts {
                            let assistant_text = assistant_text.as_str();
                            let assistant_error = serde_json::from_str(&error).unwrap_or_else(|_| {
                                message::AssistantError::Unknown { message: error.clone() }
                            });
                            let empty_usage = ui_models::TokenUsage {
                                input_tokens: 0,
                                output_tokens: 0,
                                cached_tokens: 0,
                                reasoning_tokens: 0,
                            };
                            let persist = persist_stream_chat_turn_for_agent::<H>(
                                &stream_session_id,
                                &query,
                                assistant_text,
                                history_model,
                                &empty_usage,
                                Some("error"),
                                stream_message_ids.as_ref(),
                                &patch_parts,
                                &message_agent,
                                Some(assistant_error),
                                Some(trajectory_recorder.record_processing_time(message::AssistantTime {
                                    created: processing_started_ms,
                                    completed: Some(processing_completed_ms),
                                    processing_elapsed_ms: Some(
                                        processing_timer.elapsed_ms_at(timer_now),
                                    ),
                                    llm_elapsed_ms: Some(llm_timer.elapsed_ms_at(timer_now)),
                                })),
                            );
                            if let Ok((_, _, summary)) =
                                runtime_handle.block_on(H::with_tenant_scope(
                                    tenant.clone(),
                                    instance::provide_context(project_context.clone(), persist),
                                ))
                            {
                                summary_update = summary;
                                if let Some(ids) = stream_message_ids.as_ref() {
                                    match commit_stream_session_trajectory(
                                        &tenant,
                                        app_session_scope.as_deref(),
                                        &stream_session_id,
                                        &query,
                                        assistant_text,
                                        assistant_model.as_deref(),
                                        ids,
                                        &trajectory_recorder,
                                        processing_started_ms,
                                        processing_completed_ms,
                                        first_response_preview,
                                    ) {
                                        Ok(_) if !employee => {
                                            let event_type = if error == "cancelled" {
                                                "chat.cancelled_turn_persisted"
                                            } else {
                                                "chat.failed_turn_persisted"
                                            };
                                            failed_turn_ids = Some((event_type, ids));
                                        }
                                        Ok(_) => {}
                                        Err(persist_error) => tracing::error!(
                                            session_id = %stream_session_id,
                                            error = %persist_error,
                                            "failed to persist failed stream trajectory"
                                        ),
                                    }
                                }
                            } else {
                                tracing::error!(session_id = %stream_session_id,
                                    "failed to persist failed chat turn");
                            }
                        }
                        StreamOutbound::Value(
                            serde_json::json!({ "type": "chat.error", "session_id": stream_session_id, "error": error }),
                        )
                    }
                    other => match stream_payload_for_non_done_event(
                        other,
                        &mut assistant_text,
                        &mut assistant_finish_reason,
                        &mut assistant_model,
                        &mut current_step_index,
                        &stream_session_id,
                    ) {
                        Some(payload) => StreamOutbound::Value(payload),
                        None => continue,
                    },
                };
                if terminal
                    && count_scheduler_llm_time
                    && let Some(start) = llm_started_at_ms.and_then(|ms| i64::try_from(ms).ok())
                    && let StreamOutbound::Value(ref mut payload_value) = payload
                {
                    use session_port::chat_stream::{SCHEDULER_LLM_TIMING_FIELD, SchedulerLlmTiming};
                    payload_value[SCHEDULER_LLM_TIMING_FIELD] = serde_json::json!(SchedulerLlmTiming {
                        agent: message_agent.clone(),
                        started_at_ms: vw_api_transport::TimestampMs(start),
                        elapsed_ms: llm_timer.elapsed_ms_at(timer_now),
                    });
                }
                let mut sink =
                    sink_for_run.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                // Use the resumable event channel. Repeat the last committed revision
                // before the terminal event even if it was already sent mid-turn.
                if (refresh_changes || terminal)
                    && let Some(ids) = &stream_message_ids
                    && let Some(revision) = change_binding.as_ref().and_then(|binding| binding.committed_revision())
                {
                    let update = vw_api_session::SessionChangeUpdated {
                        session_id: stream_session_id.clone(),
                        message_id: ids.user_id.clone(),
                        revision,
                    };
                    let mut event = serde_json::json!(update);
                    event["type"] = serde_json::json!("chat.session_change_updated");
                    let _ = (sink.send)(StreamOutbound::Value(event), false);
                }
                if let Some(summary) = summary_update {
                    let _ = (sink.send)(
                        StreamOutbound::Value(serde_json::json!({
                            "type": "chat.session_updated",
                            "session_id": stream_session_id,
                            "session": { "id": stream_session_id, "summary": summary },
                        })),
                        false,
                    );
                }
                if let Some((event_type, ids)) = failed_turn_ids {
                    let _ = (sink.send)(
                        StreamOutbound::Value(serde_json::json!({
                            "type": event_type,
                            "session_id": stream_session_id,
                            "message_id": ids.assistant_id,
                            "parent_message_id": ids.user_id,
                        })),
                        false,
                    );
                }
                let accepted = (sink.send)(payload, terminal);
                if accepted && terminal {
                    sink.sent_terminal = true;
                }
                drop(sink);
                if !accepted {
                    cancel.interrupt();
                    break;
                }
                if terminal {
                    break;
                }
            }
            match turn.worker.join() {
                Ok(Ok(())) => {}
                _ => {
                    return Err("execution shutdown unconfirmed: prompt cleanup failed".to_string());
                }
            }
            if background_full_access.is_some() {
                cancel.reap_shell_processes().map_err(|error| {
                    format!(
                        "execution shutdown unconfirmed: background shell cleanup failed: {error}"
                    )
                })?;
            }
            Ok::<(), String>(())
        }));

        let mut sink = sink.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let shutdown_error = match &outcome {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error.clone()),
            Err(_) => Some("execution shutdown unconfirmed: gateway producer panicked".to_string()),
        };
        if let Some(error) = shutdown_error {
            let _ = (sink.send)(
                StreamOutbound::Value(serde_json::json!({"type": "chat.error", "error": error})),
                true,
            );
            sink.sent_terminal = true;
        }
        if !sink.sent_terminal {
            let error = match outcome {
                Ok(_) => "gateway chat stream 异常结束：未发出终态事件".to_string(),
                Err(panic) => format!(
                    "gateway chat stream 内部异常: {}",
                    panic_payload_message(panic.as_ref())
                ),
            };
            let _ = (sink.send)(
                StreamOutbound::Value(serde_json::json!({ "type": "chat.error", "error": error })),
                true,
            );
        }
    });

    Ok(())
}

pub(crate) fn panic_payload_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_string()
    }
}

pub async fn collect_gateway_chat_stream<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_gateway_chat_stream_with_observer::<H>(dir, body, |_| {}).await
}

pub async fn collect_gateway_chat_stream_with_observer<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_gateway_chat_stream_for_turn::<H>(dir, body, None, false, observe_payload).await
}

pub async fn collect_background_gateway_chat_stream<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
    acp_full_access: bool,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_gateway_chat_stream_for_turn::<H>(dir, body, Some(acp_full_access), false, observe_payload)
        .await
}

pub async fn collect_cron_gateway_chat_stream<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
    acp_full_access: bool,
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_gateway_chat_stream_for_turn::<H>(dir, body, Some(acp_full_access), true, |_| {}).await
}

pub async fn collect_scheduler_gateway_chat_stream<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
    cancellation: tokio_util::sync::CancellationToken,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_scheduler_turn::<H>(dir, body, cancellation, false, observe_payload).await
}

pub async fn collect_scheduler_plan_turn<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
    cancellation: tokio_util::sync::CancellationToken,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_scheduler_turn::<H>(dir, body, cancellation, true, observe_payload).await
}

async fn collect_scheduler_turn<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
    cancellation: tokio_util::sync::CancellationToken,
    plan_turn: bool,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    let tenant = H::current_tenant_scope();
    let task_reply = body
        .session_id
        .as_ref()
        .is_some_and(|id| id.as_ref().starts_with(TASK_REPLY_SESSION_PREFIX));
    let cancel_on_drop = cancellation.clone().drop_guard();
    let rx = H::with_tenant_instance(tenant.clone(), dir.clone(), move || {
        Box::pin(async move {
            start_gateway_chat_stream::<H>(tenant, dir, body, Some(false), Some(cancellation)).await
        })
    })
    .await?;
    let result = collect_scheduler_payloads(rx, task_reply, observe_payload).await;
    if plan_turn && result.is_ok() {
        cancel_on_drop.disarm();
    }
    result
}

pub async fn collect_scheduler_gateway_chat_stream_payloads(
    rx: UnboundedReceiver<Value>,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_scheduler_payloads(rx, false, observe_payload).await
}

pub(crate) async fn collect_scheduler_payloads(
    mut rx: UnboundedReceiver<Value>,
    task_reply: bool,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    let result =
        collect_gateway_chat_stream_payloads_borrowed(&mut rx, task_reply, observe_payload).await;
    while let Some(payload) = rx.recv().await {
        if payload
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| error.contains("execution shutdown unconfirmed"))
        {
            return Err(ApiError::internal("execution shutdown unconfirmed"));
        }
    }
    result
}

pub(crate) async fn collect_gateway_chat_stream_for_turn<H: StreamHost>(
    dir: String,
    body: GatewayChatStreamRequest,
    background_full_access: Option<bool>,
    publish_cron_session: bool,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    let tenant = H::current_tenant_scope();
    let cancellation = tokio_util::sync::CancellationToken::new();
    let _cancel_on_drop = cancellation.clone().drop_guard();
    let rx = H::with_tenant_instance(tenant.clone(), dir.clone(), move || {
        Box::pin(async move {
            let (tx, rx) = mpsc::unbounded_channel();
            start_chat_producer::<H>(
                tenant,
                dir,
                body,
                background_full_access,
                Some(cancellation),
                None,
                None,
                H::tool_context(),
                publish_cron_session,
                move |payload, _terminal| tx.send(payload.into_value()).is_ok(),
            )
            .await?;
            Ok(rx)
        })
    })
    .await?;
    collect_gateway_chat_stream_payloads(rx, observe_payload).await
}

pub async fn collect_gateway_chat_stream_payloads(
    mut rx: UnboundedReceiver<Value>,
    observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    collect_gateway_chat_stream_payloads_borrowed(&mut rx, false, observe_payload).await
}

async fn collect_gateway_chat_stream_payloads_borrowed(
    rx: &mut UnboundedReceiver<Value>,
    task_reply: bool,
    mut observe_payload: impl FnMut(&Value),
) -> Result<GatewayChatStreamCollected, ApiError> {
    let mut output = String::new();
    let mut reply_start = 0;

    while let Some(payload) = rx.recv().await {
        observe_payload(&payload);
        match payload.get("type").and_then(Value::as_str) {
            Some("chat.delta") => {
                if let Some(delta) = payload.get("delta").and_then(Value::as_str) {
                    output.push_str(delta);
                }
            }
            Some(
                "chat.step_start" | "chat.tool" | "chat.tool_calls" | "chat.post_tool_round"
                | "chat.todo_continuation",
            ) if task_reply => {
                reply_start = output.len();
            }
            Some("chat.done") => {
                if task_reply {
                    output = session_engine::child_agent::history::visible_answer_from_execution_tail(
                        &output,
                        reply_start,
                    );
                }
                let message_id =
                    payload.get("message_id").and_then(Value::as_str).map(str::to_string);
                let parent_message_id =
                    payload.get("parent_message_id").and_then(Value::as_str).map(str::to_string);
                return Ok(GatewayChatStreamCollected { output, message_id, parent_message_id });
            }
            Some("chat.error") => {
                let error = payload
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("gateway chat stream failed");
                return Err(ApiError::internal(error.to_string()));
            }
            _ => {}
        }
    }

    Err(ApiError::internal("gateway chat stream closed before completion"))
}

pub async fn chat_stream<H: StreamHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(body): Json<GatewayChatStreamRequest>,
) -> Result<impl IntoResponse, ApiError> {
    chat_stream_with_employee::<H>(Query(query), headers, Json(body), false, None).await
}

pub async fn chat_stream_with_employee<H: StreamHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(mut body): Json<GatewayChatStreamRequest>,
    local_employee_gateway: bool,
    local_media_principal: Option<[u8; 32]>,
) -> Result<impl IntoResponse, ApiError> {
    if body.options.as_ref().is_some_and(|o| o.get("collaboration").is_some()) {
        return Err(ApiError::bad_request("use /chat/collaboration/stream"));
    }
    validate_public_acp_chat_options(body.options.as_ref())?;
    if body.options.as_ref().is_some_and(|options| options.get(SCHEDULER_HANDOFF_OPTION).is_some()) {
        return Err(ApiError::bad_request("scheduler handoff options are server-owned"));
    }
    let background_full_access = (body
        .options
        .as_ref()
        .and_then(|options| options.get("acp_background"))
        .and_then(Value::as_bool)
        == Some(true))
    .then_some(false);
    let tenant = H::current_tenant_scope();
    let dir = H::resolve_directory(&query, &headers);
    #[cfg(not(target_arch = "wasm32"))]
    let dir =
        tokio::fs::canonicalize(&dir).await.map_or(dir, |path| path.to_string_lossy().into_owned());
    let request_id = stream_request_id(&headers)?;
    let after_event_id = last_event_id(&headers)?;
    let resume_after = headers.contains_key("last-event-id").then_some(after_event_id);
    if resume_after.is_some() && !headers.contains_key(STREAM_REQUEST_ID_HEADER) {
        return Err(ApiError::bad_request("Last-Event-ID requires x-vw-stream-request-id"));
    }
    let tenant_for_stream = tenant.clone();
    let sse = H::with_tenant_instance(tenant, dir.clone(), move || {
        Box::pin(async move {
            let project = instance::project()
                .ok_or_else(|| ApiError::internal("chat stream is missing project context"))?;
            let mut signature_writer = Sha256Writer::new();
            serde_json::to_writer(&mut signature_writer, &(&project.id, &dir, &body))
                .map_err(|error| ApiError::internal(format!("chat stream 请求签名失败: {error}")))?;
            let session_id = body.session_id.as_ref().map(|id| id.0.trim())
                .filter(|id| !id.is_empty()).map(str::to_owned);
            let binding = match session_id.as_deref() {
                Some(session) => H::load_binding(session).await
                    .map_err(|_| ApiError::internal("session binding unavailable"))?,
                None => None,
            };
            let employee = binding.as_ref().is_some_and(|binding| binding.is_employee())
                || body.agent.as_deref().is_some_and(|agent| agent.trim() == "acp-employee-acp");
            let authorization = if employee {
                if !local_employee_gateway {
                    return Err(ApiError { status: StatusCode::FORBIDDEN, message:
                        "Employee ACP requires the local desktop gateway".into() });
                }
                let evaluation = body.options.as_ref().and_then(|options| options.get("goal_evaluation"))
                    .and_then(Value::as_bool) == Some(true);
                if evaluation || background_full_access.is_some() {
                    return Err(ApiError::bad_request("Employee ACP requires an interactive chat session"));
                }
                let authorization = H::authorize_employee(&tenant_for_stream, &headers).await?;
                if binding.as_ref().is_some_and(|binding| {
                    !binding.employee_account_matches(&authorization.account_scope)
                }) {
                    return Err(ApiError {
                        status: StatusCode::UNAUTHORIZED,
                        message: "Employee session belongs to another SHIJU account".into(),
                    });
                }
                Some(authorization)
            } else {
                if body.options.as_ref().is_some_and(|options| options.get("employee_target").is_some()) {
                    return Err(ApiError::bad_request("employee_target requires the employee ACP backend"));
                }
                None
            };
            let goal_evaluation = body.options.as_ref().and_then(|options| {
                options.get("goal_evaluation").and_then(Value::as_bool)
            }) == Some(true);
            let session_id = match session_id {
                None if !goal_evaluation => Some(id::ascending(id::Prefix::Session, None)
                    .map_err(|error| ApiError::internal(error.to_string()))?),
                session_id => session_id,
            };
            if let Some(session_id) = &session_id {
                axum::http::HeaderValue::from_str(session_id)
                    .map_err(|_| ApiError::bad_request("invalid session id"))?;
            }
            let (tool_context, tool_principal) = H::authenticated_tool_context(
                &tenant_for_stream, session_id.as_deref(), &headers, local_media_principal,
            ).await;
            let ids = body.knowledge_dataset_ids().map_err(ApiError::bad_request)?;
            if body.options.as_ref().and_then(Value::as_object).is_some_and(|options| {
                options.keys().any(|key| key.starts_with("_vw_knowledge")
                    || (key.starts_with("knowledge_") && key != "knowledge_dataset_ids"))
            }) {
                return Err(ApiError::bad_request("knowledge context is server-only"));
            }
            let tool_context = if let Some(session) = session_id.as_deref()
                && !goal_evaluation
                && (ids.is_empty() || body.messages.last().is_some_and(|message| {
                    message["role"] == "user"
                        && !gateway_content_to_prompt_text(&message["content"], false).trim().is_empty()
                }))
                && !body.options.as_ref().is_some_and(|options| {
                    session_engine::helpers::is_acp_request(options)
                        || options.get(vw_api_media::MEDIA_WORKFLOW_OPERATION_OPTION).is_some()
                })
                && authorization.is_none()
                && background_full_access.is_none()
                && !is_scheduler_followup(session, background_full_access)
                && !H::scheduler_owns_session(session)
            {
                H::with_chat_knowledge_scope(tool_context, &tenant_for_stream, session, ids)
            } else {
                tool_context
            };
            if let Some(principal) = tool_principal {
                signature_writer.update(&principal);
            }
            let mut signature = signature_writer.finalize_hex();
            if let Some(auth) = &authorization {
                signature.push_str(&format!(":{}", auth.generation));
            }
            let mut opened = global_stream_store()
                .open_chat(
                    tenant_for_stream.clone(),
                    request_id.clone(),
                    signature,
                    resume_after,
                    session_id,
                )
                .map_err(|error| match error {
                    StreamOpenError::RequestConflict => ApiError {
                        status: StatusCode::CONFLICT,
                        message: "相同流请求标识对应了不同 chat 请求".to_string(),
                    },
                    StreamOpenError::ResumeUnavailable => ApiError {
                        status: StatusCode::GONE,
                        message: "chat replay is unavailable; read the original session before sending again".to_string(),
                    },
                })?;
            body.session_id = opened.chat_session_id.clone().map(Into::into);
            let revoked = authorization.as_ref().map(|auth| auth.revoked.clone());
            if let Some(producer) = opened.producer.take() {
                let cancellation = revoked.as_ref().map(|token| token.child_token()).unwrap_or_default();
                let cancellation_for_stop = cancellation.clone();
                let employee_stop = authorization.as_ref().map(|auth| auth.stop.clone());
                let prompt_cancel: SharedPromptCancel = Arc::new(Mutex::new(None));
                let handle_for_stop = prompt_cancel.clone();
                producer.install_cancellation(move || {
                    if let Some(stop) = &employee_stop {
                        stop.cancel();
                        return;
                    }
                    cancellation_for_stop.cancel();
                    let handle = handle_for_stop
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone();
                    if let Some(handle) = handle {
                        handle.cancel();
                    }
                });
                let delivery = revoked.clone();
                start_chat_producer::<H>(
                    tenant_for_stream,
                    dir,
                    body,
                    background_full_access,
                    Some(cancellation),
                    Some(prompt_cancel),
                    authorization,
                    tool_context,
                    false,
                    move |payload, terminal| {
                        if delivery.as_ref().is_some_and(|token| token.is_cancelled()) {
                            producer.publish_shared(
                                Arc::from(
                                    r#"{"type":"chat.error","error":"Employee account authorization changed"}"#,
                                ),
                                true,
                            );
                            return false;
                        }
                        producer.publish_shared(payload.to_shared_json(), terminal)
                    },
                )
                .await?;
            }
            let mut response = match revoked {
                Some(revoked) => sse_response_until(opened.subscription, revoked.cancelled_owned()),
                None => sse_response(opened.subscription),
            };
            response.headers_mut().insert(
                STREAM_REQUEST_ID_HEADER,
                axum::http::HeaderValue::from_str(&request_id)
                    .map_err(|_| ApiError::bad_request("invalid stream request id"))?,
            );
            if let Some(session_id) = opened.chat_session_id {
                response.headers_mut().insert(
                    "x-vw-session-id",
                    axum::http::HeaderValue::from_str(&session_id)
                        .map_err(|_| ApiError::internal("invalid replay session id"))?,
                );
            }
            Ok(response)
        })
    })
    .await?;

    Ok(sse)
}

pub async fn chat_stream_stop(
    Extension(tenant): Extension<TenantScope>,
    axum::extract::Path(request_id): axum::extract::Path<String>,
) -> Json<Value> {
    let cancelled = global_stream_store().cancel(tenant, StreamKind::Chat, &request_id);
    Json(serde_json::json!({ "cancelled": cancelled }))
}

pub fn split_stream_model_ref(model: Option<&str>) -> message::ModelRef {
    let Some(model) = model.map(str::trim).filter(|value| !value.is_empty()) else {
        return message::ModelRef { provider_id: String::new(), model_id: String::new() };
    };

    let parsed = provider::parse_model(model);
    if parsed.model_id.is_empty() {
        message::ModelRef { provider_id: String::new(), model_id: parsed.provider_id }
    } else {
        message::ModelRef { provider_id: parsed.provider_id, model_id: parsed.model_id }
    }
}

pub fn token_info_from_usage(usage: &ui_models::TokenUsage) -> message::TokenInfo {
    message::TokenInfo {
        total: Some(usage.input_tokens + usage.output_tokens + usage.cached_tokens),
        input: usage.input_tokens,
        output: usage.output_tokens,
        reasoning: usage.reasoning_tokens,
        cache: message::TokenCacheInfo { read: usage.cached_tokens, write: 0 },
    }
}

pub async fn persist_stream_chat_turn<H: StreamHost>(
    session_id: &str,
    query: &str,
    assistant_text: &str,
    model: Option<&str>,
    usage: &ui_models::TokenUsage,
    finish_reason: Option<&str>,
    preallocated_ids: Option<&StreamTurnMessageIds>,
    extra_assistant_parts: &[message::Part],
) -> Result<(String, String), ApiError> {
    persist_stream_chat_turn_for_agent::<H>(
        session_id,
        query,
        assistant_text,
        model,
        usage,
        finish_reason,
        preallocated_ids,
        extra_assistant_parts,
        "gateway",
        None,
        None,
    )
    .await
    .map(|(assistant_id, user_id, _)| (assistant_id, user_id))
}

pub async fn persist_child_agent_turn<H: StreamHost>(
    session_id: &str,
    query: &str,
    assistant_text: &str,
    agent_key: &str,
    error: Option<&str>,
) -> Result<(String, String), ApiError> {
    let usage = ui_models::TokenUsage {
        input_tokens: 0,
        output_tokens: 0,
        cached_tokens: 0,
        reasoning_tokens: 0,
    };
    let assistant_error =
        error.map(|message| message::AssistantError::Unknown { message: message.to_string() });
    persist_stream_chat_turn_for_agent::<H>(
        session_id,
        query,
        assistant_text,
        None,
        &usage,
        error.map(|_| "error"),
        None,
        &[],
        agent_key,
        assistant_error,
        None,
    )
    .await
    .map(|(assistant_id, user_id, _)| (assistant_id, user_id))
}

pub fn commit_collected_child_agent_turn<H: StreamHost>(
    session_id: &str,
    prompt: &str,
    terminal_state: ChildAgentTerminalState,
    response: &str,
    (assistant_id, user_id): (String, String),
) -> anyhow::Result<()> {
    let tenant = H::current_tenant_scope();
    let project = instance::project().ok_or_else(|| anyhow::anyhow!("child project is missing"))?;
    let mut recorder = StreamTrajectoryRecorder::new(assistant_id.clone());
    let ids = StreamTurnMessageIds::new(assistant_id, user_id);
    let now = H::now_ms();
    recorder.record_collected_terminal(terminal_state, now);
    let preview = (terminal_state == ChildAgentTerminalState::Succeeded)
        .then(|| session_engine::title::first_response_source(prompt));
    commit_stream_session_trajectory(
        &tenant,
        Some(&project.id),
        session_id,
        prompt,
        response,
        None,
        &ids,
        &recorder,
        now,
        now,
        preview.as_deref(),
    )?;
    Ok(())
}

pub(crate) async fn persist_stream_user(
    session_id: &str,
    user_id: &str,
    query: &str,
    message_agent: &str,
    model_ref: message::ModelRef,
    request_started_ms: u64,
) -> Result<(), ApiError> {
    session_engine::child_agent::coordinator::record_followup_user_message(session_id, user_id);
    let user_part_id = id::ascending(id::Prefix::Part, None)
        .map_err(|err| ApiError::internal(err.to_string()))?;
    let user_info = message::Info::User(Box::new(message::UserInfo {
        id: user_id.to_owned(),
        session_id: session_id.to_string(),
        time: message::UserTime { created: request_started_ms },
        summary: None,
        agent: message_agent.to_string(),
        model: model_ref,
        system: None,
        tools: None,
        variant: None,
    }));
    let user_part = message::Part::Text(message::TextPart {
        base: message::PartBase {
            id: user_part_id,
            session_id: session_id.to_string(),
            message_id: user_id.to_owned(),
        },
        text: query.to_string(),
        synthetic: None,
        ignored: None,
        time: Some(message::PartTime { start: request_started_ms, end: Some(request_started_ms) }),
        metadata: None,
    });
    message::update_message(&user_info).await.map_err(|err| ApiError::internal(err.to_string()))?;
    message::update_part(&user_part).await.map_err(|err| ApiError::internal(err.to_string()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn persist_stream_messages(
    now: u64,
    session_id: &str,
    query: &str,
    assistant_text: &str,
    model: Option<&str>,
    usage: &ui_models::TokenUsage,
    finish_reason: Option<&str>,
    preallocated_ids: Option<&StreamTurnMessageIds>,
    extra_assistant_parts: &[message::Part],
    message_agent: &str,
    assistant_error: Option<message::AssistantError>,
    processing_time: Option<message::AssistantTime>,
) -> Result<(String, String, tokio::sync::OwnedMutexGuard<()>), ApiError> {
    let model_ref = split_stream_model_ref(model);
    let assistant_time = processing_time.unwrap_or(message::AssistantTime {
        created: now,
        completed: Some(now),
        processing_elapsed_ms: None,
        llm_elapsed_ms: None,
    });
    let request_started_ms = assistant_time.created;

    let user_id = match preallocated_ids {
        Some(ids) => ids.user_id.clone(),
        None => id::ascending(id::Prefix::Message, None)
            .map_err(|err| ApiError::internal(err.to_string()))?,
    };
    let assistant_id = match preallocated_ids {
        Some(ids) => ids.assistant_id.clone(),
        None => id::ascending(id::Prefix::Message, None)
            .map_err(|err| ApiError::internal(err.to_string()))?,
    };
    let assistant_part_id =
        id::ascending(id::Prefix::Part, None).map_err(|err| ApiError::internal(err.to_string()))?;
    let assistant_info = message::Info::Assistant(Box::new(message::AssistantInfo {
        id: assistant_id.clone(),
        session_id: session_id.to_string(),
        time: assistant_time,
        error: assistant_error,
        parent_id: user_id.clone(),
        model_id: model_ref.model_id.clone(),
        provider_id: model_ref.provider_id.clone(),
        mode: "chat".to_string(),
        agent: message_agent.to_string(),
        path: message::PathInfo { cwd: instance::directory(), root: instance::worktree() },
        summary: None,
        cost: 0.0,
        tokens: token_info_from_usage(usage),
        variant: None,
        finish: finish_reason.map(str::to_string),
    }));
    let assistant_part = message::Part::Text(message::TextPart {
        base: message::PartBase {
            id: assistant_part_id,
            session_id: session_id.to_string(),
            message_id: assistant_id.clone(),
        },
        text: assistant_text.to_string(),
        synthetic: None,
        ignored: None,
        time: Some(message::PartTime { start: now, end: Some(now) }),
        metadata: preallocated_ids.and_then(StreamTurnMessageIds::knowledge_metadata),
    });

    let _history = message::lock_history(session_id).await;
    if preallocated_ids.is_none_or(|ids| ids.append_user) {
        persist_stream_user(session_id, &user_id, query, message_agent, model_ref, request_started_ms).await?;
    } else {
        require_stream_parent(session_id, &user_id).await?;
    }
    message::update_message(&assistant_info)
        .await
        .map_err(|err| ApiError::internal(err.to_string()))?;
    message::update_part(&assistant_part)
        .await
        .map_err(|err| ApiError::internal(err.to_string()))?;
    for part in extra_assistant_parts {
        message::update_part(part).await.map_err(|err| ApiError::internal(err.to_string()))?;
    }
    Ok((assistant_id, user_id, _history))
}

#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub async fn persist_stream_chat_turn_for_agent<H: StreamHost>(
    session_id: &str,
    query: &str,
    assistant_text: &str,
    model: Option<&str>,
    usage: &ui_models::TokenUsage,
    finish_reason: Option<&str>,
    preallocated_ids: Option<&StreamTurnMessageIds>,
    extra_assistant_parts: &[message::Part],
    message_agent: &str,
    assistant_error: Option<message::AssistantError>,
    processing_time: Option<message::AssistantTime>,
) -> Result<(String, String, Option<session_info::Summary>), ApiError> {
    let (assistant_id, user_id, _history) = persist_stream_messages(
        H::now_ms(), session_id, query, assistant_text, model, usage, finish_reason,
        preallocated_ids, extra_assistant_parts, message_agent, assistant_error, processing_time,
    ).await?;
    let summary = match H::refresh_stream_diff_summary(session_id).await {
        Ok(summary) => summary,
        Err(error) => {
            tracing::warn!(session_id, %error, "failed to persist session diff summary");
            None
        }
    };

    Ok((assistant_id, user_id, summary))
}

pub fn preallocate_stream_turn_message_ids() -> Result<StreamTurnMessageIds, ApiError> {
    let user_id = id::ascending(id::Prefix::Message, None)
        .map_err(|err| ApiError::internal(err.to_string()))?;
    let assistant_id = id::ascending(id::Prefix::Message, None)
        .map_err(|err| ApiError::internal(err.to_string()))?;
    Ok(StreamTurnMessageIds::new(assistant_id, user_id))
}

async fn resume_stream_parent<H: StreamHost>(
    tenant: &TenantScope,
    scope: &str,
    session_id: &str,
) -> Result<String, ApiError> {
    let scoped_tenant = tenant.clone();
    let scope = scope.to_owned();
    let scoped_session_id = session_id.to_owned();
    let parent = agent_database::run_isolated(move || {
        let session = session_store::ui_store::load_session_scoped_for_tenant_fallible(
            &scoped_tenant, &scoped_session_id, Some(&scope),
        )?;
        Ok::<_, anyhow::Error>(session.and_then(|session| {
            let index = session.messages.iter().rposition(|message| message.role == ui_models::ChatRole::User)?;
            session.message_ids.get(index).cloned().flatten()
        }))
    })
    .await
    .map_err(|error| ApiError::internal(error.to_string()))?
    .map_err(|error| ApiError::internal(error.to_string()))?
    .ok_or_else(|| ApiError::bad_request("session continuation requires a persisted user message"))?;
    H::with_tenant_scope(tenant.clone(), require_stream_parent(session_id, &parent)).await?;
    Ok(parent)
}

async fn require_stream_parent(session_id: &str, user_id: &str) -> Result<(), ApiError> {
    let parent = message::get(session_id, user_id)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    if matches!(parent.info, message::Info::User(user) if user.id == user_id && user.session_id == session_id) {
        return Ok(());
    }
    Err(ApiError::bad_request("session continuation requires a persisted user message"))
}

#[allow(clippy::too_many_arguments)]
pub fn commit_stream_session_trajectory(
    tenant: &TenantScope,
    scope: Option<&str>,
    session_id: &str,
    query: &str,
    assistant_text: &str,
    model: Option<&str>,
    ids: &StreamTurnMessageIds,
    recorder: &StreamTrajectoryRecorder,
    created_ms: u64,
    completed_ms: u64,
    first_response_preview: Option<&str>,
) -> anyhow::Result<Option<String>> {
    let assistant_message = ui_models::ChatMessage {
        role: ui_models::ChatRole::Assistant,
        content: assistant_text.to_string(),
        model: model.map(str::to_string),
        think_timing: Vec::new(),
        processing_timing: recorder.processing_timing.clone().or_else(|| {
            (!recorder.collected_terminal).then_some(ui_models::ProcessingTiming {
                started_ms: created_ms,
                completed_ms: Some(completed_ms),
                processing_elapsed_ms: Some(completed_ms.saturating_sub(created_ms)),
                llm_elapsed_ms: None,
            })
        }),
    };

    let finished_steps = recorder
        .steps
        .iter()
        .filter(|step| {
            step.finished_ms.is_some()
                && !(step.model.is_none()
                    && matches!(step.finish_reason.as_deref(), Some("workflow" | "media")))
        })
        .map(|step| (recorder.turn_id.clone(), step.index))
        .collect::<Vec<_>>();

    let project_id =
        scope.ok_or_else(|| anyhow::anyhow!("stream session is missing project scope"))?;

    // Fast incremental delta path for existing non-pending sessions without step/raw mutations:
    // avoids loading and rewriting the entire historical transcript.
    if finished_steps.is_empty()
        && recorder.steps.is_empty()
        && ids.append_user
        && let Some(mut info) =
            session_store::ui_store::load_agent_session_scoped_for_tenant(tenant, session_id, scope)
        && !info.is_first_response_pending()
        && let Some(meta) = session_store::ui_store::load_session_ui_meta_scoped_for_tenant(
            tenant, session_id, project_id,
        )?
        && meta.message_count > 0
    {
        let tail = session_store::ui_store::load_session_message_page_scoped_for_tenant(
            tenant,
            session_id,
            Some(project_id),
            None,
            4,
        )?;
        let already_present = tail.records.iter().any(|record| {
            record.message_id.as_deref() == Some(ids.user_id.as_str())
                || record.message_id.as_deref() == Some(ids.assistant_id.as_str())
        });
        if !already_present {
            let next_updated_ms = meta.updated_ms.max(completed_ms);
            let upserts = recorder.transcript.build_appended_records(
                u64::try_from(meta.message_count)?,
                ids,
                query,
                assistant_message.clone(),
            )?;
            let delta = ui_models::SessionMessageDelta {
                session_id: session_id.to_string(),
                expected_updated_ms: meta.updated_ms,
                updated_ms: next_updated_ms,
                upserts,
                truncate_after: None,
            };
            match session_store::ui_store::apply_session_message_delta_scoped_for_tenant(
                tenant,
                &delta,
                Some(project_id),
            ) {
                Ok(_) => {
                    info.time.updated = info.time.updated.max(next_updated_ms);
                    session_store::ui_store::update_agent_session(tenant, info, false)?
                        .ok_or_else(|| anyhow::anyhow!("failed to update stream session metadata"))?;
                    return Ok(None);
                }
                Err(error)
                    if error.downcast_ref::<session_store::SessionMessageDeltaError>().is_some_and(
                        |delta_error| {
                            matches!(
                                delta_error,
                                session_store::SessionMessageDeltaError::Conflict(_)
                                    | session_store::SessionMessageDeltaError::NotFound
                            )
                        },
                    ) => {}
                Err(error) => return Err(error),
            }
        }
    }

    let mut session =
        session_store::ui_store::load_session_scoped_for_tenant_fallible(tenant, session_id, scope)?
            .unwrap_or_else(|| ui_models::ChatSession {
                id: session_id.to_string(),
                title: String::new(),
                messages: Vec::new(),
                message_ids: Vec::new(),
                calls: Vec::new(),
                steps: Vec::new(),
                created_ms,
                updated_ms: completed_ms,
            });

    let appended = recorder.transcript.append_turn(&mut session, ids, query, assistant_message)?;
    if !appended {
        return Ok(None);
    }
    let claims = raw_commit::claim(tenant, scope, session_id, &finished_steps)?;
    if claims.expected_steps().len() != finished_steps.len() {
        anyhow::bail!(
            "stream trajectory is missing raw LLM artifacts: expected {}, found {}",
            finished_steps.len(),
            claims.expected_steps().len()
        );
    }
    for step in &recorder.steps {
        session.steps.retain(|existing| {
            !(existing.index == step.index
                && ((!recorder.collected_terminal && existing.turn_id.is_none())
                    || existing.turn_id.as_deref() == Some(recorder.turn_id.as_str())))
        });
        session.steps.push(step.clone());
    }
    session.steps.sort_by_key(|step| (step.started_ms, step.index));
    if session.created_ms == 0 {
        session.created_ms = created_ms;
    } else {
        session.created_ms = session.created_ms.min(created_ms);
    }
    session.updated_ms = session.updated_ms.max(completed_ms);

    let mut info =
        session_store::ui_store::load_agent_session_scoped_for_tenant(tenant, session_id, scope)
            .ok_or_else(|| anyhow::anyhow!("stream session reservation is missing"))?;

    if info.is_first_response_pending()
        && let Some(preview) = first_response_preview
        && (!info.is_agent_tool() || !session_engine::child_agent::run::child_agent_handoff_from_output(assistant_text).is_empty())
    {
        let task_title = if info.is_visible_task() {
            session_store::ui_store::load_visible_task_states(tenant, project_id)?
                .remove(session_id)
                .filter(|task| Some(task.parent_session_id.as_str()) == info.parent_id.as_deref())
                .and_then(|task| task.title)
        } else if info.is_agent_tool() && !preview.is_empty() {
            Some(session_engine::child_agent::run::task_summary(preview))
        } else {
            None
        };
        let published = session_store::ui_store::commit_first_response(
            tenant,
            project_id,
            session_store::FirstResponseCommit {
                snapshot: &session,
                raw_artifacts: claims.raw_artifacts(),
                expected_finished_steps: claims.expected_steps(),
                preview: Some(preview),
                task_title: task_title.as_deref(),
            },
        )?;
        if !published {
            anyhow::bail!("session changed while committing its first response");
        }
        raw_commit::acknowledge(&claims);
        return Ok((!preview.is_empty() && task_title.is_none()).then(|| preview.to_owned()));
    }

    info.time.updated = info.time.updated.max(session.updated_ms);
    let info = session_store::ui_store::update_agent_session(tenant, info, false)?
        .ok_or_else(|| anyhow::anyhow!("failed to update stream session metadata"))?;
    session.title = info.title;
    if claims.is_empty() {
        session_store::ui_store::save_session_ui_scoped_for_tenant(tenant, &session, scope, true)?;
    } else {
        session_store::ui_store::commit_session_ui_snapshot_scoped_for_tenant(
            tenant,
            &session,
            scope,
            claims.raw_artifacts(),
            claims.expected_steps(),
        )?;
    }
    raw_commit::acknowledge(&claims);
    Ok(None)
}

pub fn reserve_stream_agent_session(
    tenant: &TenantScope,
    project_id: &str,
    session_id: &str,
    directory: &str,
    created_ms: u64,
) -> anyhow::Result<()> {
    let info = stream_session_info(project_id, session_id, directory, created_ms);
    session_store::ui_store::reserve_pending_session(tenant, &info)?;
    Ok(())
}

pub(crate) fn stream_session_info(
    project_id: &str,
    session_id: &str,
    directory: &str,
    created_ms: u64,
) -> session_info::Info {
    session_info::Info {
        id: session_id.to_string(),
        slug: session_text::create_slug(),
        project_id: project_id.to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: String::new(),
        version: agent_installation::version(),
        time: session_info::TimeInfo {
            created: created_ms,
            updated: created_ms,
            compacting: None,
            archived: None,
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}
