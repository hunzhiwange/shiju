use std::fs;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;

use config_ui::{AppSystemSettingsConfig, VisualQualityMode, WindowBackdropMode};
use desktop_assets::assets::{Icon, clear_active_icon_overrides, get_icon};
use desktop_theme::{
    AmbientGlowStyle, BALANCED_MAX_BLUR_RADIUS_PX, FrostedCacheKey, GlassStyle, ThemeAssetSources,
    ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIcons, ThemePaletteHex, ThemeStore,
    WindowBackdropPreference, clear_frosted_memory_cache, set_test_themes_root,
};
use iced::widget::image;

use super::State;

struct AppearanceTestGuard {
    _lock: MutexGuard<'static, ()>,
}

impl AppearanceTestGuard {
    fn acquire(themes_root: Option<PathBuf>) -> Self {
        let lock =
            crate::APPEARANCE_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        clear_active_icon_overrides();
        clear_frosted_memory_cache();
        set_test_themes_root(themes_root);
        Self { _lock: lock }
    }
}

impl Drop for AppearanceTestGuard {
    fn drop(&mut self) {
        clear_active_icon_overrides();
        clear_frosted_memory_cache();
        set_test_themes_root(None);
    }
}

fn minimal_png_bytes() -> &'static [u8] {
    &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0xf8,
        0xff, 0xff, 0x3f, 0x00, 0x05, 0xfe, 0x02, 0xfe, 0xdc, 0xcc, 0x59, 0xe7, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ]
}

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write fixture file");
    path
}

fn sample_glass_theme(
    id: &str,
    blur_radius_px: u8,
    window_backdrop: WindowBackdropPreference,
    ambient_glow: AmbientGlowStyle,
    icon_family: Option<&str>,
) -> ThemeDefinition {
    ThemeDefinition {
        id: id.to_string(),
        name: format!("Theme {id}"),
        tagline: None,
        palette: ThemePaletteHex {
            background: "#09090b".to_string(),
            text: "#f4f4f5".to_string(),
            primary: "#38bdf8".to_string(),
            success: "#22c55e".to_string(),
            warning: "#f59e0b".to_string(),
            danger: "#ef4444".to_string(),
        },
        assets: ThemeAssets::default(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Liquid),
            blur_radius_px: Some(blur_radius_px),
            ambient_glow: Some(ambient_glow),
            window_backdrop: Some(window_backdrop),
            ..ThemeChrome::default()
        },
        icons: ThemeIcons { family: icon_family.map(str::to_owned), ..ThemeIcons::default() },
    }
}

fn rgba_tag(handle: Option<&image::Handle>) -> Option<Vec<u8>> {
    match handle {
        Some(image::Handle::Rgba { pixels, .. }) => Some(pixels.as_ref().to_vec()),
        _ => None,
    }
}

