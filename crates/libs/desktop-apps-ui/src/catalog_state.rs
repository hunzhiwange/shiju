use crate::AgentAppsContext;

#[derive(Clone)]
pub struct AppsCatalogState {
    pub external_sessions: crate::agent_apps::external_sessions::State,
    pub model_diagnostics: crate::diagnostics::model_state::ModelState,
    pub selected_acp: Option<String>,
    pub third_party_page: desktop_ui_controls::settings_navigation::ThirdPartyPage,
    pub host: String,
    pub token: String,
    pub context: Option<AgentAppsContext>,
    pub generation: u64,
}

impl std::fmt::Debug for AppsCatalogState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppsCatalogState").finish_non_exhaustive()
    }
}

impl Default for AppsCatalogState {
    fn default() -> Self {
        Self {
            external_sessions: Default::default(),
            model_diagnostics: Default::default(),
            selected_acp: None,
            third_party_page: Default::default(),
            host: local_app_auth::HOST_ID.into(),
            token: String::new(),
            context: None,
            generation: 0,
        }
    }
}
