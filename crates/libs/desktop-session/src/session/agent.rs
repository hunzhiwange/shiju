use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};
use iced::widget::text_editor;
use desktop_chat_tools::state::{SessionToolSelectorState, SessionToolSelectorTab};
use crate::message::chat::request::AcpHistoryReplayMode;
use crate::message::chat::stream::tail::StreamTailState;

static GUIDE_HANDOFF_REQUEST_IDS: LazyLock<Mutex<HashSet<u64>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

pub fn mark_pending_guide_handoff(request_id: u64) {
    let mut pending =
        GUIDE_HANDOFF_REQUEST_IDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    pending.insert(request_id);
}

pub fn has_pending_guide_handoff(request_id: u64) -> bool {
    let pending =
        GUIDE_HANDOFF_REQUEST_IDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    pending.contains(&request_id)
}

pub fn clear_pending_guide_handoff(request_id: u64) {
    let mut pending =
        GUIDE_HANDOFF_REQUEST_IDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    pending.remove(&request_id);
}

#[derive(Debug, Clone)]
pub struct SessionDraft {
    pub collaboration: session_ui_types::CollaborationDraftSnapshot,
    pub project_path: String,
    pub directory: String,
    pub history_len: usize,
}

mod cards;
pub use cards::{Card as CollaborationCard, CollaborationCards};

pub const EMPLOYEE_CHAT_PROFILE: &str = "acp-employee-acp";

pub use vw_api_acp_model::acp_session::{EmployeeKind, EmployeeTarget};

#[derive(Debug, Clone)]
pub struct SessionRuntimeState<RenderState> {
    pub collaboration_cards: CollaborationCards,
    pub request_lifecycle: crate::message::chat::request::RequestLifecycle,
    pub draft: Option<SessionDraft>,
    pub draft_publication_pending: bool,
    pub draft_request_failed: bool,
    pub employee_target: Option<EmployeeTarget>,
    pub employee_display_name: Option<String>,
    pub employee_portrait: Option<iced::widget::image::Handle>,
    pub fork_execution_started: Option<bool>,
    pub fork_request_submitted: bool,
    pub fork_agent_selected: bool,
    pub is_plan_run_session: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub mcp_app_panels: Vec<desktop_web_runtime::mcp_app_panel::McpAppPanel>,
    pub has_unseen_success: bool,
    pub model_recovery: Option<(u64, gateway_chat_stream::GatewayModelRecoveryEvent)>,
    pub pending_stream_delta: String,
    pub stream_delta_flush_scheduled: bool,
    pub stream_save: crate::message::chat::stream::save::StreamSaveState,
    pub history_reset_pending: bool,
    pub pending_compaction_status_index: Option<usize>,
    pub stream_tail_state: StreamTailState,
    pub stream_render_state: RenderState,
    pub collaboration: session_ui_types::CollaborationDraft,
    pub input_editor: text_editor::Content,
    pub draft_media_prompt: Option<(vw_api_media::MediaOperation, String)>,
    pub pending_media_model: Option<crate::message::chat::request::PendingMediaModel>,
    pub parked_input_files: Option<Vec<String>>,
    pub model: String,
    pub restore_model_from_history: bool,
    pub reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    pub tool_selector: SessionToolSelectorState,
    pub session_mcp_tools: Option<(
        std::sync::Arc<gateway_interaction::SessionMcpToolsQuery>,
        std::sync::Arc<[gateway_interaction::SessionMcpTool]>,
    )>,
    pub task_mode_enabled: bool,
    pub workflow_mode_enabled: bool,
    pub goal_mode_enabled: bool,
    pub task_mode_priority: String,
    pub task_picker: crate::message::chat::input::task_mode::TaskPicker,
    pub task_mode_model: String,
    pub task_mode_executor: Option<String>,
    pub task_mode_reasoning_effort:
        Option<vw_api_chat_identity::ReasoningEffortDto>,
    pub agent: Option<String>,
    pub agent_label: Option<String>,
    pub acp_agent: Option<String>,
    pub acp_model_source: vw_api_acp_model::acp_model_source::AcpModelSource,
    pub acp_options_state: crate::message::chat::acp_options::AcpOptionsState,
    pub acp_history_mode: AcpHistoryReplayMode,
    pub acp_recent_count: usize,
    pub full_access_enabled: bool,
    pub full_access_initialized: bool,
    pub full_access_saving: bool,
    pub full_access_save_failed: bool,
    pub full_access_overridden: bool,
    pub last_effective_acp_agent: Option<String>,
    pub acp_rebuild_required: bool,
}

