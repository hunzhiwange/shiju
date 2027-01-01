use config_ui::{AppColorScheme, VisualQualityMode, WindowBackdropMode};
use desktop_theme::{
    ActiveThemeSkin, FrostedCacheKey, GlassStyle, ResolvedGlassTokens, ThemeStore,
    WindowBackdropPreference, adapt_theme, config_value_for_theme, current_themes_root,
    custom_theme_id_from_config, ensure_bundled_presets, lookup_cached_frosted_handle,
    resolve_app_appearance, resolve_app_theme_name, resolve_glass_tokens, sync_active_theme_icons,
    theme_pair, theme_store_from_home,
};
use iced::{Theme, theme::Mode, widget::image};

pub struct State {
    pub app_theme: Theme,
    pub active_custom_theme_id: Option<String>,
    pub active_theme_skin: Option<ActiveThemeSkin>,
    pub color_scheme: Option<AppColorScheme>,
    pub system_mode: Mode,
    pub editor_follow_system_theme: bool,
    pub editor_theme: Theme,
    pub visual_quality_mode: VisualQualityMode,
    pub window_backdrop_mode: WindowBackdropMode,
    pub ambient_glow_enabled: bool,
    pub native_backdrop_active: bool,
    pub glass_tokens: ResolvedGlassTokens,
    pub frosted_wallpaper: Option<(FrostedCacheKey, image::Handle)>,
    pub sidebar_bg_handle: Option<image::Handle>,
    pub rim_texture_handle: Option<image::Handle>,
}

impl State {
    pub fn new(system: &config_ui::AppSystemSettingsConfig) -> Self {
        if let Some(root) = current_themes_root()
            && let Err(err) = ensure_bundled_presets(&root)
        {
            tracing::warn!(target: "vw_desktop", error = %err, "failed to seed bundled theme presets on startup");
        }
        let store = theme_store_from_home();
        let glass_tokens = resolve_glass_tokens(
            &Theme::Light,
            None,
            system.visual_quality_mode,
            false,
            system.ambient_glow_enabled,
        );
        let mut state = Self {
            app_theme: Theme::Light,
            active_custom_theme_id: None,
            active_theme_skin: None,
            color_scheme: None,
            system_mode: Mode::None,
            editor_follow_system_theme: system.editor_follow_system_theme,
            editor_theme: Theme::Light,
            visual_quality_mode: system.visual_quality_mode,
            window_backdrop_mode: system.window_backdrop_mode,
            ambient_glow_enabled: system.ambient_glow_enabled,
            native_backdrop_active: false,
            glass_tokens,
            frosted_wallpaper: None,
            sidebar_bg_handle: None,
            rim_texture_handle: None,
        };
        if !state.apply_app_theme(&system.app_theme, system.app_color_scheme, store.as_ref()) {
            let _ = state.refresh_appearance_runtime(false);
        }
        state.apply_editor_theme(&system.editor_theme, store.as_ref());
        state
    }

    pub fn selected_scheme(&self) -> AppColorScheme {
        self.color_scheme.unwrap_or_else(|| {
            if self.app_theme.extended_palette().is_dark {
                AppColorScheme::Dark
            } else {
                AppColorScheme::Light
            }
        })
    }

    pub fn theme_key(&self) -> String {
        config_value_for_theme(&self.app_theme, self.active_custom_theme_id.as_deref())
    }

    pub fn requested_window_backdrop(
        &self,
        native_backdrop_supported: bool,
    ) -> WindowBackdropPreference {
        if !native_backdrop_supported
            || self.visual_quality_mode == VisualQualityMode::ReducedTransparency
        {
            return WindowBackdropPreference::None;
        }
        let glass_style = self
            .active_theme_skin
            .as_ref()
            .and_then(|skin| skin.chrome.glass_style)
            .unwrap_or(GlassStyle::Liquid);
        let default_pref = match glass_style {
            GlassStyle::Solid => WindowBackdropPreference::None,
            _ => WindowBackdropPreference::LiquidGlass,
        };
        let theme_pref = self
            .active_theme_skin
            .as_ref()
            .and_then(|skin| skin.chrome.window_backdrop)
            .unwrap_or(default_pref);
        match self.window_backdrop_mode {
            WindowBackdropMode::Off => WindowBackdropPreference::None,
            WindowBackdropMode::FollowTheme => theme_pref,
            WindowBackdropMode::NativeVibrancy => match theme_pref {
                WindowBackdropPreference::None => WindowBackdropPreference::Vibrancy,
                other => other,
            },
        }
    }

    pub fn expected_frosted_wallpaper_key(&self) -> Option<FrostedCacheKey> {
        if self.glass_tokens.effective_blur_radius_px == 0 {
            return None;
        }
        let source_path = self.active_theme_skin.as_ref()?.background_path.as_ref()?.clone();
        Some(FrostedCacheKey {
            source_path,
            blur_radius: self.glass_tokens.effective_blur_radius_px,
            is_dark: self.glass_tokens.is_dark,
        })
    }

    pub fn frosted_wallpaper_handle(&self) -> Option<&image::Handle> {
        self.frosted_wallpaper.as_ref().map(|(_, handle)| handle)
    }

