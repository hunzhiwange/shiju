use crate::app::App;

impl App {
    pub(crate) fn apply_bootstrap_system_settings(
        &mut self,
        system: config_ui::AppSystemSettingsConfig,
    ) {
        self.apply_system_settings_snapshot(system, true);
    }

    pub(in crate::app) fn apply_system_settings_snapshot(
        &mut self,
        system: config_ui::AppSystemSettingsConfig,
        apply_gateway_client: bool,
    ) {
        use crate::app::config::SystemSettingsSection;

        #[cfg(not(target_arch = "wasm32"))]
        let scope =
            crate::app::config::preferences_scope(&crate::app::config::gateway_client_endpoint());
        let edited = |app: &Self, field: &str| {
            #[cfg(not(target_arch = "wasm32"))]
            return app.startup_configuration.setting_edited(&scope, field);
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (app, field);
                false
            }
        };

        if !self.general_settings.desktop_locale_selected {
            self.general_settings.desktop_locale = system.desktop_locale;
            crate::app::i18n::editor::refresh(self);
        }
        #[cfg(target_arch = "wasm32")]
        provider_config_reader::set_wasm_gateway_endpoint({
            let active = system.gateway_client.active_server();
            let host = {
                let value = active.host.trim();
                if value.is_empty() { "127.0.0.1".to_string() } else { value.to_string() }
            };
            let skey = if active.skey.trim().is_empty() {
                active.bearer_token.trim().to_string()
            } else {
                active.skey.trim().to_string()
            };
            let auth = gateway_endpoint::GatewayAuth {
                skey: Some(skey).filter(|value| !value.is_empty()),
                ..gateway_endpoint::GatewayAuth::default()
            };
            gateway_endpoint::GatewayEndpoint::new(host, active.port.clamp(1, u16::MAX))
                .with_auth(auth)
        });

        if !edited(self, "terminal_shell") {
            self.terminal.set_system_shell(&system.terminal_shell);
        }
        if !edited(self, "terminal_font_family") {
            self.terminal.set_font_family(system.terminal_font_family);
        }
        if !edited(self, "terminal_font_size") {
            self.terminal.set_font_size(system.terminal_font_size);
        }
        if !edited(self, "editor_metrics") {
            crate::app::message::editor::metrics::apply_snapshot(
                self,
                system.editor_font_size,
                system.editor_line_height,
                system.editor_auto_line_height,
            );
        }
        if !self.system_settings_edited(SystemSettingsSection::Timezone) {
            self.general_settings.chat_timezone = system.timezone.clone();
            desktop_settings_cron::update::cron::refresh_system_timezone(
                &mut self.cron_settings,
                self.general_settings.desktop_locale,
                self.general_settings.chat_timezone.parse().expect("validated system timezone"),
            );
        }
        if !self.general_settings.shiju_cloud_saving && !edited(self, "shiju_cloud_enabled") {
            desktop_ui_controls::set_shiju_cloud_enabled(system.shiju_cloud_enabled);
        }
        if !self.general_settings.task_completion_notification_saving
            && !edited(self, "task_completion_notification")
        {
            self.general_settings.task_completion_notification =
                system.task_completion_notification;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.merge_startup_worktree_settings(system.project_worktree_enabled);
        #[cfg(target_arch = "wasm32")]
        {
            self.workspace_state.project_worktree_enabled = system.project_worktree_enabled;
        }
        if !self.system_settings_edited(SystemSettingsSection::DialogueFlow) {
            self.general_settings.dialogue_flow_show_reasoning_summary =
                system.dialogue_flow_show_reasoning_summary;
            self.general_settings.dialogue_flow_expand_shell_tool_section =
                system.dialogue_flow_expand_shell_tool_section;
            self.general_settings.dialogue_flow_expand_edit_tool_section =
                system.dialogue_flow_expand_edit_tool_section;
        }
        if !edited(self, "quick_messages") {
            self.general_settings.apply_quick_messages(system.quick_messages);
        }
        if !edited(self, "preview_auto_save") {
            self.preview_state.preview_auto_save_mode = system.preview_auto_save;
        }
        if !edited(self, "editor_file_tree_left") {
            self.layout_drag.file_tree_left = system.editor_file_tree_left;
        }
        if !edited(self, "editor_follow_system_theme") {
            self.appearance.editor_follow_system_theme = system.editor_follow_system_theme;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let lsp_disabled = !system.lsp_enabled;
            if self.preview_state.lsp_disabled != lsp_disabled && !edited(self, "lsp_enabled") {
                if system.lsp_enabled {
                    crate::app::message::preview::lsp::enable_lsp(self);
                } else {
                    crate::app::message::preview::lsp::disable_lsp(self);
                }
            }
        }
        let theme_store = crate::app::theme_catalog::theme_store_from_home();
        if !edited(self, "visual_quality_mode")
            && !self.system_settings_edited(SystemSettingsSection::Theme)
        {
            self.appearance.visual_quality_mode = system.visual_quality_mode;
        }
        if !edited(self, "window_backdrop_mode")
            && !self.system_settings_edited(SystemSettingsSection::Theme)
        {
            self.appearance.window_backdrop_mode = system.window_backdrop_mode;
        }
        if !edited(self, "ambient_glow_enabled")
            && !self.system_settings_edited(SystemSettingsSection::Theme)
        {
            self.appearance.ambient_glow_enabled = system.ambient_glow_enabled;
        }
        if !self.system_settings_edited(SystemSettingsSection::Theme) {
            self.appearance.apply_app_theme(
                &system.app_theme,
                system.app_color_scheme,
                theme_store.as_ref(),
            );
        }
        let _ = self.appearance.refresh_appearance_runtime(
            desktop_platform::window_backdrop::supports_native_backdrop(),
        );
        if !self.should_animate_ambient_glow() {
            self.ambient_glow_phase = 0.0;
        }
        if !edited(self, "editor_theme") {
            self.appearance.apply_editor_theme(&system.editor_theme, theme_store.as_ref());
        }
        crate::app::message::view::theme::sync_followers(true, self);
        if apply_gateway_client
            && !self.system_settings_edited(SystemSettingsSection::GatewayClient)
            && !self.gateway_client_settings.has_unsaved_changes()
            && self.gateway_client_settings.save_error.is_none()
        {
            desktop_settings_network::bootstrap::apply_bootstrap_gateway_client(
                &mut self.gateway_client_settings,
                system.gateway_client,
            );
        }
    }
}