#[test]
fn reduced_transparency_disables_native_backdrop_blur_and_ambient_glow() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures");
    let _guard = AppearanceTestGuard::acquire(Some(themes_root.clone()));

    let wall_src = write_fixture(&fixtures, "wall.png", minimal_png_bytes());
    let sidebar_src = write_fixture(&fixtures, "sidebar.png", minimal_png_bytes());
    let rim_src = write_fixture(&fixtures, "rim.png", minimal_png_bytes());

    let store = ThemeStore::new(&themes_root);
    let definition = sample_glass_theme(
        "glass-ultra",
        28,
        WindowBackdropPreference::LiquidGlass,
        AmbientGlowStyle::FrostStardust,
        None,
    );
    store
        .save_with_sources(
            &definition,
            &ThemeAssetSources {
                background: Some(wall_src),
                sidebar_bg: Some(sidebar_src),
                composer_rim_texture: Some(rim_src),
                ..ThemeAssetSources::default()
            },
        )
        .expect("save theme");

    let mut state = State::new(&AppSystemSettingsConfig {
        app_theme: "custom:glass-ultra".into(),
        visual_quality_mode: VisualQualityMode::Ultra,
        window_backdrop_mode: WindowBackdropMode::FollowTheme,
        ambient_glow_enabled: true,
        ..Default::default()
    });

    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::LiquidGlass);
    let pending_key = state
        .refresh_appearance_runtime(true)
        .expect("ultra mode with wallpaper must request frosted wallpaper generation");
    assert_eq!(pending_key.blur_radius, 28);
    assert!(state.native_backdrop_active);
    assert_eq!(state.glass_tokens.effective_blur_radius_px, 28);
    assert_eq!(state.glass_tokens.effective_ambient_glow, AmbientGlowStyle::FrostStardust);
    assert!(state.sidebar_bg_handle.is_some());
    assert!(state.rim_texture_handle.is_some());

    let accepted = state.set_frosted_wallpaper_ready(
        pending_key.clone(),
        image::Handle::from_rgba(1, 1, vec![10, 20, 30, 255]),
    );
    assert!(accepted);
    assert!(state.frosted_wallpaper_handle().is_some());

    let next_pending = state.set_visual_quality_mode(VisualQualityMode::ReducedTransparency, true);
    assert!(next_pending.is_none());
    assert!(!state.native_backdrop_active);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::None);
    assert_eq!(state.glass_tokens.effective_blur_radius_px, 0);
    assert_eq!(state.glass_tokens.effective_ambient_glow, AmbientGlowStyle::None);
    assert!(state.frosted_wallpaper.is_none());
    assert!(
        !state.set_frosted_wallpaper_ready(
            pending_key,
            image::Handle::from_rgba(1, 1, vec![99, 99, 99, 255]),
        ),
        "frosted callbacks must be discarded under ReducedTransparency",
    );
}

#[test]
fn set_frosted_wallpaper_ready_discards_stale_theme_and_blur_radius_keys() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("fixtures");
    let _guard = AppearanceTestGuard::acquire(Some(themes_root.clone()));

    let wall_a = write_fixture(&fixtures, "wall-a.png", minimal_png_bytes());
    let wall_b = write_fixture(&fixtures, "wall-b.png", minimal_png_bytes());

    let store = ThemeStore::new(&themes_root);
    let theme_a = sample_glass_theme(
        "theme-a",
        28,
        WindowBackdropPreference::Vibrancy,
        AmbientGlowStyle::Subtle,
        None,
    );
    let theme_b = sample_glass_theme(
        "theme-b",
        24,
        WindowBackdropPreference::Vibrancy,
        AmbientGlowStyle::Subtle,
        None,
    );
    store
        .save_with_sources(
            &theme_a,
            &ThemeAssetSources { background: Some(wall_a), ..ThemeAssetSources::default() },
        )
        .expect("save theme A");
    store
        .save_with_sources(
            &theme_b,
            &ThemeAssetSources { background: Some(wall_b), ..ThemeAssetSources::default() },
        )
        .expect("save theme B");

    let mut state = State::new(&AppSystemSettingsConfig {
        app_theme: "custom:theme-a".into(),
        visual_quality_mode: VisualQualityMode::Ultra,
        ..Default::default()
    });
    let key_a_ultra =
        state.refresh_appearance_runtime(true).expect("theme A ultra should request frosted key");
    assert_eq!(key_a_ultra.blur_radius, 28);

    // Switch quality to Balanced before Ultra's async result arrives (blur radius shrinks to 20).
    let key_a_balanced = state
        .set_visual_quality_mode(VisualQualityMode::Balanced, true)
        .expect("theme A balanced should request new frosted key");
    assert_eq!(key_a_balanced.blur_radius, BALANCED_MAX_BLUR_RADIUS_PX);
    assert_ne!(key_a_ultra, key_a_balanced);

    // Stale Ultra result must be rejected.
    assert!(!state.set_frosted_wallpaper_ready(
        key_a_ultra.clone(),
        image::Handle::from_rgba(1, 1, vec![1, 2, 3, 255]),
    ));
    assert!(state.frosted_wallpaper.is_none());

    // Current Balanced result must be accepted.
    assert!(state.set_frosted_wallpaper_ready(
        key_a_balanced.clone(),
        image::Handle::from_rgba(1, 1, vec![11, 22, 33, 255]),
    ));
    assert_eq!(state.frosted_wallpaper.as_ref().map(|(k, _)| k), Some(&key_a_balanced));
    assert_eq!(rgba_tag(state.frosted_wallpaper_handle()), Some(vec![11, 22, 33, 255]));

    // Switch to theme B: old wallpaper handle from theme A is cleared immediately.
    assert!(state.apply_app_theme("custom:theme-b", None, Some(&store)));
    let key_b =
        state.refresh_appearance_runtime(true).expect("theme B should request its own frosted key");
    assert_ne!(key_b.source_path, key_a_balanced.source_path);
    assert!(state.frosted_wallpaper.is_none());

    // Stale result from theme A must be discarded.
    assert!(!state.set_frosted_wallpaper_ready(
        key_a_balanced,
        image::Handle::from_rgba(1, 1, vec![44, 55, 66, 255]),
    ));
    assert!(state.frosted_wallpaper.is_none());

    // Unrelated synthetic key must also be discarded.
    let bogus_key = FrostedCacheKey {
        source_path: temp.path().join("other.png"),
        blur_radius: key_b.blur_radius,
        is_dark: key_b.is_dark,
    };
    assert!(!state.set_frosted_wallpaper_ready(
        bogus_key,
        image::Handle::from_rgba(1, 1, vec![7, 8, 9, 255]),
    ));
    assert!(state.frosted_wallpaper.is_none());

    // Matching result for theme B must be accepted.
    assert!(state.set_frosted_wallpaper_ready(
        key_b.clone(),
        image::Handle::from_rgba(1, 1, vec![77, 88, 99, 255]),
    ));
    assert_eq!(state.frosted_wallpaper.as_ref().map(|(k, _)| k), Some(&key_b));
    assert_eq!(rgba_tag(state.frosted_wallpaper_handle()), Some(vec![77, 88, 99, 255]));
}

