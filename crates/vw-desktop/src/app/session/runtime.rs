use super::{App, EMPTY_SESSION_ID};
use crate::app::state::{SessionRuntimeState, SessionToolInventory};
use config_agent_profile::{AgentDefault, AgentRuntime};
use desktop_settings_agents::state::{AgentsSettingsState, MAIN_AGENT_KEY};
use gateway_interaction::{SessionMcpTool, SessionMcpToolsQuery};

fn sync_draft_agent_runtime(
    runtime: &mut SessionRuntimeState,
    settings: &AgentsSettingsState,
    last_native_full_access: Option<bool>,
) {
    if !settings.config_ready || runtime.is_employee_chat() {
        return;
    }
    let key = runtime.agent.as_deref().unwrap_or(MAIN_AGENT_KEY);
    let Some(entry) = settings.entries.iter().find(|entry| entry.key == key) else {
        return;
    };
    let (backend, full_access) = match &entry.runtime {
        AgentRuntime::Native => (None, last_native_full_access.unwrap_or(entry.defaults.full_access)),
        AgentRuntime::Acp { backend } => (Some(backend.clone()), entry.defaults.full_access),
    };
    if runtime.acp_agent == backend {
        return;
    }
    let agent = runtime.agent.clone();
    desktop_session::message::chat::preferences::select_agent(
        runtime,
        agent,
        Some(entry.label.clone()),
        backend,
        full_access,
    );
    if runtime.acp_agent.is_some()
        && let AgentDefault::Fixed(model) = &entry.defaults.model
    {
        runtime.model = format!("{}/{}", model.provider, model.model);
    }
}


impl App {
    fn session_runtime_defaults(
        &self,
        session_id: &str,
    ) -> desktop_session::session::runtime::RuntimeDefaults {
        desktop_session::session::runtime::RuntimeDefaults {
            model: self.session_state.model.clone(),
            reasoning_effort: self.session_state.session_reasoning_efforts.get(session_id).copied().flatten(),
            acp_history_mode: self.session_state.acp_history_mode,
            acp_recent_count: self.session_state.acp_recent_count,
            full_access: self.new_session_full_access(session_id),
            config_ready: self.agents_settings.config_ready,
        }
    }

    fn new_session_full_access(&self, session_id: &str) -> bool {
        desktop_session::session::runtime::new_session_access(
            &self.agents_settings,
            &self.session_state.sessions,
            &self.workspace_state.project_sessions,
            session_id,
            self.session_state.last_llm_full_access,
        )
    }

    pub(crate) fn session_full_access(&self, session_id: &str, runtime: Option<&SessionRuntimeState>) -> bool {
        desktop_session::session::runtime::session_full_access(
            self.agents_settings.config_ready,
            runtime.map(|r| {
                (r.full_access_initialized, r.full_access_overridden, r.full_access_enabled)
            }),
            self.new_session_full_access(session_id),
        )
    }

    pub(crate) fn current_session_full_access(&self) -> bool {
        self.session_full_access(
            self.session_state.active_session_id.as_deref().unwrap_or(EMPTY_SESSION_ID),
            self.current_session_runtime_ref(),
        )
    }

    pub(crate) fn restore_session_full_access(&mut self, session_id: &str, full_access: bool) {
        desktop_session::session::runtime::restore_session_full_access(
            self.get_session_runtime_mut(session_id),
            full_access,
        );
    }

    pub(crate) fn load_session_full_access(
        &self,
        session_id: &str,
    ) -> iced::Task<crate::app::Message> {
        let Some(directory) = self.known_session_directory(session_id) else {
            return iced::Task::none();
        };
        let session_id = session_id.to_owned();
        let target = session_id.clone();
        let client = crate::app::gateway_client();
        iced::Task::perform(
            async move {
                desktop_session::session::runtime::load_full_access(
                    client.ok(),
                    &target,
                    &directory,
                )
                .await
            },
            move |result| {
                result.map_or(crate::app::Message::None, |full_access| {
                    crate::app::Message::Chat(Box::new(
                        crate::app::message::ChatMessage::SessionFullAccessLoaded {
                            session_id: session_id.clone(),
                            full_access,
                        },
                    ))
                })
            },
        )
    }