impl<RenderState: Default> Default for SessionRuntimeState<RenderState> {
    fn default() -> Self {
        Self::new()
    }
}

impl<RenderState: Default> SessionRuntimeState<RenderState> {
    pub fn visible_session_tool_selector_tab(&self) -> SessionToolSelectorTab {
        match self.tool_selector.active_tab() {
            SessionToolSelectorTab::Tools if self.acp_agent.is_some() => {
                SessionToolSelectorTab::Agent
            }
            tab => tab,
        }
    }

    pub fn with_defaults(model: String) -> Self {
        let task_mode_model = model.clone();
        Self {
            request_lifecycle: Default::default(),
            draft: None,
            draft_publication_pending: false,
            draft_request_failed: false,
            employee_target: None,
            employee_display_name: None,
            employee_portrait: None,
            fork_execution_started: None,
            fork_request_submitted: false,
            fork_agent_selected: false,
            is_plan_run_session: false,
            #[cfg(not(target_arch = "wasm32"))]
            mcp_app_panels: Vec::new(),
            has_unseen_success: false,
            model_recovery: None,
            pending_stream_delta: String::new(),
            stream_delta_flush_scheduled: false,
            stream_save: Default::default(),
            history_reset_pending: false,
            pending_compaction_status_index: None,
            stream_tail_state: StreamTailState::default(),
            stream_render_state: RenderState::default(),
            collaboration_cards: Default::default(),
            collaboration: Default::default(),
            input_editor: text_editor::Content::new(),
            draft_media_prompt: None,
            pending_media_model: None,
            parked_input_files: None,
            model,
            restore_model_from_history: false,
            reasoning_effort: None,
            tool_selector: SessionToolSelectorState::default(),
            session_mcp_tools: None,
            task_mode_enabled: false,
            workflow_mode_enabled: false,
            goal_mode_enabled: true,
            task_mode_priority: "999".to_string(),
            task_picker: Default::default(),
            task_mode_model,
            task_mode_executor: None,
            task_mode_reasoning_effort: None,
            agent: None,
            agent_label: None,
            acp_agent: None,
            acp_model_source: Default::default(),
            acp_options_state: Default::default(),
            acp_history_mode: AcpHistoryReplayMode::Discard,
            acp_recent_count: 3,
            full_access_enabled: false,
            full_access_overridden: false,
            full_access_initialized: false,
            full_access_saving: false,
            full_access_save_failed: false,
            last_effective_acp_agent: None,
            acp_rebuild_required: false,
        }
    }

    pub fn new() -> Self {
        Self::with_defaults(String::new())
    }
}

#[cfg(test)]
mod agent_tests;

pub fn collect_agent_subscription_requests<RenderState>(
    active_session_id: &Option<String>,
    runtime_states: &std::collections::HashMap<String, SessionRuntimeState<RenderState>>,
) -> Vec<std::sync::Arc<crate::message::chat::request::AgentRequest>> {
    use std::sync::Arc;
    let mut requests = Vec::new();
    if let Some(active_id) = active_session_id
        && let Some(request) = runtime_states
            .get(active_id)
            .and_then(|runtime| runtime.request_lifecycle.active_agent_request.as_ref().map(Arc::clone))
    {
        requests.push(request);
    }
    for (session_id, runtime) in runtime_states {
        if active_session_id.as_ref() == Some(session_id) {
            continue;
        }
        if let Some(request) = runtime.request_lifecycle.active_agent_request.as_ref().map(Arc::clone) {
            requests.push(request);
        }
    }
    requests
}

// Iced's cosmic-text positions use byte columns, even on wrapped lines.
pub fn line_starts(body: &str) -> impl Iterator<Item = usize> + '_ {
    let mut next = 0;
    std::iter::once(0).chain(std::iter::from_fn(move || {
        let end = next + body[next..].find(['\r', '\n'])?;
        let tail = &body[end..];
        next = end + if tail.starts_with("\r\n") || tail.starts_with("\n\r") { 2 } else { 1 };
        Some(next)
    }))
}