#[test]
fn switching_theme_with_feather_icons_refreshes_desktop_assets_overrides() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let _guard = AppearanceTestGuard::acquire(Some(themes_root.clone()));

    let default_search = get_icon(Icon::Search);

    let store = ThemeStore::new(&themes_root);
    let feather_theme = sample_glass_theme(
        "feather-glass",
        20,
        WindowBackdropPreference::Vibrancy,
        AmbientGlowStyle::None,
        Some("feather"),
    );
    store.save(&feather_theme).expect("save feather theme");

    let mut state =
        State::new(&AppSystemSettingsConfig { app_theme: "Light".into(), ..Default::default() });
    assert_eq!(get_icon(Icon::Search), default_search);

    assert!(state.apply_app_theme("custom:feather-glass", None, Some(&store)));
    assert_ne!(
        get_icon(Icon::Search),
        default_search,
        "switching to theme with icons.family = feather must refresh desktop-assets overrides",
    );

    assert!(state.apply_app_theme("Light", None, Some(&store)));
    assert_eq!(
        get_icon(Icon::Search),
        default_search,
        "switching back to a built-in theme without icon overrides must restore default icons",
    );
}

#[test]
fn requested_window_backdrop_respects_mode_and_platform_support() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let _guard = AppearanceTestGuard::acquire(Some(themes_root.clone()));

    let store = ThemeStore::new(&themes_root);
    let mica_theme = sample_glass_theme(
        "mica-theme",
        16,
        WindowBackdropPreference::Mica,
        AmbientGlowStyle::Subtle,
        None,
    );
    let solid_theme = sample_glass_theme(
        "solid-theme",
        0,
        WindowBackdropPreference::None,
        AmbientGlowStyle::None,
        None,
    );
    store.save(&mica_theme).expect("save mica theme");
    store.save(&solid_theme).expect("save solid theme");

    let mut state = State::new(&AppSystemSettingsConfig {
        app_theme: "custom:mica-theme".into(),
        visual_quality_mode: VisualQualityMode::Balanced,
        window_backdrop_mode: WindowBackdropMode::FollowTheme,
        ambient_glow_enabled: true,
        ..Default::default()
    });

    assert_eq!(state.requested_window_backdrop(false), WindowBackdropPreference::None);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::Mica);

    let _ = state.set_window_backdrop_mode(WindowBackdropMode::Off, true);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::None);
    assert!(!state.native_backdrop_active);

    let _ = state.set_window_backdrop_mode(WindowBackdropMode::NativeVibrancy, true);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::Mica);
    assert!(state.native_backdrop_active);

    assert!(state.apply_app_theme("custom:solid-theme", None, Some(&store)));
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::Vibrancy);
    let _ = state.set_window_backdrop_mode(WindowBackdropMode::FollowTheme, true);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::None);
    assert!(!state.native_backdrop_active);

    assert!(state.apply_app_theme("Light", None, Some(&store)));
    let _ = state.refresh_appearance_runtime(true);
    assert_eq!(state.glass_tokens.glass_style, GlassStyle::Liquid);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::LiquidGlass);
    assert!(state.native_backdrop_active);

    let _ = state.set_ambient_glow_enabled(false, true);
    assert_eq!(state.glass_tokens.effective_ambient_glow, AmbientGlowStyle::None);
}