    pub fn refresh_appearance_runtime(
        &mut self,
        native_backdrop_supported: bool,
    ) -> Option<FrostedCacheKey> {
        let backdrop = self.requested_window_backdrop(native_backdrop_supported);
        self.native_backdrop_active = backdrop != WindowBackdropPreference::None;

        self.glass_tokens = resolve_glass_tokens(
            &self.app_theme,
            self.active_theme_skin.as_ref(),
            self.visual_quality_mode,
            self.native_backdrop_active,
            self.ambient_glow_enabled,
        );

        sync_active_theme_icons(self.active_theme_skin.as_ref());

        self.sidebar_bg_handle = self
            .active_theme_skin
            .as_ref()
            .and_then(|skin| skin.sidebar_bg_path.as_ref())
            .cloned()
            .map(image::Handle::from_path);
        self.rim_texture_handle = self
            .active_theme_skin
            .as_ref()
            .and_then(|skin| skin.composer_rim_texture_path.as_ref())
            .cloned()
            .map(image::Handle::from_path);

        let Some(key) = self.expected_frosted_wallpaper_key() else {
            self.frosted_wallpaper = None;
            return None;
        };

        if self.frosted_wallpaper.as_ref().is_some_and(|(existing, _)| existing == &key) {
            return None;
        }

        if let Some(handle) = lookup_cached_frosted_handle(&key) {
            self.frosted_wallpaper = Some((key, handle));
            return None;
        }

        if self
            .frosted_wallpaper
            .as_ref()
            .is_some_and(|(existing, _)| existing.source_path != key.source_path)
        {
            self.frosted_wallpaper = None;
        }

        Some(key)
    }

    pub fn set_frosted_wallpaper_ready(
        &mut self,
        key: FrostedCacheKey,
        handle: image::Handle,
    ) -> bool {
        if self.expected_frosted_wallpaper_key().as_ref() != Some(&key) {
            return false;
        }
        self.frosted_wallpaper = Some((key, handle));
        true
    }

    pub fn set_visual_quality_mode(
        &mut self,
        mode: VisualQualityMode,
        native_backdrop_supported: bool,
    ) -> Option<FrostedCacheKey> {
        self.visual_quality_mode = mode;
        self.refresh_appearance_runtime(native_backdrop_supported)
    }

    pub fn set_window_backdrop_mode(
        &mut self,
        mode: WindowBackdropMode,
        native_backdrop_supported: bool,
    ) -> Option<FrostedCacheKey> {
        self.window_backdrop_mode = mode;
        self.refresh_appearance_runtime(native_backdrop_supported)
    }

    pub fn set_ambient_glow_enabled(
        &mut self,
        enabled: bool,
        native_backdrop_supported: bool,
    ) -> Option<FrostedCacheKey> {
        self.ambient_glow_enabled = enabled;
        self.refresh_appearance_runtime(native_backdrop_supported)
    }

    fn requested_dark(&self, scheme: Option<AppColorScheme>) -> Option<bool> {
        match scheme? {
            AppColorScheme::Dark => Some(true),
            AppColorScheme::Light => Some(false),
            AppColorScheme::System => match self.system_mode {
                Mode::Dark => Some(true),
                Mode::Light => Some(false),
                Mode::None => None,
            },
        }
    }

    pub fn apply_app_theme(
        &mut self,
        name: &str,
        scheme: Option<AppColorScheme>,
        store: Option<&ThemeStore>,
    ) -> bool {
        let dark = self.requested_dark(scheme);
        let preferred = theme_pair(name).zip(dark).map_or(name, |(pair, dark)| pair.variant(dark));
        let resolve = |key: &str| {
            resolve_app_appearance(key, store).map(|(theme, skin)| {
                (theme, custom_theme_id_from_config(key).map(str::to_owned), skin)
            })
        };
        let Some((theme, id, skin)) =
            resolve(preferred).or_else(|| if preferred != name { resolve(name) } else { None })
        else {
            tracing::warn!(target: "vw_desktop", theme = %name, "could not resolve app theme; keeping current theme");
            return false;
        };
        self.app_theme = theme;
        self.active_custom_theme_id = id;
        self.active_theme_skin = skin;
        self.color_scheme = scheme;
        if let Some(dark) = dark {
            adapt_theme(&mut self.app_theme, self.active_theme_skin.as_mut(), dark);
        }
        let _ = self.refresh_appearance_runtime(self.native_backdrop_active);
        true
    }

    /// Called after the gallery has installed the original theme and its skin.
    pub fn adapt_selected_theme(&mut self) {
        if let Some(dark) = self.requested_dark(self.color_scheme) {
            let key = self.theme_key();
            if let Some(pair) = theme_pair(&key)
                && pair.variant(dark) != key
                && self.apply_app_theme(&key, self.color_scheme, theme_store_from_home().as_ref())
            {
                return;
            }
            adapt_theme(&mut self.app_theme, self.active_theme_skin.as_mut(), dark);
        }
        let _ = self.refresh_appearance_runtime(self.native_backdrop_active);
    }

    pub fn set_scheme(&mut self, scheme: AppColorScheme) -> bool {
        let key = self.theme_key();
        self.apply_app_theme(&key, Some(scheme), theme_store_from_home().as_ref())
    }

    pub fn system_mode_changed(&mut self, mode: Mode) -> bool {
        if self.system_mode == mode {
            return false;
        }
        self.system_mode = mode;
        self.color_scheme == Some(AppColorScheme::System) && self.set_scheme(AppColorScheme::System)
    }

    pub fn apply_editor_theme(&mut self, name: &str, store: Option<&ThemeStore>) {
        self.editor_theme =
            resolve_app_theme_name(name, store).unwrap_or_else(|| self.app_theme.clone());
    }

    pub fn effective_editor_theme(&self) -> &Theme {
        if self.editor_follow_system_theme { &self.app_theme } else { &self.editor_theme }
    }
}

#[cfg(test)]
#[path = "theme_state_tests.rs"]
mod theme_state_tests;
