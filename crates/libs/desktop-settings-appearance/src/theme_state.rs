use iced::Theme;
pub struct State {
    pub app_theme: Theme,
    pub active_custom_theme_id: Option<String>,
    pub active_theme_skin: Option<desktop_theme::theme_catalog::ActiveThemeSkin>,
    pub editor_follow_system_theme: bool,
    pub editor_theme: Theme,
}
impl State {
    pub fn new(system: &config_ui::AppSystemSettingsConfig) -> Self {
        if let Some(root) = desktop_theme::theme_catalog::current_themes_root()
            && let Err(err) = desktop_theme::theme_catalog::ensure_bundled_presets(&root) {
                tracing::warn!(
                    target: "vw_desktop",
                    error = %err,
                    "failed to seed bundled theme presets on startup"
                );
            }
        let theme_store = desktop_theme::theme_catalog::theme_store_from_home();
        let (cfg_app_theme, cfg_active_custom_theme_id) =
            match desktop_theme::theme_catalog::resolve_app_theme_name(
                &system.app_theme,
                theme_store.as_ref(),
            ) {
                Some(theme) => {
                    let custom_id = desktop_theme::theme_catalog::custom_theme_id_from_config(
                        &system.app_theme,
                    )
                    .map(str::to_string);
                    (theme, custom_id)
                }
                None => (Theme::Light, None),
            };
        let cfg_editor_follow_system_theme = system.editor_follow_system_theme;
        let cfg_editor_theme = desktop_theme::theme_catalog::resolve_app_theme_name(
            &system.editor_theme,
            theme_store.as_ref(),
        )
        .unwrap_or_else(|| cfg_app_theme.clone());

        Self {
            app_theme: cfg_app_theme,
            active_custom_theme_id: cfg_active_custom_theme_id,
            active_theme_skin: None,
            editor_follow_system_theme: cfg_editor_follow_system_theme,
            editor_theme: cfg_editor_theme,
        }
    }
}

impl State {
    pub fn apply_app_theme(
        &mut self,
        name: &str,
        store: Option<&desktop_theme::theme_catalog::ThemeStore>,
    ) -> bool {
        match desktop_theme::theme_catalog::resolve_app_theme_name(name, store) {
            Some(theme) => {
                self.app_theme = theme;
                self.active_custom_theme_id =
                    desktop_theme::theme_catalog::custom_theme_id_from_config(name)
                        .map(str::to_string);
                true
            }
            None => {
                tracing::warn!(target: "vw_desktop", theme = %name, "bootstrap could not resolve app theme; keeping current theme");
                false
            }
        }
    }
    pub fn apply_editor_theme(
        &mut self,
        name: &str,
        store: Option<&desktop_theme::theme_catalog::ThemeStore>,
    ) {
        self.editor_theme = desktop_theme::theme_catalog::resolve_app_theme_name(name, store)
            .unwrap_or_else(|| self.app_theme.clone());
    }
}

impl State {
    pub fn effective_editor_theme(&self) -> &Theme {
        if self.editor_follow_system_theme { &self.app_theme } else { &self.editor_theme }
    }
}
