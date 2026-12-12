use vw_api_transport::ProjectScope;
use serde::{Deserialize, Serialize};

mod model;
pub use model::*;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExternalSessionId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionProvider {
    Claude,
    Codex,
    Opencode,
    Hermes,
    Pi,
    Gemini,
    Openclaw,
    Grokbuild,
    Kimi,
    Omp,
    Mcode,
    Dsh,
    Agy,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SessionSource {
    File { relative_path: String },
    Sqlite { database: String, record_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternalSessionIdentity {
    pub scope: ProjectScope,
    pub target_host: String,
    pub instance_id: String,
    pub provider: SessionProvider,
    pub session_id: ExternalSessionId,
    pub source: SessionSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCapabilities {
    pub read: bool,
    pub delete: bool,
    pub resume: bool,
    pub export_markdown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMeta {
    pub identity: ExternalSessionIdentity,
    pub capabilities: SessionCapabilities,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub project_dir: Option<String>,
    pub created_at: Option<i64>,
    pub last_active_at: Option<i64>,
    pub source_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalSessionErrorCode {
    InvalidInput,
    NotFound,
    Unsupported,
    Forbidden,
    Conflict,
    CursorExpired,
    SourceChanged,
    StorageUnavailable,
    HostUnreachable,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalSessionError {
    pub code: ExternalSessionErrorCode,
    pub message: String,
    pub correlation_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteSessionRequest {
    pub identity: ExternalSessionIdentity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum DeleteSessionResult {
    Deleted,
    AlreadyAbsent,
    Failed { error: ExternalSessionError },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSessionOutcome {
    pub identity: ExternalSessionIdentity,
    pub result: DeleteSessionResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionCatalogQuery {
    pub project_id: vw_api_transport::ProjectId,
    pub target_host_id: String,
    pub provider: Option<SessionProvider>,
    pub instance_id: Option<String>,
    pub project_dir: Option<String>,
    #[serde(default)]
    pub search: String,
    pub page_size: usize,
    pub cursor: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCatalogPage {
    pub sessions: Vec<SessionMeta>,
    pub total: usize,
    pub next_cursor: Option<String>,
    pub groups: Vec<SessionCatalogGroup>,
    pub truncated: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCatalogGroup {
    pub provider: SessionProvider,
    pub instance_id: String,
    pub project_dir: Option<String>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionMessagesRequest {
    pub identity: ExternalSessionIdentity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMessagesResponse {
    pub session: SessionMeta,
    pub messages: Vec<SessionMessage>,
    pub turns: Vec<TurnIndex>,
    pub cached: bool,
    pub payload_bytes: usize,
    pub max_payload_bytes: usize,
    pub max_messages: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionStreamRequest {
    pub identity: ExternalSessionIdentity,
    pub read_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStreamFrame {
    pub read_id: String,
    pub sequence: usize,
    pub chunk: TranscriptChunk,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionContentRequest {
    pub identity: ExternalSessionIdentity,
    pub content_ref: ContentRef,
    pub offset: Option<u32>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionContentResponse {
    pub text: String,
    pub total_len: u32,
    pub truncated: bool,
    pub next_offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionImageRequest {
    pub identity: ExternalSessionIdentity,
    pub image: ImageRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionImageResponse {
    pub bytes: Vec<u8>,
    pub media_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionTerminal { Terminal, Iterm2, Ghostty, Kitty, Wezterm, Kaku, Otty, Alacritty, Warp, Custom }
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionResumeRequest {
    pub identity: ExternalSessionIdentity,
    pub terminal: SessionTerminal,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionResumeResponse { pub completed: bool }

mod maintenance;
pub use maintenance::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCompressionState {
    pub enabled: bool,
    pub active_bytes: u64,
    pub archived_bytes: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionCompressionUpdate {
    pub target: HistoryMaintenanceTarget,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionMarkdownRequest {
    pub identity: ExternalSessionIdentity,
    pub turn_key: Option<String>,
    #[serde(default)]
    pub include_thinking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMarkdownResponse {
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionResumeCommandResponse { pub command: String }