    pub(crate) fn reset_draft_full_access(&mut self) {
        desktop_session::session::runtime::reset_draft_full_access(
            self.session_state.session_runtime_states.get_mut(EMPTY_SESSION_ID),
            self.session_state.last_llm_full_access,
        );
    }

    pub(crate) fn get_session_runtime(
        &self,
        session_id: &str,
    ) -> crate::app::state::SessionRuntimeState {
        #[cfg(test)]
        crate::app::components::chat_panel::performance::record_runtime_clone();
        let mut runtime = desktop_session::session::runtime::read_runtime(
            self.session_state.session_runtime_states.get(session_id),
            self.agents_settings.config_ready,
            self.new_session_full_access(session_id),
            || self.session_runtime_defaults(session_id),
        );
        if session_id == EMPTY_SESSION_ID {
            sync_draft_agent_runtime(
                &mut runtime,
                &self.agents_settings,
                self.session_state.last_llm_full_access,
            );
        }
        runtime
    }

    pub(crate) fn get_session_runtime_mut(
        &mut self,
        session_id: &str,
    ) -> &mut crate::app::state::SessionRuntimeState {
        let runtime = self.session_runtime_defaults(session_id)
            .initialize(&mut self.session_state.session_runtime_states, session_id);
        if session_id == EMPTY_SESSION_ID {
            sync_draft_agent_runtime(
                runtime,
                &self.agents_settings,
                self.session_state.last_llm_full_access,
            );
        }
        runtime
    }

    pub(crate) fn current_session_runtime(&self) -> crate::app::state::SessionRuntimeState {
        match &self.session_state.active_session_id {
            Some(id) => self.get_session_runtime(id),
            None => {
                let mut runtime = self.get_session_runtime(EMPTY_SESSION_ID);
                if let Some(model) = self.forced_draft_model() {
                    runtime.model = model;
                    runtime.acp_model_source = Default::default();
                }
                runtime
            }
        }
    }

    pub(crate) fn chat_model_for_send(&self, runtime: &SessionRuntimeState) -> Option<String> {
        self.chat_model_for_runtime(runtime, self.forced_draft_model())
    }

    pub(crate) fn chat_model_for_runtime(
        &self, runtime: &SessionRuntimeState, forced: Option<String>,
    ) -> Option<String> {
        if let Some(model) = forced {
            return Some(model);
        }
        if runtime.is_employee_chat()
            || (runtime.acp_agent.is_some()
                && runtime.acp_model_source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal)
        {
            return None;
        }
        if !runtime.model.trim().is_empty() {
            return Some(runtime.model.clone());
        }
        let key = runtime.agent.as_deref().unwrap_or(MAIN_AGENT_KEY);
        if let Some(entry) = self.agents_settings.entries.iter().find(|entry| entry.key == key)
            && let AgentDefault::Fixed(model) = &entry.defaults.model
        {
            return Some(format!("{}/{}", model.provider, model.model));
        }
        self.chat_default_model().map(str::to_owned)
    }

    pub(crate) fn task_model_for_send<'a>(&'a self, model: &'a str) -> Option<&'a str> {
        if model_types::uses_default_model(Some(model)) {
            self.chat_default_model()
        } else {
            Some(model)
        }
    }

    pub(crate) fn chat_default_model(&self) -> Option<&str> {
        if self.model_settings.loading
            || self.model_settings.catalog_directory != crate::app::message::settings::model_catalog_directory(self)
        {
            return None;
        }
        self.model_settings.default_model.as_deref()
    }

    pub(crate) fn forced_draft_model(&self) -> Option<String> {
        self.forced_model_for(self.session_state.active_session_id.as_deref(), self.current_session_runtime_ref())
    }

    pub(crate) fn forced_model_for(
        &self, session: Option<&str>, runtime: Option<&SessionRuntimeState>,
    ) -> Option<String> {
        if session.is_some() || !self.agents_settings.config_ready {
            return None;
        }
        if runtime.is_some_and(|runtime| runtime.is_employee_chat()) {
            return None;
        }
        let key = runtime
            .and_then(|runtime| runtime.agent.as_deref())
            .unwrap_or(MAIN_AGENT_KEY);
        let entry = self.agents_settings.entries.iter().find(|entry| entry.key == key)?;
        let (provider, model) = (entry.provider.trim(), entry.model.trim());
        (entry.force_model_selection && !provider.is_empty() && !model.is_empty())
            .then(|| format!("{provider}/{model}"))
    }

