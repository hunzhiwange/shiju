use crate::AgentAppsContext;

#[derive(Clone)]
pub struct AppsCatalogState<
    ExternalSessions,
    ProjectProfiles,
    Launch,
    Preferences,
    Lifecycle,
    Row
> {
    pub external_sessions: ExternalSessions,
    pub project_profiles: ProjectProfiles,
    pub launch: Launch,
    pub preferences: Preferences,
    pub lifecycle: Lifecycle,
    pub model_diagnostics: crate::diagnostics::model_state::ModelState,
    pub selected_acp: Option<String>,
    pub third_party_page: desktop_ui_controls::settings_navigation::ThirdPartyPage,
    pub navigation_generation: u64,
    pub expanded: Option<vw_api_app_identity::AppId>,
    pub host: String,
    pub token: String,
    pub loading: bool,
    pub error: Option<String>,
    pub rows: Vec<Row>,
    pub context: Option<AgentAppsContext>,
    pub generation: u64,
    pub loaded_at: Option<web_time::Instant>,
}
impl<
    ExternalSessions,
    ProjectProfiles,
    Launch,
    Preferences,
    Lifecycle,
    Row
> std::fmt::Debug for AppsCatalogState<
    ExternalSessions,
    ProjectProfiles,
    Launch,
    Preferences,
    Lifecycle,
    Row
> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppsCatalogState").field("loading", &self.loading).finish_non_exhaustive()
    }
}
impl<
    ExternalSessions: Default,
    ProjectProfiles: Default,
    Launch: Default,
    Preferences: Default,
    Lifecycle: Default,
    Row
> Default for AppsCatalogState<
    ExternalSessions,
    ProjectProfiles,
    Launch,
    Preferences,
    Lifecycle,
    Row
> {
    fn default() -> Self { Self {
        external_sessions: Default::default(),
        project_profiles: Default::default(),
        launch: Default::default(),
        preferences: Default::default(),
        lifecycle: Default::default(),
        model_diagnostics: Default::default(),
        selected_acp: None,
        third_party_page: Default::default(),
        navigation_generation: 0,
        expanded: Default::default(),
        host: "desktop-local".into(),
        token: Default::default(),
        loading: Default::default(),
        error: Default::default(),
        rows: Default::default(),
        context: Default::default(),
        generation: Default::default(),
        loaded_at: Default::default(),
    } }
}
