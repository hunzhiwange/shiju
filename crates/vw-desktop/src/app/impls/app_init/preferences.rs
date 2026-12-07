//! Cross-domain startup assembly; domain states own their local transformations.
use crate::app::state::RuntimePlatform;
use crate::app::App;
use crate::app::config::{gateway_client_endpoint, preferences_scope};
use desktop_task_board::composer_mode::ComposerEntry;

impl App {
    pub(in crate::app) fn apply_external_apps_state(
        &mut self,
        platform: Option<RuntimePlatform>,
        apps: Vec<(String, bool)>,
    ) {
        desktop_navigation::external_apps_update::apply_external_apps_state(
            &mut self.open_external_platform,
            &mut self.external_navigation.open_external_exists,
            &mut self.external_navigation.open_external_app,
            platform,
            apps,
        );
    }

    pub(crate) fn apply_project_chat_preferences(
        &mut self,
        model: String,
        auto_model: bool,
        acp_agent: Option<String>,
    ) {
        self.session_state.apply_project_defaults(model.clone(), auto_model, acp_agent.clone());

        // Existing sessions keep their own model. Updating the draft defaults must also preserve
        // text and task settings entered while the project GET was in flight.
        let runtime = self.get_session_runtime_mut("__empty__");
        desktop_session::session::runtime::apply_draft_preferences(
            runtime, model, auto_model, acp_agent,
        );
    }

    pub(in crate::app) fn apply_bootstrap_app_config(&mut self, mut cfg: serde_json::Value) {
        let scope = preferences_scope(&gateway_client_endpoint());
        self.task_board.composer_modes.select_scope(scope.clone());
        self.retain_unedited_desktop_preferences(&mut cfg);
        if !cfg.is_object() {
            cfg = serde_json::json!({});
        }
        for entry in ComposerEntry::ALL {
            if self.desktop_preferences_persistence.desktop_preference_edited(&scope, entry.key()) {
                // A late GET may predate the local selection, including a selection of Simple.
                cfg[entry.key()] = self.task_board.composer_modes.get(entry).as_str().into();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.cli_workbench.restore_sidebar_preference(&cfg);
            if let Some(collapsed) = cfg.get("terminal_projects_collapsed").and_then(|v| v.as_bool()) {
                self.terminal_projects_collapsed = collapsed;
            }
        }
        self.apply_task_pet_preferences(&cfg);
        self.desktop_update.restore_preferences(&cfg);
        self.session_state.restore_access_preferences(&cfg);
        self.session_state.reasoning_effort = self.current_session_runtime().reasoning_effort;
        self.apply_bootstrap_chat_preferences(&cfg);
        desktop_navigation::app_init::apply_preferences(
            &mut self.navigation_panels,
            &mut self.navigation_mode,
            &mut self.navigation_sidebar,
            &mut self.external_navigation,
            &mut self.layout_drag,
            &cfg,
        );
        desktop_settings_providers::app_init::apply_input_preferences(
            &mut self.model_settings,
            &cfg,
        );
        self.file_manager.apply_preferences(&cfg);
        #[cfg(not(target_arch = "wasm32"))]
        let restore_terminal_visibility = self.terminal_project_path().is_none();
        #[cfg(target_arch = "wasm32")]
        let restore_terminal_visibility = true;
        if restore_terminal_visibility
            && let Some(visible) = cfg.get("show_terminal").and_then(|v| v.as_bool())
        {
            self.terminal.set_visible(visible);
        }
        self.workspace_state.apply_preferences(&cfg);
        self.session_state.restore_history_preferences(&cfg);
        if cfg.get("web_bookmarks").is_some() {
            self.web_navigation.web_bookmarks = super::load_web_bookmarks(&cfg);
        }
        self.git.apply_preferences(&cfg);
        self.task_board.apply_preferences(&cfg);
    }
}
