use crate::message::chat::request::{AcpHistoryReplayMode, ChatSendBehavior};
use iced::widget::{Id, text_editor};
use std::collections::{HashMap, HashSet, VecDeque};

pub const EMPTY_SESSION_KEY: &str = "__empty__";
pub const SESSION_RUNTIME_STATES_MAX_ENTRIES: usize = 32;
pub const SESSION_PREVIEWS_MAX_ENTRIES: usize = 256;

pub fn is_runtime_state_protected<R>(runtime: &super::agent::SessionRuntimeState<R>) -> bool {
    let has_mcp_panels = {
        #[cfg(not(target_arch = "wasm32"))]
        {
            !runtime.mcp_app_panels.is_empty()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    };
    runtime.request_lifecycle.is_requesting
        || runtime.request_lifecycle.active_agent_request.is_some()
        || !runtime.request_lifecycle.queue.is_empty()
        || runtime.request_lifecycle.pending_collaboration_stop.is_some()
        || !runtime.request_lifecycle.collaboration_runs.is_empty()
        || !runtime.pending_stream_delta.is_empty()
        || runtime.stream_delta_flush_scheduled
        || runtime.stream_save.in_flight.is_some()
        || !runtime.stream_save.dirty_records.is_empty()
        || runtime.draft.is_some()
        || runtime.draft_publication_pending
        || runtime.draft_request_failed
        || runtime.has_unseen_success
        || runtime.is_employee_chat()
        || runtime.fork_request_submitted
        || runtime.full_access_saving
        || runtime.acp_options_state.pending
        || runtime.acp_options_state.source_pending.is_some()
        || !runtime.collaboration.body().trim().is_empty()
        || !runtime.collaboration.mentions().is_empty()
        || (!runtime.input_editor.is_empty() && !runtime.input_editor.text().trim().is_empty())
        || runtime.draft_media_prompt.is_some()
        || runtime.pending_media_model.is_some()
        || runtime.parked_input_files.as_ref().is_some_and(|files| !files.is_empty())
        || has_mcp_panels
}

pub struct State<R, S> {
    pub input_text: String,
    pub input_editor: text_editor::Content,
    pub model: String,
    pub reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    pub acp_agent: Option<String>,
    pub acp_history_mode: AcpHistoryReplayMode,
    pub acp_recent_count: usize,
    pub chat_send_behavior: ChatSendBehavior,
    pub acp_agents: Vec<String>,
    pub files: Vec<String>,
    pub is_requesting: bool,
    pub submit_anim: u8,
    pub active_agent_request: Option<crate::message::chat::request::AgentRequest>,
    pub agent_stream_id: u64,
    pub queue: Vec<crate::message::chat::request::QueueItem>,
    pub question_modal_request_id: Option<String>,
    pub question_modal_request: Option<question_types::Request>,
    pub question_modal_requests: Vec<question_types::Request>,
    pub question_modal_answers: Vec<Vec<String>>,
    pub question_modal_custom: Vec<String>,
    pub pending_question_tool_calls: HashMap<String, HashSet<String>>,
    pub permission_modal_request_id: Option<String>,
    pub permission_modal_request: Option<gateway_interaction::PendingPermissionRequestDto>,
    pub permission_modal_requests: Vec<gateway_interaction::PendingPermissionRequestDto>,
    pub session_title_last_click: Option<web_time::Instant>,
    pub last_call_log_path: Option<String>,
    pub last_session_snapshot_path: Option<String>,
    pub sessions: Vec<session_info::Info>,
    pub session_previews: HashMap<String, String>,
    session_preview_lru: VecDeque<String>,
    pub active_session_id: Option<String>,
    pub parked_project_tab_sessions: HashMap<String, String>,
    pub session_chat_cache: HashMap<String, super::cache::SharedChatMessages>,
    pub knowledge_answers: crate::knowledge::Cache,
    pub changes: crate::session_gateway::changes::SessionChanges,
    pub gateway_user_generation: u64,
    pub session_view_cache: super::view_cache::SessionViewCache<S>,
    pub paged_chat_timeline: Option<crate::session::chat_timeline::PagedChatTimeline>,
    pub session_chat_message_id_cache: HashMap<String, Vec<Option<String>>>,
    pub session_history_reset_boundaries: crate::session::cache::HistoryResetBoundaries,
    pub session_runtime_states: HashMap<String, super::agent::SessionRuntimeState<R>>,
    runtime_state_lru: VecDeque<String>,
    pub session_knowledge: HashMap<String, Vec<String>>,
    pub session_reasoning_efforts:
        HashMap<String, Option<vw_api_chat_identity::ReasoningEffortDto>>,
    pub last_llm_full_access: Option<bool>,
    pub archived_session_ids: HashSet<String>,
    pub chat_context_menu: crate::message::chat::input::context_menus::MessageContextMenuState,
    pub input_context_menu: crate::message::chat::input::context_menus::InputContextMenuState,
    pub chat_reset_menu_idx: Option<usize>,
    pub chat_fork_dialog: Option<crate::message::chat::fork::ForkSessionDialog>,
    pub input_popovers: crate::message::chat::input::popovers::InputPopoverState,
    pub quick_message_handoff: Option<crate::message::chat::git_handoff::QuickMessageHandoffState>,
    pub input_editor_id: Id,
    pub session_rename_id: Option<String>,
    pub session_rename_value: String,
}
impl<R: Default, S: super::view_cache::ViewSnapshot> State<R, S> {
    pub fn new(
        cfg: &serde_json::Value,
        acp_agent: Option<String>,
        acp_agents: Vec<String>,
    ) -> Self {
        let cfg_model = cfg
            .get("model")
            .and_then(|v: &serde_json::Value| v.as_str())
            .unwrap_or_default()
            .to_string();
        let cfg_acp_history_mode = crate::message::chat::request::AcpHistoryReplayMode::from_str(
            cfg.get("acp_history_strategy")
                .and_then(|v: &serde_json::Value| v.as_str())
                .unwrap_or("discard"),
        );
        let cfg_acp_recent_count = cfg
            .get("acp_history_recent_count")
            .and_then(|v: &serde_json::Value| v.as_u64())
            .map(|value: u64| value.clamp(1, 20) as usize)
            .unwrap_or(3);
        let cfg_chat_send_behavior = cfg
            .get("chat_send_behavior")
            .and_then(|v: &serde_json::Value| v.as_str())
            .map(crate::message::chat::request::ChatSendBehavior::from_str)
            .unwrap_or(crate::message::chat::request::ChatSendBehavior::Queue);

        Self {
            input_text: String::new(),
            input_editor: iced::widget::text_editor::Content::new(),
            model: cfg_model.clone(),
            reasoning_effort: None,
            acp_agent,
            acp_history_mode: cfg_acp_history_mode,
            acp_recent_count: cfg_acp_recent_count,
            chat_send_behavior: cfg_chat_send_behavior,
            acp_agents,
            files: vec![],
            is_requesting: false,
            submit_anim: 0,
            active_agent_request: None,
            agent_stream_id: 0,
            queue: vec![],
            question_modal_request_id: None,
            question_modal_request: None,
            question_modal_requests: vec![],
            question_modal_answers: vec![],
            question_modal_custom: vec![],
            pending_question_tool_calls: HashMap::new(),
            permission_modal_request_id: None,
            permission_modal_request: None,
            permission_modal_requests: vec![],
            session_title_last_click: None,
            last_call_log_path: None,
            last_session_snapshot_path: None,
            sessions: Vec::new(),
            session_previews: HashMap::new(),
            session_preview_lru: VecDeque::new(),
            active_session_id: None,
            parked_project_tab_sessions: HashMap::new(),
            session_chat_cache: HashMap::new(),
            knowledge_answers: Default::default(),
            changes: Default::default(),
            gateway_user_generation: 0,
            session_view_cache: super::view_cache::SessionViewCache::<S>::new(),
            paged_chat_timeline: None,
            session_chat_message_id_cache: HashMap::new(),
            session_history_reset_boundaries: Default::default(),
            session_runtime_states: std::collections::HashMap::from([(
                EMPTY_SESSION_KEY.to_string(),
                super::agent::SessionRuntimeState::<R>::with_defaults(cfg_model.clone()),
            )]),
            runtime_state_lru: VecDeque::from([EMPTY_SESSION_KEY.to_string()]),
            session_knowledge: super::runtime::knowledge_preferences(cfg),
            session_reasoning_efforts:
                desktop_config::config_desktop::session_reasoning_efforts_from_config(cfg),
            last_llm_full_access: None,
            archived_session_ids: HashSet::new(),
            chat_context_menu: Default::default(),
            input_context_menu: Default::default(),
            chat_reset_menu_idx: None,
            chat_fork_dialog: None,
            input_popovers: Default::default(),
            quick_message_handoff: None,
            input_editor_id: iced::widget::Id::new("input_editor"),
            session_rename_id: None,
            session_rename_value: String::new(),
        }
    }
}

impl<R: Default, S: super::view_cache::ViewSnapshot> State<R, S> {
    pub fn restore_access_preferences(&mut self, cfg: &serde_json::Value) {
        for (key, ids) in super::runtime::knowledge_preferences(cfg) {
            self.session_knowledge.entry(key).or_insert(ids);
        }
        let mut efforts =
            desktop_config::config_desktop::session_reasoning_efforts_from_config(cfg);
        efforts.extend(self.session_reasoning_efforts.clone());
        for (id, runtime) in &mut self.session_runtime_states {
            if let Some(effort) = efforts.get(id) {
                runtime.reasoning_effort = *effort;
            }
        }
        self.session_reasoning_efforts = efforts;
        if let Some(full_access) =
            cfg.get("last_llm_full_access").and_then(serde_json::Value::as_bool)
        {
            self.last_llm_full_access = Some(full_access);
            if let Some(runtime) = self.session_runtime_states.get_mut(EMPTY_SESSION_KEY)
                && runtime.acp_agent.is_none()
                && !runtime.full_access_overridden
            {
                runtime.full_access_enabled = full_access;
                runtime.full_access_initialized = true;
            }
        }
    }
    pub fn restore_history_preferences(&mut self, cfg: &serde_json::Value) {
        if let Some(value) = cfg.get("chat_send_behavior").and_then(serde_json::Value::as_str) {
            self.chat_send_behavior =
                crate::message::chat::request::ChatSendBehavior::from_str(value);
        }
        let history_mode = cfg
            .get("acp_history_strategy")
            .and_then(serde_json::Value::as_str)
            .map(crate::message::chat::request::AcpHistoryReplayMode::from_str);
        let history_count = cfg
            .get("acp_history_recent_count")
            .and_then(serde_json::Value::as_u64)
            .map(|count| count.clamp(1, 20) as usize);
        if let Some(mode) = history_mode {
            self.acp_history_mode = mode;
        }
        if let Some(count) = history_count {
            self.acp_recent_count = count;
        }
        if history_mode.is_some() || history_count.is_some() {
            for runtime in self.session_runtime_states.values_mut() {
                runtime.acp_history_mode = self.acp_history_mode;
                runtime.acp_recent_count = self.acp_recent_count;
            }
        }
    }
}

impl<R, S> State<R, S> {
    pub fn apply_project_defaults(&mut self, model: String, acp_agent: Option<String>) {
        self.model = model;
        if self.active_session_id.is_none() {
            if let Some(runtime) = self.session_runtime_states.get_mut(EMPTY_SESSION_KEY)
                && runtime.acp_agent != acp_agent
            {
                runtime.acp_options_state.clear_native();
            }
            self.acp_agent = acp_agent;
        }
    }

    pub fn is_session_runtime_protected(&self, session_id: &str) -> bool {
        session_id == EMPTY_SESSION_KEY
            || self.active_session_id.as_deref() == Some(session_id)
            || self.parked_project_tab_sessions.values().any(|parked| parked == session_id)
            || self.session_runtime_states.get(session_id).is_some_and(is_runtime_state_protected)
    }

    pub fn touch_runtime_state(&mut self, session_id: &str) {
        if !self.session_runtime_states.contains_key(session_id) {
            return;
        }
        self.runtime_state_lru.retain(|existing| existing != session_id);
        self.runtime_state_lru.push_back(session_id.to_owned());
    }

    pub fn insert_runtime_state(
        &mut self,
        session_id: String,
        runtime: super::agent::SessionRuntimeState<R>,
    ) -> Vec<String> {
        self.session_runtime_states.insert(session_id.clone(), runtime);
        self.touch_runtime_state(&session_id);
        self.evict_idle_runtime_states()
    }

    pub fn evict_idle_runtime_states(&mut self) -> Vec<String> {
        self.evict_idle_runtime_states_to(SESSION_RUNTIME_STATES_MAX_ENTRIES)
    }

    pub fn evict_idle_runtime_states_to(&mut self, max_entries: usize) -> Vec<String> {
        self.runtime_state_lru.retain(|id| self.session_runtime_states.contains_key(id));
        let mut untracked: Vec<String> = self
            .session_runtime_states
            .keys()
            .filter(|id| !self.runtime_state_lru.iter().any(|existing| existing == *id))
            .cloned()
            .collect();
        untracked.sort();
        for id in untracked.into_iter().rev() {
            self.runtime_state_lru.push_front(id);
        }

        let mut evicted = Vec::new();
        while self.session_runtime_states.len() > max_entries {
            let Some(pos) =
                self.runtime_state_lru.iter().position(|id| !self.is_session_runtime_protected(id))
            else {
                break;
            };
            let Some(id) = self.runtime_state_lru.remove(pos) else {
                break;
            };
            if self.session_runtime_states.remove(&id).is_some() {
                evicted.push(id);
            }
        }
        evicted
    }

    pub fn touch_session_preview(&mut self, session_id: &str) {
        if !self.session_previews.contains_key(session_id) {
            return;
        }
        self.session_preview_lru.retain(|existing| existing != session_id);
        self.session_preview_lru.push_back(session_id.to_owned());
    }

    pub fn insert_session_preview(&mut self, session_id: String, preview: String) -> Vec<String> {
        self.session_previews.insert(session_id.clone(), preview);
        self.touch_session_preview(&session_id);
        self.prune_session_previews()
    }

    pub fn extend_session_previews(
        &mut self,
        previews: impl IntoIterator<Item = (String, String)>,
    ) -> Vec<String> {
        for (session_id, preview) in previews {
            self.session_previews.insert(session_id.clone(), preview);
            self.touch_session_preview(&session_id);
        }
        self.prune_session_previews()
    }

    pub fn prune_session_previews(&mut self) -> Vec<String> {
        self.prune_session_previews_to(SESSION_PREVIEWS_MAX_ENTRIES)
    }

    pub fn prune_session_previews_to(&mut self, max_entries: usize) -> Vec<String> {
        self.session_preview_lru.retain(|id| self.session_previews.contains_key(id));
        let mut untracked: Vec<String> = self
            .session_previews
            .keys()
            .filter(|id| !self.session_preview_lru.iter().any(|existing| existing == *id))
            .cloned()
            .collect();
        untracked.sort();
        for id in untracked.into_iter().rev() {
            self.session_preview_lru.push_front(id);
        }

        let mut evicted = Vec::new();
        while self.session_previews.len() > max_entries {
            let pos = self
                .session_preview_lru
                .iter()
                .position(|id| self.active_session_id.as_deref() != Some(id.as_str()))
                .or(Some(0));
            let Some(pos) = pos else {
                break;
            };
            let Some(id) = self.session_preview_lru.remove(pos) else {
                break;
            };
            if self.session_previews.remove(&id).is_some() {
                evicted.push(id);
            }
        }
        evicted
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