    pub(crate) fn current_session_runtime_ref(
        &self,
    ) -> Option<&crate::app::state::SessionRuntimeState> {
        if let Some(id) = &self.session_state.active_session_id {
            self.session_state.session_runtime_states.get(id)
        } else {
            self.session_state.session_runtime_states.get(EMPTY_SESSION_ID)
        }
    }

    pub(crate) fn current_session_runtime_mut(
        &mut self,
    ) -> &mut crate::app::state::SessionRuntimeState {
        if let Some(id) = self.session_state.active_session_id.clone() {
            self.get_session_runtime_mut(&id)
        } else {
            self.get_session_runtime_mut(EMPTY_SESSION_ID)
        }
    }

    pub(crate) fn current_session_has_started(&self) -> bool {
        desktop_session::session::runtime::current_session_has_started(
            self.current_session_runtime_ref(),
            self.session_state.active_session_id.is_some(),
            !self.chat_view.chat.is_empty(),
        )
    }

    pub(crate) fn mark_session_viewed(&mut self, session_id: &str) {
        desktop_session::session::runtime::mark_viewed(self.get_session_runtime_mut(session_id));
    }

    pub(crate) fn session_selectable_tools(&self, runtime: &SessionRuntimeState) -> Vec<String> {
        let settings = &self.agents_settings;
        let registered = settings.registered_tools.as_ref().unwrap_or(&settings.available_tools);
        registered.iter()
            .filter(|id| !config_tools::is_mcp_dynamic_tool_id(id))
            .cloned()
            .chain(self.session_mcp_tools(runtime).iter().map(|tool| tool.id.clone()))
            .collect()
    }

    pub(crate) fn session_tool_inventory(
        &self,
        runtime: &SessionRuntimeState,
    ) -> SessionToolInventory {
        let mut inventory = desktop_session::session::runtime::tool_inventory(&self.agents_settings, runtime);
        inventory.base_tools.retain(|id| !config_tools::is_mcp_dynamic_tool_id(id));
        let key = runtime.agent.as_deref().unwrap_or(MAIN_AGENT_KEY);
        let agent = self.agents_settings.entries.iter().find(|entry| entry.key == key);
        let inherit = agent.is_none_or(|entry| entry.inherits_mcp_tools());
        inventory.base_tools.extend(self.session_mcp_tools(runtime).iter()
            .filter(|tool| inherit || agent.is_some_and(|entry| entry.tool_selected(&tool.id)))
            .map(|tool| tool.id.clone()));
        inventory
    }

    pub(crate) fn session_mcp_tools_query(
        &self,
        runtime: &SessionRuntimeState,
    ) -> Option<SessionMcpToolsQuery> {
        if runtime.acp_agent.is_some() {
            return None;
        }
        let session_id = self.session_state.active_session_id.clone();
        let directory = session_id.as_deref().and_then(|id| self.known_session_directory(id))
            .or_else(|| runtime.draft.as_ref().map(|draft| draft.directory.clone()))
            .or_else(|| self.navigation_tabs.project_path.clone());
        Some(SessionMcpToolsQuery {
            directory,
            session_id,
            agent: runtime.agent.as_deref().unwrap_or(MAIN_AGENT_KEY).into(),
        })
    }