#[test]
fn general_update_updates_and_persists_visual_material_settings() {
    use crate::{general_state, general_update};

    let mut config = AppSystemSettingsConfig::default();
    let mut state = general_state::State::new(&config);

    assert_eq!(state.visual_quality_mode, VisualQualityMode::Balanced);
    assert_eq!(state.window_backdrop_mode, WindowBackdropMode::FollowTheme);
    assert!(state.ambient_glow_enabled);

    assert!(!general_update::select_visual_quality_mode(
        &mut state.visual_quality_mode,
        VisualQualityMode::Balanced,
    ));
    assert!(general_update::select_visual_quality_mode(
        &mut state.visual_quality_mode,
        VisualQualityMode::Ultra,
    ));

    assert!(!general_update::select_window_backdrop_mode(
        &mut state.window_backdrop_mode,
        WindowBackdropMode::FollowTheme,
    ));
    assert!(general_update::select_window_backdrop_mode(
        &mut state.window_backdrop_mode,
        WindowBackdropMode::NativeVibrancy,
    ));

    assert!(!general_update::toggle_ambient_glow(&mut state.ambient_glow_enabled, true));
    assert!(general_update::toggle_ambient_glow(&mut state.ambient_glow_enabled, false));

    let before = serde_json::to_value(&config).expect("serialize before");
    general_update::apply_visual_quality_mode_to_config(&mut config, state.visual_quality_mode);
    general_update::apply_window_backdrop_mode_to_config(&mut config, state.window_backdrop_mode);
    general_update::apply_ambient_glow_to_config(&mut config, state.ambient_glow_enabled);

    let mut patch = serde_json::to_value(&config).expect("serialize after");
    assert!(desktop_config::config_system_settings::retain_changed_settings(&before, &mut patch));
    assert_eq!(patch.get("visual_quality_mode").and_then(|v| v.as_str()), Some("ultra"));
    assert_eq!(patch.get("window_backdrop_mode").and_then(|v| v.as_str()), Some("native_vibrancy"));
    assert_eq!(patch.get("ambient_glow_enabled").and_then(|v| v.as_bool()), Some(false));

    let persisted = serde_json::to_string(&config).expect("persist config json");
    let reloaded: AppSystemSettingsConfig =
        serde_json::from_str(&persisted).expect("reload config json");
    let restored_state = general_state::State::new(&reloaded);
    assert_eq!(restored_state.visual_quality_mode, VisualQualityMode::Ultra);
    assert_eq!(restored_state.window_backdrop_mode, WindowBackdropMode::NativeVibrancy);
    assert!(!restored_state.ambient_glow_enabled);
}
