use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use snapshot_types as snapshot;

fn deserialize_cost<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    value
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(|| serde::de::Error::custom("expected finite numeric cost"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiffSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default)]
    pub diffs: Vec<snapshot::FileDiff>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRef {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathInfo {
    pub cwd: String,
    pub root: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenCacheInfo {
    pub read: i64,
    pub write: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<i64>,
    pub input: i64,
    pub output: i64,
    pub reasoning: i64,
    pub cache: TokenCacheInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "name")]
pub enum AssistantError {
    ProviderAuthError {
        provider_id: String,
        message: String,
    },
    MessageOutputLengthError,
    MessageAbortedError {
        message: String,
    },
    ContextOverflowError {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        response_body: Option<String>,
    },
    APIError {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        status_code: Option<i64>,
        is_retryable: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        response_headers: Option<Box<std::collections::HashMap<String, String>>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        response_body: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        metadata: Option<Box<std::collections::HashMap<String, String>>>,
    },
    Unknown {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserTime {
    pub created: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssistantTime {
    pub created: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processing_elapsed_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llm_elapsed_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssistantInfo {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub time: AssistantTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AssistantError>,
    #[serde(rename = "parentID")]
    pub parent_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub mode: String,
    pub agent: String,
    pub path: PathInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<bool>,
    #[serde(deserialize_with = "deserialize_cost")]
    pub cost: f64,
    pub tokens: TokenInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub time: UserTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<FileDiffSummary>,
    pub agent: String,
    pub model: ModelRef,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<std::collections::HashMap<String, bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum Info {
    User(Box<UserInfo>),
    Assistant(Box<AssistantInfo>),
}

impl Info {
    pub fn id(&self) -> &str {
        match self {
            Info::User(u) => &u.id,
            Info::Assistant(a) => &a.id,
        }
    }

    pub fn set_id(&mut self, id: &str) {
        match self {
            Info::User(u) => u.id = id.to_string(),
            Info::Assistant(a) => a.id = id.to_string(),
        }
    }

    pub fn set_session_id(&mut self, session_id: &str) {
        match self {
            Info::User(u) => u.session_id = session_id.to_string(),
            Info::Assistant(a) => a.session_id = session_id.to_string(),
        }
    }

    pub fn set_parent_id(&mut self, parent_id: &str) {
        if let Info::Assistant(a) = self {
            a.parent_id = parent_id.to_string();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartBase {
    pub id: String,
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartTime {
    pub start: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synthetic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignored: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<PartTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReasoningPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: PartTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub hash: String,
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additions: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletions: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSourceText {
    pub value: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSourceBase {
    pub text: FileSourceText,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSource {
    #[serde(flatten)]
    pub base: FileSourceBase,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspPosition {
    pub line: i64,
    pub character: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspRange {
    pub start: LspPosition,
    pub end: LspPosition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolSource {
    #[serde(flatten)]
    pub base: FileSourceBase,
    pub path: String,
    pub range: LspRange,
    pub name: String,
    pub kind: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceSource {
    #[serde(flatten)]
    pub base: FileSourceBase,
    #[serde(rename = "clientName")]
    pub client_name: String,
    pub uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum FilePartSource {
    File(FileSource),
    Symbol(SymbolSource),
    Resource(ResourceSource),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilePart {
    #[serde(flatten)]
    pub base: PartBase,
    pub mime: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<FilePartSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<FileSourceText>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub auto: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtaskModel {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtaskPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub prompt: String,
    pub description: String,
    pub agent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<SubtaskModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryTime {
    pub created: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub attempt: i64,
    pub error: AssistantError,
    pub time: RetryTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepStartPart {
    #[serde(flatten)]
    pub base: PartBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepFinishPart {
    #[serde(flatten)]
    pub base: PartBase,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    #[serde(deserialize_with = "deserialize_cost")]
    pub cost: f64,
    pub tokens: TokenInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStatePending {
    pub input: Map<String, Value>,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStateRunning {
    pub input: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: PartTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolAttachment {
    pub mime: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStateCompletedTime {
    pub start: u64,
    pub end: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compacted: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStateCompleted {
    pub input: Map<String, Value>,
    pub output: String,
    pub title: String,
    pub metadata: Map<String, Value>,
    pub time: ToolStateCompletedTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<ToolAttachment>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStateError {
    pub input: Map<String, Value>,
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    pub time: PartTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum ToolState {
    Pending(ToolStatePending),
    Running(ToolStateRunning),
    Completed(ToolStateCompleted),
    Error(ToolStateError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolPart {
    #[serde(flatten)]
    pub base: PartBase,
    #[serde(rename = "callID")]
    pub call_id: String,
    pub tool: String,
    pub state: ToolState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Part {
    #[serde(rename = "text")]
    Text(TextPart),
    #[serde(rename = "subtask")]
    Subtask(SubtaskPart),
    #[serde(rename = "reasoning")]
    Reasoning(ReasoningPart),
    #[serde(rename = "file")]
    File(FilePart),
    #[serde(rename = "tool")]
    Tool(ToolPart),
    #[serde(rename = "step-start")]
    StepStart(StepStartPart),
    #[serde(rename = "step-finish")]
    StepFinish(StepFinishPart),
    #[serde(rename = "snapshot")]
    Snapshot(SnapshotPart),
    #[serde(rename = "patch")]
    Patch(PatchPart),
    #[serde(rename = "agent")]
    Agent(AgentPart),
    #[serde(rename = "retry")]
    Retry(RetryPart),
    #[serde(rename = "compaction")]
    Compaction(CompactionPart),
}

impl Part {
    pub fn id(&self) -> &str {
        match self {
            Part::Text(p) => &p.base.id,
            Part::Subtask(p) => &p.base.id,
            Part::Reasoning(p) => &p.base.id,
            Part::File(p) => &p.base.id,
            Part::Tool(p) => &p.base.id,
            Part::StepStart(p) => &p.base.id,
            Part::StepFinish(p) => &p.base.id,
            Part::Snapshot(p) => &p.base.id,
            Part::Patch(p) => &p.base.id,
            Part::Agent(p) => &p.base.id,
            Part::Retry(p) => &p.base.id,
            Part::Compaction(p) => &p.base.id,
        }
    }

    pub fn session_id(&self) -> &str {
        match self {
            Part::Text(p) => &p.base.session_id,
            Part::Subtask(p) => &p.base.session_id,
            Part::Reasoning(p) => &p.base.session_id,
            Part::File(p) => &p.base.session_id,
            Part::Tool(p) => &p.base.session_id,
            Part::StepStart(p) => &p.base.session_id,
            Part::StepFinish(p) => &p.base.session_id,
            Part::Snapshot(p) => &p.base.session_id,
            Part::Patch(p) => &p.base.session_id,
            Part::Agent(p) => &p.base.session_id,
            Part::Retry(p) => &p.base.session_id,
            Part::Compaction(p) => &p.base.session_id,
        }
    }

    pub fn message_id(&self) -> &str {
        match self {
            Part::Text(p) => &p.base.message_id,
            Part::Subtask(p) => &p.base.message_id,
            Part::Reasoning(p) => &p.base.message_id,
            Part::File(p) => &p.base.message_id,
            Part::Tool(p) => &p.base.message_id,
            Part::StepStart(p) => &p.base.message_id,
            Part::StepFinish(p) => &p.base.message_id,
            Part::Snapshot(p) => &p.base.message_id,
            Part::Patch(p) => &p.base.message_id,
            Part::Agent(p) => &p.base.message_id,
            Part::Retry(p) => &p.base.message_id,
            Part::Compaction(p) => &p.base.message_id,
        }
    }

    pub fn set_id(&mut self, id: &str) {
        let id = id.to_string();
        match self {
            Part::Text(p) => p.base.id = id,
            Part::Subtask(p) => p.base.id = id,
            Part::Reasoning(p) => p.base.id = id,
            Part::File(p) => p.base.id = id,
            Part::Tool(p) => p.base.id = id,
            Part::StepStart(p) => p.base.id = id,
            Part::StepFinish(p) => p.base.id = id,
            Part::Snapshot(p) => p.base.id = id,
            Part::Patch(p) => p.base.id = id,
            Part::Agent(p) => p.base.id = id,
            Part::Retry(p) => p.base.id = id,
            Part::Compaction(p) => p.base.id = id,
        }
    }

    pub fn set_session_id(&mut self, session_id: &str) {
        let session_id = session_id.to_string();
        match self {
            Part::Text(p) => p.base.session_id = session_id,
            Part::Subtask(p) => p.base.session_id = session_id,
            Part::Reasoning(p) => p.base.session_id = session_id,
            Part::File(p) => p.base.session_id = session_id,
            Part::Tool(p) => p.base.session_id = session_id,
            Part::StepStart(p) => p.base.session_id = session_id,
            Part::StepFinish(p) => p.base.session_id = session_id,
            Part::Snapshot(p) => p.base.session_id = session_id,
            Part::Patch(p) => p.base.session_id = session_id,
            Part::Agent(p) => p.base.session_id = session_id,
            Part::Retry(p) => p.base.session_id = session_id,
            Part::Compaction(p) => p.base.session_id = session_id,
        }
    }

    pub fn set_message_id(&mut self, message_id: &str) {
        let message_id = message_id.to_string();
        match self {
            Part::Text(p) => p.base.message_id = message_id,
            Part::Subtask(p) => p.base.message_id = message_id,
            Part::Reasoning(p) => p.base.message_id = message_id,
            Part::File(p) => p.base.message_id = message_id,
            Part::Tool(p) => p.base.message_id = message_id,
            Part::StepStart(p) => p.base.message_id = message_id,
            Part::StepFinish(p) => p.base.message_id = message_id,
            Part::Snapshot(p) => p.base.message_id = message_id,
            Part::Patch(p) => p.base.message_id = message_id,
            Part::Agent(p) => p.base.message_id = message_id,
            Part::Retry(p) => p.base.message_id = message_id,
            Part::Compaction(p) => p.base.message_id = message_id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WithParts {
    pub info: Info,
    pub parts: Vec<Part>,
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