    pub(crate) fn session_mcp_tools<'a>(
        &self,
        runtime: &'a SessionRuntimeState,
    ) -> &'a [SessionMcpTool] {
        runtime.session_mcp_tools.as_ref()
            .filter(|(scope, _)| self.session_mcp_tools_query(runtime).as_ref() == Some(scope.as_ref()))
            .map_or(&[], |(_, tools)| tools.as_ref())
    }

    pub(crate) fn session_allowed_tools_for_request(
        &self,
        runtime: &SessionRuntimeState,
    ) -> Option<Vec<String>> {
        use desktop_session::session::runtime::{request_tools, request_tools_from_inventory};
        let mut allowed = if self.session_mcp_tools(runtime).is_empty() {
            request_tools(&self.agents_settings, runtime)
        } else {
            request_tools_from_inventory(&self.agents_settings, runtime, &self.session_tool_inventory(runtime))
        }?;
        if runtime.acp_agent.is_none() && !runtime.is_employee_chat()
            && runtime.tool_selector.has_manual_context_selection()
        {
            allowed.extend(self.session_selectable_tools(runtime).into_iter()
                .filter(|id| runtime.tool_selector.is_manual_tool_selected(id)));
            allowed.sort_unstable();
            allowed.dedup();
        }
        Some(allowed)
    }

    pub(crate) fn mark_active_session_viewed(&mut self) {
        if let Some(id) = self.session_state.active_session_id.clone() {
            self.mark_session_viewed(&id);
        }
    }

    pub fn current_session_is_requesting(&self) -> bool {
        self.current_session_runtime_ref()
            .is_some_and(|runtime| runtime.request_lifecycle.is_requesting)
    }

    pub fn session_is_requesting(&self, session_id: &str) -> bool {
        self.session_state.session_runtime_states
            .get(session_id)
            .map(|s| s.request_lifecycle.is_requesting)
            .unwrap_or(false)
    }

    pub fn any_session_requesting(&self) -> bool {
        self.session_state.session_runtime_states.values().any(|s| s.request_lifecycle.is_requesting)
    }

    pub fn has_active_explore_summary_animation(&self) -> bool {
        desktop_chat_view::stream_render::has_active_explore_summary_animation(
            &self.chat_interaction.chat_explore_summary_animations,
            crate::app::time::now_ms(),
            crate::app::components::status_animation::EXPLORE_SUMMARY_FLIP_DURATION_MS,
        )
    }

    pub fn advance_status_animation_frame(&mut self) {
        desktop_chat_view::stream_render::advance_status_animation_frame(
            &mut self.status_animation_frame,
            &mut self.chat_interaction.chat_explore_summary_animations,
            crate::app::time::now_ms(),
            crate::app::components::status_animation::EXPLORE_SUMMARY_FLIP_DURATION_MS,
        );
    }

    pub fn find_session_by_request_id(&self, request_id: u64) -> Option<String> {
        desktop_session::session::runtime::find_session_by_request_id(
            &self.session_state.session_runtime_states,
            request_id,
        )
    }

    pub fn sync_active_session_preferences(&mut self) {
        self.session_state.input_popovers.close_recommendation_menus();
        let Some(session_id) = self.session_state.active_session_id.clone() else {
            return;
        };
        let runtime = self.get_session_runtime(&session_id);
        self.session_state.reasoning_effort = runtime.reasoning_effort;
        self.session_state.acp_agent = runtime.acp_agent;
        self.session_state.acp_history_mode = runtime.acp_history_mode;
        self.session_state.acp_recent_count = runtime.acp_recent_count;
    }

    pub(crate) fn prepare_historical_session_model(&mut self, session_id: &str) {
        desktop_session::session::runtime::prepare_historical_session_model(
            self.session_runtime_defaults(session_id),
            &mut self.session_state.session_runtime_states,
            session_id,
        );
    }

    pub(crate) fn restore_session_model_from_steps(
        &mut self,
        session_id: &str,
        steps: &[crate::app::models::ChatSessionStep],
    ) -> bool {
        let Some(model) = desktop_session::session::runtime::latest_history_model(steps) else {
            return false;
        };

        self.restore_session_model_from_history(session_id, &model)
    }

    pub(crate) fn restore_session_model_from_history(
        &mut self,
        session_id: &str,
        model: &str,
    ) -> bool {
        let Some(runtime) = self.session_state.session_runtime_states.get_mut(session_id) else {
            return false;
        };
        desktop_session::session::runtime::restore_session_model_from_history(runtime, model)
    }

    pub(crate) fn cancel_session_model_history_restore(&mut self, session_id: &str) {
        desktop_session::session::runtime::cancel_model_history_restore(
            self.session_state.session_runtime_states.get_mut(session_id),
        );
    }

    pub(crate) fn mark_session_acp_rebuild_required(&mut self, session_id: &str) {
        desktop_session::session::runtime::mark_session_acp_rebuild_required(
            self.get_session_runtime_mut(session_id),
        );
    }
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod runtime_tests;
