use iced::Theme;
#[test]
fn theme_helpers_select_app_editor_and_pet_themes() {
    let mut state = crate::theme_state::State {
        app_theme: Theme::Dark,
        color_scheme: None,
        system_mode: iced::theme::Mode::None,
        editor_theme: Theme::Light,
        editor_follow_system_theme: true,
        active_custom_theme_id: None,
        active_theme_skin: None,
        visual_quality_mode: config_ui::VisualQualityMode::default(),
        window_backdrop_mode: config_ui::WindowBackdropMode::default(),
        ambient_glow_enabled: true,
        native_backdrop_active: false,
        glass_tokens: desktop_theme::resolve_glass_tokens(
            &Theme::Dark,
            None,
            config_ui::VisualQualityMode::default(),
            false,
            true,
        ),
        frosted_wallpaper: None,
        sidebar_bg_handle: None,
        rim_texture_handle: None,
    };
    assert_eq!(state.app_theme.to_string(), Theme::Dark.to_string());
    state.editor_follow_system_theme = true;
    assert_eq!(state.effective_editor_theme().to_string(), Theme::Dark.to_string());
    assert_eq!(state.effective_editor_theme().to_string(), Theme::Dark.to_string());

    state.editor_follow_system_theme = false;
    assert_eq!(state.effective_editor_theme().to_string(), Theme::Light.to_string());
    assert_eq!(state.effective_editor_theme().to_string(), Theme::Light.to_string());
}

#[test]
fn system_appearance_respects_legacy_and_fixed_preferences_and_native_pairs() {
    use config_ui::{AppColorScheme, AppSystemSettingsConfig};
    use iced::theme::Mode;

    let root = tempfile::tempdir().unwrap();
    desktop_theme::set_test_themes_root(Some(root.path().to_owned()));
    let mut state = crate::theme_state::State::new(&AppSystemSettingsConfig {
        app_theme: "Solarized Dark".into(),
        ..Default::default()
    });
    assert_eq!(state.selected_scheme(), AppColorScheme::Dark);
    assert!(!state.system_mode_changed(Mode::Light));
    assert_eq!(state.app_theme, Theme::SolarizedDark);

    assert!(state.set_scheme(AppColorScheme::System));
    assert_eq!(state.app_theme, Theme::SolarizedLight);
    assert!(state.system_mode_changed(Mode::Dark));
    assert_eq!(state.app_theme, Theme::SolarizedDark);
    assert_eq!(state.selected_scheme(), AppColorScheme::System);
    assert!(!state.system_mode_changed(Mode::Dark));

    assert!(state.set_scheme(AppColorScheme::Light));
    assert!(!state.system_mode_changed(Mode::Light));
    assert!(!state.system_mode_changed(Mode::Dark));
    assert_eq!(state.app_theme, Theme::SolarizedLight);
    desktop_theme::set_test_themes_root(None);
}

#[test]
fn a_single_palette_round_trips_without_modifying_the_saved_theme_or_skin() {
    use config_ui::{AppColorScheme, AppSystemSettingsConfig};
    use iced::theme::Mode;

    let root = tempfile::tempdir().unwrap();
    desktop_theme::set_test_themes_root(Some(root.path().to_owned()));
    let mut state = crate::theme_state::State::new(&AppSystemSettingsConfig {
        app_color_scheme: Some(AppColorScheme::System),
        editor_follow_system_theme: false,
        ..Default::default()
    });
    let store = desktop_theme::ThemeStore::new(root.path());
    let saved = store.load("shiju").unwrap();
    let original = state.app_theme.clone();
    let skin = state.active_theme_skin.clone().unwrap();
    assert!(state.system_mode_changed(Mode::Dark));
    assert!(state.app_theme.extended_palette().is_dark);
    assert_eq!(state.theme_key(), "custom:shiju");
    assert_eq!(state.effective_editor_theme(), &Theme::Light);
    let dark = &state.active_theme_skin.as_ref().unwrap().chrome;
    assert_ne!(dark.input_bg, skin.chrome.input_bg);
    assert_ne!(dark.panel_bg, skin.chrome.panel_bg);
    assert_eq!(dark.radius_px, skin.chrome.radius_px);

    assert!(state.system_mode_changed(Mode::Light));
    assert_eq!(state.app_theme, original);
    assert_eq!(state.active_theme_skin, Some(skin));
    assert_eq!(store.load("shiju").unwrap(), saved);
    desktop_theme::set_test_themes_root(None);
}
