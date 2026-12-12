use vw_api_app_identity::AppId;
use vw_api_transport::{ModelId, ProjectId, ProjectScope, ProviderId, TaskId};
use vw_api_mcp_management::{McpCatalogScope, McpConnectionCheckItem, McpRecordId, McpTransport};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticScopeQuery {
    #[serde(default = "vw_api_transport::local_project_id")]
    pub project_id: ProjectId,
    #[serde(default = "vw_api_transport::local_host_id")]
    pub target_host_id: String,
    pub app_id: AppId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DiagnosticStartRequest {
    Reachability {
        provider_id: ProviderId,
    },
    Speed {
        provider_id: ProviderId,
        endpoint_ids: Vec<DiagnosticEndpointId>,
    },
    Model {
        provider_id: ProviderId,
        model_id: ModelId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol: Option<DiagnosticModelProtocol>,
    },
    Streaming {
        provider_id: ProviderId,
        model_id: ModelId,
    },
    Mcp {
        server_ids: Vec<McpRecordId>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticModelProtocol {
    Chat,
    Messages,
    Responses,
    Gemini,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticProbeKind {
    Reachability,
    Speed,
    Model,
    Streaming,
    Mcp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticJobIdentity {
    pub task_id: TaskId,
    pub correlation_id: String,
    pub scope: DiagnosticScope,
    pub kind: DiagnosticProbeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticScope {
    pub project: ProjectScope,
    pub target_host_id: String,
    pub app_id: AppId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticJobSnapshot {
    pub job: DiagnosticJobIdentity,
    pub state: DiagnosticJobState,
    pub progress: DiagnosticProgress,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub results: Option<Vec<DiagnosticResult>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum DiagnosticJobState {
    Queued {},
    Running {},
    Cancelling {},
    Succeeded {},
    Failed {
        error: DiagnosticFailure,
    },
    Cancelled {},
    Interrupted {},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticProgress {
    pub completed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DiagnosticResult {
    Reachability {
        provider_id: ProviderId,
        report: DiagnosticReport<ReachabilityEvidence>,
    },
    Speed {
        endpoint_id: DiagnosticEndpointId,
        report: DiagnosticReport<SpeedEvidence>,
    },
    Model {
        provider_id: ProviderId,
        model_id: ModelId,
        may_incur_cost: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attempt: Option<ModelProtocolAttempt>,
        report: DiagnosticReport<ModelEvidence>,
    },
    Streaming {
        provider_id: ProviderId,
        model_id: ModelId,
        may_incur_cost: bool,
        report: DiagnosticReport<StreamingEvidence>,
    },
    Mcp {
        server_id: McpRecordId,
        report: DiagnosticReport<McpHandshakeEvidence>,
    },
    McpToolDetails {
        details: vw_api_mcp_management::McpToolDetails,
    },
    McpConnectionCheck {
        scope: McpCatalogScope,
        generation: u64,
        item: McpConnectionCheckItem,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticReport<E> {
    pub source: DiagnosticEvidenceSource,
    pub timings: Vec<DiagnosticTiming>,
    pub outcome: DiagnosticOutcome<E>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticEvidenceSource {
    RealService,
    ControlledFixture,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DiagnosticOutcome<E> {
    Succeeded {
        evidence: E,
    },
    Failed {
        error: DiagnosticFailure,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        http_status: Option<u16>,
    },
    Cancelled {},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReachabilityEvidence {
    pub http_status: u16,
    pub slow: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpeedEvidence {
    pub http_status: u16,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelEvidence {
    pub http_status: u16,
    pub actual_model_id: ModelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<ModelProtocolEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelProtocolAttempt {
    pub source_protocol: DiagnosticModelProtocol,
    pub upstream_protocol: DiagnosticModelProtocol,
    pub started_at: vw_api_transport::TimestampMs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_fingerprint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelProtocolEvidence {
    pub source_protocol: DiagnosticModelProtocol,
    pub upstream_protocol: DiagnosticModelProtocol,
    pub endpoint_fingerprint: String,
    pub checked_at: vw_api_transport::TimestampMs,
    pub verified_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StreamingEvidence {
    pub http_status: u16,
    pub actual_model_id: ModelId,
    pub first_event_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_event_gap_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct McpHandshakeEvidence {
    pub transport: McpTransport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticTiming {
    pub phase: DiagnosticPhase,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticPhase {
    Connect,
    Warmup,
    ResponseHeaders,
    ModelResponse,
    FirstEvent,
    Stream,
    Handshake,
    Cleanup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticFailure {
    pub phase: DiagnosticPhase,
    pub code: DiagnosticFailureCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticFailureCode {
    Timeout,
    Transport,
    Unauthorized,
    RateLimited,
    Unsupported,
    UnexpectedHttpStatus,
    InvalidResponse,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticEndpointCandidatesQuery {
    pub provider_id: ProviderId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draft_urls: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset_name: Option<String>,
}

impl fmt::Debug for DiagnosticEndpointCandidatesQuery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiagnosticEndpointCandidatesQuery")
            .field("provider_id", &self.provider_id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DiagnosticEndpointId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticEndpointCandidatesResponse {
    pub candidates: Vec<DiagnosticEndpointCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiagnosticEndpointCandidate {
    pub id: DiagnosticEndpointId,
    pub display_url: String,
    pub sources: Vec<DiagnosticEndpointSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticEndpointSource {
    Draft,
    SavedConfig,
    Preset,
    Custom,
}
