use iced::widget::text_editor;
use desktop_chat_input::input_panel::execution_model_picker as models;
use desktop_settings_providers::state::ProviderModelsSummary;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpSessionModelSelection,
};
use vw_api_chat_identity::ReasoningEffortDto;
use super::{CronFrequency, CronHistoryState, CronScheduleDraft};

pub fn model_picker_id(editing: bool) -> &'static str {
    if editing { "cron-edit-model" } else { "cron-add-model" }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[derive(Default)]
pub enum CronSettingsTab {
    #[default]
    Jobs,
    History,
    Employee,
    Config,
    Scheduler,
    Add,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[derive(Default)]
pub enum CronAddJobType {
    Shell,
    #[default]
    Agent,
}

impl CronAddJobType {
    pub fn as_api_value(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::Agent => "agent",
        }
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[derive(Default)]
pub enum CronAddScheduleKind {
    #[default]
    Cron,
    At,
    Every,
}

impl CronAddScheduleKind {
    pub fn as_api_value(self) -> &'static str {
        match self {
            Self::Cron => "cron",
            Self::At => "at",
            Self::Every => "every",
        }
    }
}


#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CronEditorTab {
    #[default]
    Basic,
    Advanced,
    Delivery,
    Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CronEditorReference {
    Agent,
    Tool,
    Skill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CronEditorPicker {
    Model,
    Agent,
    Tools,
    Skills,
    References(Option<CronEditorReference>),
    Project,
    Permission,
    Repeat { keyboard_index: Option<usize> },
    Validity(super::ValidityPicker),
}

impl CronEditorPicker {
    pub(crate) fn reference(self) -> Option<CronEditorReference> {
        match self {
            Self::Agent => Some(CronEditorReference::Agent),
            Self::Tools => Some(CronEditorReference::Tool),
            Self::Skills => Some(CronEditorReference::Skill),
            Self::References(reference) => reference,
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum CronEditorPickerAction {
    Open(CronEditorPicker),
    ToggleRepeat,
    Close,
    Search(String),
    ProjectSelected(String),
    BrowseProject,
    PermissionSelected(bool),
    Model(models::Action),
    NativeLoaded(Box<models::NativeReply>),
    AgentSelected { id: String, backend: Option<String> },
    ToggleTool(String),
    ResetTools,
    ClearReferences,
    RepeatSelected(super::CronScheduleRule),
    RepeatFocused(usize),
    Validity(super::ValidityAction),
}

#[derive(Debug, Clone)]
pub struct CronJobDraft {
    pub schedule_draft: Option<CronScheduleDraft>,
    pub schedule_revision: u64,
    pub schedule_error: Option<String>,
    pub preview_loading: bool,
    pub preview: Option<Result<gateway_cron::CronPreviewResponse, String>>,
    pub submitting: bool,
    pub name: String,
    pub job_type: CronAddJobType,
    pub schedule_kind: CronAddScheduleKind,
    pub schedule: String,
    pub frequency: CronFrequency,
    pub at: String,
    pub every_ms: String,
    pub command: String,
    pub command_editor: text_editor::Content,
    pub prompt: String,
    pub skills: Vec<String>,
    pub tool_ids: Option<Vec<String>>,
    pub acp_model_source: Option<AcpModelSource>,
    pub acp_native_selection: Option<gateway_cron::AcpNativeSelection>,
    pub model_picker: models::Picker,
    pub editor_tab: CronEditorTab,
    pub editor_picker: Option<CronEditorPicker>,
    pub editor_picker_query: String,
    pub prompt_editor: text_editor::Content,
    pub session_target: String,
    pub agent: String,
    pub acp_agent: String,
    pub project_path: String,
    pub model_provider: String,
    pub model: String,
    pub reasoning_effort: Option<ReasoningEffortDto>,
    pub wake: bool,
    pub fallbacks: String,
    pub full_access: bool,
    pub full_access_confirmation: bool,
    pub delivery_enabled: bool,
    pub delivery_via_wecom: bool,
    pub delivery_wecom_instance: Option<String>,
    pub delivery_webhook_configured: bool,
    pub delivery_webhook: gateway_cron::CronWebhookInput,
    pub delivery_best_effort: bool,
    pub delete_after_run: bool,
}

impl Default for CronJobDraft {
    fn default() -> Self {
        Self {
            schedule_draft: None,
            schedule_revision: 0,
            schedule_error: None,
            preview_loading: false,
            preview: None,
            submitting: false,
            name: String::new(),
            job_type: CronAddJobType::default(),
            schedule_kind: CronAddScheduleKind::default(),
            schedule: CronFrequency::Daily.default_expression().to_string(),
            frequency: CronFrequency::Daily,
            at: String::new(),
            every_ms: String::new(),
            command: String::new(),
            command_editor: text_editor::Content::new(),
            prompt: String::new(),
            skills: Vec::new(),
            tool_ids: None,
            acp_model_source: None,
            acp_native_selection: None,
            model_picker: models::Picker::default(),
            editor_tab: CronEditorTab::Basic,
            editor_picker: None,
            editor_picker_query: String::new(),
            prompt_editor: text_editor::Content::new(),
            session_target: "isolated".to_string(),
            agent: "main".to_string(),
            acp_agent: String::new(),
            project_path: String::new(),
            model_provider: String::new(),
            model: String::new(),
            reasoning_effort: None,
            wake: false,
            fallbacks: String::new(),
            full_access: false,
            full_access_confirmation: false,
            delivery_enabled: false,
            delivery_via_wecom: false,
            delivery_wecom_instance: None,
            delivery_webhook_configured: false,
            delivery_webhook: Default::default(),
            delivery_best_effort: true,
            delete_after_run: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CronExecutionCatalog {
    pub workspace_project: Option<String>,
    pub models: Option<Vec<ProviderModelsSummary>>,
    pub default_model: Option<String>,
    pub acp_backend: Option<String>,
    pub acp_sources: Option<Vec<AcpModelSourceCapability>>,
    pub tools: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct CronComposerCatalog {
    pub execution: Result<CronExecutionCatalog, String>,
    pub skills: Result<Vec<crate::system_settings_cron::SkillChoice>, String>,
}

impl CronExecutionCatalog {
    pub(crate) fn model_context<'a>(
        catalog: Option<&'a Result<Self, String>>,
        draft_backend: &'a str,
    ) -> models::Context<'a> {
        let directory = catalog.and_then(|value| value.as_ref().ok());
        let backend = directory.and_then(|value| value.acp_backend.as_deref())
            .or_else(|| (!draft_backend.is_empty()).then_some(draft_backend));
        let agent = match backend {
            Some(backend) => models::Agent::Acp {
                backend,
                sources: directory.and_then(|value| value.acp_sources.as_deref()),
            },
            None => models::Agent::ShiJu {
                default_model: directory.and_then(|value| value.default_model.as_deref()),
            },
        };
        let catalog = match catalog {
            None => models::Catalog::Loading,
            Some(_) => directory.and_then(|value| value.models.as_deref())
                .map_or(models::Catalog::Unavailable, models::Catalog::Ready),
        };
        models::Context { agent, catalog }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CronListFilter {
    #[default]
    All,
    Enabled,
    Paused,
}

impl CronListFilter {
    pub fn matches(self, job: &gateway_cron::CronJobDto) -> bool {
        match self {
            Self::All => true,
            Self::Enabled => job.enabled,
            Self::Paused => !job.enabled,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CronJobKindFilter {
    #[default]
    All,
    Agent,
    Shell,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CronListMenu {
    New,
    Filter,
    Batch,
    Settings,
    Job(String),
}

#[derive(Debug, Clone)]
pub enum CronDeleteTarget {
    Job(String),
    Batch(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct CronSettingsState {
    pub show_add_modal: bool,
    pub execution_catalog: Option<Result<CronExecutionCatalog, String>>,
    pub show_cron_templates: bool,
    pub skill_catalog: Vec<crate::system_settings_cron::SkillChoice>,
    pub skill_catalog_request: Option<iced::task::Handle>,
    pub skill_catalog_revision: u64,
    pub skill_catalog_failed: bool,
    pub date_time_picker:
        Option<crate::system_settings_cron::date_time::DateTimePicker>,
    pub enabled: bool,
    pub max_run_history: u32,
    pub active_tab: CronSettingsTab,
    pub history: CronHistoryState,
    pub jobs_loading: bool,
    pub jobs: Vec<gateway_cron::CronJobDto>,
    pub list_filter: CronListFilter,
    pub kind_filter: CronJobKindFilter,
    pub show_job_search: bool,
    pub job_search: String,
    pub list_menu: Option<CronListMenu>,
    pub hovered_job_id: Option<String>,
    pub open_job_id: Option<String>,
    pub delete_target: Option<CronDeleteTarget>,
    pub deleting_jobs: bool,
    pub run_requests: Vec<String>,
    pub batch_mode: bool,
    pub selected_job_ids: Vec<String>,
    pub editing_job_id: Option<String>,
    pub edit_draft: CronJobDraft,
    pub add_draft: CronJobDraft,
    pub runs_modal_job_id: Option<String>,
    pub runs_modal_loading: bool,
    pub runs_modal_error: Option<String>,
    pub runs_modal: Vec<gateway_cron::CronRunDto>,
    pub runs_modal_editor: text_editor::Content,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
    pub save_error_translation: Option<desktop_i18n::format::Message>,
    pub action_status: Option<String>,
}

impl CronSettingsState {
    pub fn visible_jobs(&self) -> impl Iterator<Item = &gateway_cron::CronJobDto> {
        let search = self.job_search.trim().to_lowercase();
        self.jobs
            .iter()
            .filter(move |job| self.list_filter.matches(job) && self.job_matches(job, &search))
    }

    pub fn job_count(&self, filter: CronListFilter) -> usize {
        let search = self.job_search.trim().to_lowercase();
        self.jobs
            .iter()
            .filter(|job| filter.matches(job) && self.job_matches(job, &search))
            .count()
    }

    fn job_matches(&self, job: &gateway_cron::CronJobDto, search: &str) -> bool {
        use crate::system_settings_cron::job_is_agent;
        let kind_matches = match self.kind_filter {
            CronJobKindFilter::All => true,
            CronJobKindFilter::Agent => job_is_agent(job),
            CronJobKindFilter::Shell => !job_is_agent(job),
        };
        kind_matches && (search.is_empty()
            || super::cron_history::task_title(job.name.as_deref()).to_lowercase().contains(search))
    }

    pub fn prune_selected_jobs(&mut self) {
        if self.selected_job_ids.is_empty() {
            return;
        }
        let selected = std::mem::take(&mut self.selected_job_ids);
        let visible: std::collections::HashSet<_> =
            self.visible_jobs().map(|job| job.id.as_str()).collect();
        self.selected_job_ids = selected.into_iter()
            .filter(|id| visible.contains(id.as_str()))
            .collect();
    }
}

impl Default for CronSettingsState {
    fn default() -> Self {
        Self {
            show_add_modal: false,
            execution_catalog: None,
            show_cron_templates: false,
            skill_catalog: Vec::new(),
            skill_catalog_request: None,
            skill_catalog_revision: 0,
            skill_catalog_failed: false,
            date_time_picker: None,
            enabled: true,
            max_run_history: 50,
            active_tab: CronSettingsTab::default(),
            history: CronHistoryState::default(),
            jobs_loading: false,
            jobs: Vec::new(),
            list_filter: CronListFilter::default(),
            kind_filter: CronJobKindFilter::default(),
            show_job_search: false,
            job_search: String::new(),
            list_menu: None,
            hovered_job_id: None,
            open_job_id: None,
            delete_target: None,
            deleting_jobs: false,
            run_requests: Vec::new(),
            batch_mode: false,
            selected_job_ids: Vec::new(),
            editing_job_id: None,
            edit_draft: CronJobDraft::default(),
            add_draft: CronJobDraft::default(),
            runs_modal_job_id: None,
            runs_modal_loading: false,
            runs_modal_error: None,
            runs_modal: Vec::new(),
            runs_modal_editor: text_editor::Content::new(),
            show_help_modal: false,
            save_error: None,
            save_error_translation: None,
            action_status: None,
        }
    }
}


pub fn valid_skill_reference(id: &str) -> bool {
    !id.is_empty()
        && id.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | ':' | '@' | '.'))
}

impl CronJobDraft {
    pub fn agent_id(&self) -> std::borrow::Cow<'_, str> {
        let agent = self.agent.trim();
        let backend = self.acp_agent.trim();
        match (agent, backend) {
            ("", "") => "main".into(),
            ("", backend) => format!("acp-{backend}").into(),
            (agent, _) => agent.into(),
        }
    }

    pub(crate) fn reset_native(&mut self) {
        self.acp_native_selection = None;
        self.model_picker = models::Picker::default();
    }

    pub(crate) fn change_project(&mut self, path: String) {
        if self.project_path.trim() != path.trim() {
            self.reset_native();
        }
        self.project_path = path;
    }

    pub(crate) fn model_picker(&self, context: models::Context<'_>) -> models::Picker {
        let source = self.acp_model_source.or_else(|| {
            (!self.model.trim().is_empty()).then_some(AcpModelSource::SessionModel)
        });
        let local = source == Some(AcpModelSource::CliLocal);
        let model = if local { "" } else { self.model.as_str() };
        let effort = if local { None } else { self.reasoning_effort };
        let selection = source.map(|source| AcpSessionModelSelection {
            source,
            provider_id: model.split_once('/').map(|(provider, _)| provider.to_owned()),
            model: (!model.trim().is_empty()).then(|| model.to_owned()),
        });
        let mut picker = self.model_picker.clone();
        // Restoring clears the picker’s pending preview, so only hydrate changed drafts.
        if picker.model != selection || picker.reasoning_effort != effort
            || picker.acp_native_selection() != self.acp_native_selection.as_ref()
        {
            picker.restore_selection(models::Picker::new(selection, effort));
            if self.acp_native_selection.is_some() {
                picker.restore_native(self.acp_native_selection.clone());
            }
        }
        if !matches!(context.catalog, models::Catalog::Loading)
            || !matches!(context.agent, models::Agent::ShiJu { .. })
        {
            picker.reconcile(context);
        }
        picker.open = self.editor_picker == Some(CronEditorPicker::Model);
        picker
    }

    pub fn prepare_native(&mut self, editing: bool, catalog: Option<&Result<CronExecutionCatalog, String>>) {
        if self.job_type != CronAddJobType::Agent
            || self.acp_model_source != Some(AcpModelSource::CliLocal)
            || (self.editor_picker != Some(CronEditorPicker::Model) && self.acp_native_selection.is_none())
        {
            return;
        }
        let context = CronExecutionCatalog::model_context(catalog, self.acp_agent.trim());
        let models::Agent::Acp { backend, sources: Some(_) } = context.agent else { return };
        if self.acp_native_selection.as_ref().is_some_and(|saved| saved.backend != backend) {
            self.model_picker.invalidate_native();
            return;
        }
        let mut picker = self.model_picker(context);
        drop(picker.update::<()>(context, model_picker_id(editing),
            models::Action::Native(models::NativeAction::Load)));
        self.model_picker = picker;
    }

    pub(crate) fn preview_ready(&self) -> bool {
        !self.preview_loading && matches!(&self.preview, Some(Ok(p)) if !p.candidates.is_empty())
    }

    pub fn effective_schedule(&self) -> CronScheduleDraft {
        self.schedule_draft.clone().unwrap_or_else(|| {
            let request = gateway_cron::CronPreviewRequest {
                schedule_kind: self.schedule_kind.as_api_value().into(),
                schedule: Some(self.schedule.clone()),
                at: Some(self.at.clone()),
                every_ms: self.every_ms.parse().ok(),
                ..Default::default()
            };
            CronScheduleDraft::from_request(&request).unwrap_or_default()
        })
    }

    pub fn load_prompt(&mut self, saved: &str) {
        self.skills.clear();
        self.prompt = saved.to_owned();
        if let Some((references, prompt)) = saved.split_once("\n\n") {
            let skills = references
                .lines()
                .map(|line| line.strip_prefix('$').filter(|id| valid_skill_reference(id)))
                .collect::<Option<Vec<_>>>();
            if let Some(skills) = skills.filter(|ids| !ids.is_empty()) {
                self.skills = skills.into_iter().map(str::to_owned).collect();
                self.prompt = prompt.to_owned();
            }
        }
        self.prompt_editor = text_editor::Content::with_text(&self.prompt);
    }

    pub(crate) fn prompt_for_gateway(&self) -> String {
        if self.job_type != CronAddJobType::Agent || self.skills.is_empty() {
            return self.prompt.clone();
        }
        let references = self.skills.iter().map(|id| format!("${id}")).collect::<Vec<_>>();
        format!("{}\n\n{}", references.join("\n"), self.prompt)
    }

    pub(crate) fn wecom_selection(&self) -> Option<String> {
        self.delivery_via_wecom
            .then(|| self.delivery_wecom_instance.clone())
            .flatten()
    }

    pub(crate) fn webhook_replacement(&self) -> Option<gateway_cron::CronWebhookInput> {
        (self.delivery_enabled && !self.delivery_via_wecom && !self.delivery_webhook.as_str().trim().is_empty())
            .then(|| self.delivery_webhook.clone())
    }
}
