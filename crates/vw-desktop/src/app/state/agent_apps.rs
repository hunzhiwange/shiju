use super::AgentAppsContext;
use crate::app::components::system_settings_apps::catalog::CatalogRow;

pub(crate) type AppsCatalogState = desktop_apps_ui::catalog_state::AppsCatalogState<
    crate::app::components::external_sessions::State,
    super::project_profiles::State,
    crate::app::components::system_settings_apps::launch::LaunchState,
    crate::app::components::system_settings_apps::preferences::PreferencesState,
    crate::app::components::system_settings_apps::lifecycle::LifecycleState,
    CatalogRow
>;
pub fn reset_if_context_changed(state: &mut AppsCatalogState, context: &AgentAppsContext) -> bool {
    if !crate::app::message::settings::apps_catalog::catalog_input(state).reset_if_context_changed(context) { return false; }
    state.model_diagnostics.invalidate_access();
    state.external_sessions.invalidate();
    state.project_profiles.invalidate();
    true
}

pub fn begin(state: &mut AppsCatalogState, context: AgentAppsContext) -> u64 {
    state.external_sessions.invalidate();
    state.project_profiles.invalidate();
    crate::app::message::settings::apps_catalog::catalog_input(state).begin(context)
}

pub fn finish(state: &mut AppsCatalogState, context: &AgentAppsContext, generation: u64, result: Result<Vec<CatalogRow>, String>) -> bool {
    crate::app::message::settings::apps_catalog::catalog_input(state).finish(context, generation, result)
}
