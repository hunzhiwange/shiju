use serde::{Deserialize, Serialize};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_chat_identity::ReasoningEffortDto;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerTaskCreationDraftRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_native_selection: Option<crate::AcpNativeSelection>,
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
    #[serde(default, skip_serializing_if = "AgentSchedulerTaskCreationReferences::is_empty")]
    pub references: AgentSchedulerTaskCreationReferences,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerTaskCreationReferences {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skill_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_tool_ids: Vec<String>,
}

impl AgentSchedulerTaskCreationReferences {
    pub fn is_empty(&self) -> bool {
        self.tool_ids.is_empty() && self.skill_ids.is_empty() && self.mcp_tool_ids.is_empty()
    }
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSchedulerTaskCreationTreeRequest {
    pub project_id: vw_api_transport::ProjectId,
    pub request_id: String,
    pub draft: AgentSchedulerTaskCreationDraft,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_no: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub label_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_version_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub release_ids: Vec<String>,
    #[serde(default)]
    pub details: crate::AgentSchedulerTaskBoardCreateDetailsDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSchedulerTaskCreationTreeResponse {
    pub root_task_id: String,
    pub tasks: Vec<crate::AgentTaskDto>,
}

impl AgentSchedulerTaskCreationDraftRequest {
    pub fn validate_native_selection(&self) -> Result<(), &'static str> {
        crate::tasks::validate_native_selection(
            self.acp_native_selection.as_ref(),
            Some(self.model_source),
            self.model.is_some() || self.reasoning_effort.is_some(),
        )
    }
}
