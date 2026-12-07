use serde::{Deserialize, Serialize};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_chat_identity::ReasoningEffortDto;

/// Inputs for an isolated task preview scoped to the project in the route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerTaskCreationDraftRequest {
    pub text: String,
    pub agent_id: String,
    #[serde(default)]
    pub model_source: AcpModelSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffortDto>,
    #[serde(default)]
    pub use_plan_skill: bool,
}

/// Editable preview. The root has no phase; a child phase orders work under its parent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerTaskCreationDraft {
    pub title: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtask_phase: Option<u16>,
    #[serde(default)]
    pub children: Vec<Self>,
}
