use super::references::{AiReferenceAction, AiReferenceCatalog, AiReferences};
use desktop_chat_input::input_panel::execution_model_picker as models;
use desktop_chat_input::input_panel::panel::{AgentPicker, AgentPickerAction};
use desktop_settings_providers::state::ProviderModelsSummary;
use iced::widget::text_editor;
use vw_api_acp_model::acp_model_source::AcpModelSourceCapability;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskCreationDraft, AgentSchedulerTaskCreationDraftRequest,
};

#[cfg(test)]
#[path = "ai_native_tests.rs"]
mod ai_native_tests;

pub const MODEL_PICKER_ID: &str = "task-create-draft-model";
pub const AGENT_PICKER_ID: &str = "task-create-draft-agent";
pub const PREVIEW_TITLE_ID: &str = "task-create-preview-title";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiAgent {
    pub id: String,
    pub label: String,
}

impl std::fmt::Display for AiAgent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label)
    }
}

#[derive(Debug, Clone)]
pub struct AiDirectory {
    pub agents: Vec<AiAgent>,
    pub selected: AiAgent,
    pub default_model: Option<String>,
    pub acp_backend: Option<String>,
    pub acp_sources: Option<Vec<AcpModelSourceCapability>>,
    pub models: Option<Vec<ProviderModelsSummary>>,
}

impl AiDirectory {
    pub fn model_context(&self) -> models::Context<'_> {
        let agent = match &self.acp_backend {
            Some(backend) => models::Agent::Acp { backend, sources: self.acp_sources.as_deref() },
            None => models::Agent::ShiJu { default_model: self.default_model.as_deref() },
        };
        models::Context {
            agent,
            catalog: self
                .models
                .as_deref()
                .map_or(models::Catalog::Unavailable, models::Catalog::Ready),
        }
    }
}

#[derive(Default)]
pub struct AiState {
    pub directory_request: Option<u64>,
    pub selected_agent: Option<String>,
    pub directory: Option<AiDirectory>,
    pub model: models::Picker,
    pub native_scope: Option<models::NativeScope>,
    pub agent_picker: AgentPicker,
    pub references: AiReferences,
    pub use_plan_skill: bool,
    pub generation: Option<(u64, iced::task::Handle)>,
    pub preview: Option<AiPreview>,
}

impl AiState {
    pub fn can_generate(&self, title: &str, description: &str) -> bool {
        self.directory.as_ref().is_some_and(|directory| {
            !self.model.open
                && !self.agent_picker.open
                && self.references.picker.is_none()
                && self.generation.is_none()
                && self.directory_request.is_none()
                && self.preview.is_none()
                && self.model.can_submit(directory.model_context())
                && (!title.trim().is_empty() || !description.trim().is_empty())
        })
    }

    pub fn draft_request(
        &self,
        title: &str,
        description: &str,
    ) -> Option<AgentSchedulerTaskCreationDraftRequest> {
        let directory = self.directory.as_ref()?;
        if !self.can_generate(title, description) {
            return None;
        }
        let parts = [title.trim(), description.trim()];
        let text =
            parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n");
        Some(AgentSchedulerTaskCreationDraftRequest {
            acp_native_selection: self.model.acp_native_selection().cloned(),
            text,
            agent_id: directory.selected.id.clone(),
            model_source: self.model.model.as_ref().map(|model| model.source).unwrap_or_default(),
            model: self.model.model.as_ref().and_then(|model| model.model.clone()),
            reasoning_effort: self.model.reasoning_effort,
            use_plan_skill: self.use_plan_skill,
            references: self.references.selection.clone(),
        })
    }
}

pub struct AiPreview {
    pub title: String,
    pub description: text_editor::Content,
    pub phase: Option<u16>,
    pub children: Vec<Self>,
}

impl From<AgentSchedulerTaskCreationDraft> for AiPreview {
    fn from(draft: AgentSchedulerTaskCreationDraft) -> Self {
        Self {
            title: draft.title,
            description: text_editor::Content::with_text(&draft.description),
            phase: draft.subtask_phase,
            children: draft.children.into_iter().map(Self::from).collect(),
        }
    }
}

impl AiPreview {
    pub fn node_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        path.iter().try_fold(self, |node, &index| node.children.get_mut(index))
    }

    pub fn can_confirm(&self) -> bool {
        !self.title.trim().is_empty()
            && self.description.lines().any(|line| !line.text.trim().is_empty())
            && self.children.iter().all(Self::can_confirm)
    }

    pub fn edited(&self) -> AgentSchedulerTaskCreationDraft {
        AgentSchedulerTaskCreationDraft {
            title: self.title.trim().to_owned(),
            description: self.description.text().trim().to_owned(),
            subtask_phase: self.phase,
            children: self.children.iter().map(Self::edited).collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum AiEvent {
    UseAgent(bool),
    PickAgent(String),
    AgentPicker(AgentPickerAction),
    ReloadDirectory,
    DirectoryLoaded { generation: u64, result: Result<(AiDirectory, AiReferenceCatalog), String> },
    Model(models::Action),
    NativeLoaded(Box<models::NativeReply>),
    Reference(AiReferenceAction),
    UsePlanSkill(bool),
    Generate,
    Confirm,
    CancelDraft,
    DraftGenerated { generation: u64, result: Result<AgentSchedulerTaskCreationDraft, String> },
    EditTitle(Vec<usize>, String),
    EditDescription(Vec<usize>, text_editor::Action),
}