pub fn cursor_byte(body: &str, pos: text_editor::Position) -> usize {
    line_starts(body).nth(pos.line).unwrap_or(body.len()) + pos.column
}

impl<R> SessionRuntimeState<R> {
    pub fn sync_context_positions(&mut self) {
        if self.tool_selector.has_manual_context_selection() {
            let body = self.input_editor.text();
            self.tool_selector.sync_context_positions(
                &body, cursor_byte(&body, self.input_editor.cursor().position),
            );
        }
    }

    pub fn sync_collaboration(&mut self) {
        let body = self.input_editor.text();
        if self.tool_selector.has_manual_context_selection() {
            self.tool_selector.sync_context_positions(
                &body, cursor_byte(&body, self.input_editor.cursor().position),
            );
        }
        if body.is_empty() && !self.collaboration.body().is_empty() {
            self.collaboration = Default::default();
        } else if self.collaboration.body() != body {
            // Partial external replacements remain unresolved until explicitly selected.
            let _ = self.collaboration.rebuild(&body);
        }
        if let Some(draft) = &mut self.draft {
            draft.collaboration = self.collaboration.snapshot();
        }
    }

    pub fn clear_input(&mut self) {
        self.input_editor = Default::default();
        self.collaboration = Default::default();
        if let Some(draft) = &mut self.draft { draft.collaboration = Default::default(); }
    }

    pub fn has_reopenable_draft(&self) -> bool {
        self.draft.is_some()
            && (self.request_lifecycle.is_requesting
                || self.is_employee_chat()
                || self.draft_request_failed
                || self.draft_publication_pending)
    }

    pub fn is_employee_chat(&self) -> bool {
        self.employee_target.is_some() || self.agent.as_deref() == Some(EMPLOYEE_CHAT_PROFILE)
    }

    pub fn supports_workflow_mode(&self) -> bool {
        self.acp_agent.is_none() && !self.is_employee_chat()
    }

    pub fn clear_employee_chat(&mut self) {
        if self.is_employee_chat() {
            self.employee_target = None;
            self.employee_display_name = None;
            self.employee_portrait = None;
            self.agent = None;
            self.agent_label = None;
            self.acp_agent = None;
            self.acp_model_source = Default::default();
        }
    }

    pub fn employee_chat_label(&self) -> Option<String> {
        self.is_employee_chat().then(|| {
            self.employee_display_name.as_deref()
                .map_or_else(|| "数字员工".to_owned(), |name| format!("数字员工 · {name}"))
        })
    }

    pub fn open_draft(&mut self, project_path: String, directory: String) {
        self.clear_employee_chat();
        self.draft_publication_pending = false;
        self.draft_request_failed = false;
        self.clear_input();
        self.fork_execution_started = None;
        self.fork_request_submitted = false;
        self.fork_agent_selected = false;
        self.acp_options_state.clear_native();
        self.acp_options_state.source_pending = None;
        self.acp_options_state.source_request_id = None;
        self.acp_options_state.option_request_id = None;
        self.acp_options_state.pending = false;
        self.draft = Some(SessionDraft { collaboration: Default::default(), project_path, directory, history_len: 0 });
    }
    pub fn apply_open_execution_state(&mut self, started: Option<bool>) {
        self.fork_execution_started = started;
        if started != Some(false) { self.fork_agent_selected = false; }
        if !self.request_lifecycle.is_requesting && self.request_lifecycle.active_agent_request.is_none() {
            self.fork_request_submitted = false;
        }
    }
}

impl<R> SessionRuntimeState<R> {
    pub fn restore_open_binding(&mut self, binding: &vw_api_chat_identity::SessionAgentIdentity) {
        if !self.fork_agent_selected {
            if self.acp_agent != binding.acp_agent
                || self.agent.as_deref().unwrap_or(desktop_settings_agents::state::MAIN_AGENT_KEY) != binding.agent
            {
                self.acp_options_state = Default::default();
                self.acp_model_source = Default::default();
            }
            self.agent = (binding.agent != desktop_settings_agents::state::MAIN_AGENT_KEY).then(|| binding.agent.clone());
            self.acp_agent = binding.acp_agent.clone();
            self.agent_label = binding.label.clone();
        }
    }
}
