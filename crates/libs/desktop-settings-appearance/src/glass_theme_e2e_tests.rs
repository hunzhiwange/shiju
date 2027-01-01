use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;

use config_ui::{AppColorScheme, AppSystemSettingsConfig, VisualQualityMode, WindowBackdropMode};
use desktop_assets::assets::{
    Icon, active_icon_overrides, clear_active_icon_overrides, get_icon, get_named_icon_svg,
};
use desktop_theme::{
    AVA_WARFARE_DARK_THEME_ID, AVA_WARFARE_THEME_ID, AmbientGlowStyle,
    COUNTER_STRIKE_DARK_THEME_ID, COUNTER_STRIKE_THEME_ID, CROSSFIRE_DARK_THEME_ID,
    CROSSFIRE_THEME_ID, ChromeDensity, DOTA1_ANCIENTS_DARK_THEME_ID, DOTA1_ANCIENTS_THEME_ID,
    DOTA2_MAP_DARK_THEME_ID, DOTA2_MAP_THEME_ID, GlassStyle, HONOR_OF_KINGS_DARK_THEME_ID,
    HONOR_OF_KINGS_THEME_ID, IconStrokeStyle, IconTintMode, NEED_FOR_SPEED_DARK_THEME_ID,
    NEED_FOR_SPEED_THEME_ID, OBSIDIAN_GLASS_THEME_ID, PORCELAIN_GLASS_THEME_ID,
    QQ_2009_DARK_THEME_ID, QQ_2009_THEME_ID, QQ_SPEED_DARK_THEME_ID, QQ_SPEED_THEME_ID,
    QQ_XUANWU_DARK_THEME_ID, QQ_XUANWU_THEME_ID, TTPLAYER_CLASSIC_DARK_THEME_ID,
    AUDITION_DARK_THEME_ID, AUDITION_THEME_ID,
    TTPLAYER_CLASSIC_THEME_ID, ThemeAssetSources, ThemeIconSource, ThemeStore,
    WECHAT_DARK_THEME_ID, WECHAT_THEME_ID, WINDOWS_7_AERO_DARK_THEME_ID, WINDOWS_7_AERO_THEME_ID,
    WINDOWS_7_GLASS_DARK_THEME_ID, WINDOWS_7_GLASS_THEME_ID,
    WINDOWS_XP_BLISS_DARK_THEME_ID, WINDOWS_XP_BLISS_THEME_ID, WINDOWS_XP_CLASSIC_DARK_THEME_ID,
    WINDOWS_XP_CLASSIC_THEME_ID,
    WindowBackdropPreference, clear_frosted_memory_cache, ensure_bundled_presets,
    export_theme_dir_to_pack, frosted_cache_dir, import_theme_pack_into_store,
    list_bundled_preset_ids, lookup_cached_frosted_handle, prepare_frosted_wallpaper,
    set_test_themes_root, theme_pair, to_iced_theme,
};
use iced::theme::Mode;
use iced::widget::{image, svg};

use crate::system_settings_themes::editor::try_definition_from_draft;
use crate::system_settings_themes::state::ThemeEditorDraft;
use crate::theme_state::State;

const CUSTOM_SEND_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 19V5"/><path d="M5 12l7-7 7 7"/></svg>"##;

struct E2eAppearanceGuard {
    _lock: MutexGuard<'static, ()>,
}

impl E2eAppearanceGuard {
    fn acquire(themes_root: Option<PathBuf>) -> Self {
        let lock =
            crate::APPEARANCE_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        clear_active_icon_overrides();
        clear_frosted_memory_cache();
        set_test_themes_root(themes_root);
        Self { _lock: lock }
    }
}

impl Drop for E2eAppearanceGuard {
    fn drop(&mut self) {
        clear_active_icon_overrides();
        clear_frosted_memory_cache();
        set_test_themes_root(None);
    }
}

fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write fixture file");
    path
}

fn write_gradient_png(dir: &Path, name: &str, width: u32, height: u32) -> PathBuf {
    let path = dir.join(name);
    let img = image::RgbaImage::from_fn(width, height, |x, y| {
        let r = ((x * 255) / width.max(1)) as u8;
        let g = ((y * 255) / height.max(1)) as u8;
        let b = 180u8;
        image::Rgba([r, g, b, 255])
    });
    img.save_with_format(&path, image::ImageFormat::Png).expect("write fixture png");
    path
}

#[test]
fn e2e_custom_glass_theme_and_icons_pack_roundtrip() {
    let temp = tempfile::tempdir().expect("tempdir");
    let source_root = temp.path().join("source_themes");
    let imported_root = temp.path().join("imported_themes");
    let fixtures = temp.path().join("fixtures");
    fs::create_dir_all(&fixtures).expect("create fixtures dir");

    let _guard = E2eAppearanceGuard::acquire(Some(source_root.clone()));

    let default_send = get_icon(Icon::ArrowUp);
    let default_search = get_icon(Icon::Search);

    let wall_src = write_gradient_png(&fixtures, "wallpaper.png", 32, 20);
    let sidebar_src = write_gradient_png(&fixtures, "sidebar_bg.png", 16, 16);
    let rim_src = write_gradient_png(&fixtures, "composer_rim.png", 16, 8);
    let custom_svg_src = write_fixture(&fixtures, "custom_send.svg", CUSTOM_SEND_SVG);

    let mut icon_overrides = BTreeMap::new();
    icon_overrides
        .insert("composer.send".to_string(), ThemeIconSource::asset("icons/composer.send.svg"));
    let mut icon_override_sources = BTreeMap::new();
    icon_override_sources.insert("composer.send".to_string(), custom_svg_src);

    let draft = ThemeEditorDraft {
        id: "obsidian-custom-e2e".to_string(),
        id_readonly: false,
        name: "Obsidian Custom E2E".to_string(),
        tagline: "End-to-end obsidian glass and custom icon pack".to_string(),
        background: "#09090b".to_string(),
        text: "#f4f4f5".to_string(),
        primary: "#6ea8ff".to_string(),
        success: "#4ade80".to_string(),
        warning: "#f5b95b".to_string(),
        danger: "#f87171".to_string(),
        background_source: Some(wall_src.to_string_lossy().into_owned()),
        sidebar_bg_source: Some(sidebar_src.to_string_lossy().into_owned()),
        composer_rim_texture_source: Some(rim_src.to_string_lossy().into_owned()),
        glass_style: Some(GlassStyle::Obsidian),
        blur_radius_px: Some(24),
        specular_intensity: Some(82),
        hairline_alpha: Some(9),
        ambient_glow: Some(AmbientGlowStyle::FrostStardust),
        window_backdrop: Some(WindowBackdropPreference::Vibrancy),
        chrome_density: Some(ChromeDensity::Minimal),
        sidebar_fade_px: Some(40),
        icon_family: Some("feather".to_string()),
        icon_stroke_style: Some(IconStrokeStyle::Thin),
        icon_tint_mode: Some(IconTintMode::AdaptiveGlass),
        icon_overrides,
        icon_override_sources,
        ..ThemeEditorDraft::default()
    };

    let definition = try_definition_from_draft(&draft).expect("draft must produce valid theme");
    let source_store = ThemeStore::new(&source_root);
    let saved = source_store
        .save_with_sources(
            &definition,
            &ThemeAssetSources {
                background: Some(wall_src),
                sidebar_bg: Some(sidebar_src),
                composer_rim_texture: Some(rim_src),
                icon_overrides: draft.icon_override_sources.clone(),
                ..ThemeAssetSources::default()
            },
        )
        .expect("save custom glass theme with assets and svg overrides");

    assert_eq!(saved.chrome.glass_style, Some(GlassStyle::Obsidian));
    assert_eq!(saved.chrome.blur_radius_px, Some(24));
    assert_eq!(saved.chrome.specular_intensity, Some(82));
    assert_eq!(saved.chrome.ambient_glow, Some(AmbientGlowStyle::FrostStardust));
    assert_eq!(saved.chrome.window_backdrop, Some(WindowBackdropPreference::Vibrancy));
    assert_eq!(saved.icons.family.as_deref(), Some("feather"));
    assert_eq!(
        saved.icons.overrides.get("composer.send"),
        Some(&ThemeIconSource::asset("icons/composer.send.svg"))
    );

    // Export to .shijutheme package and import into a clean isolated ThemeStore.
    let pack_path = temp.path().join("obsidian-custom-e2e.shijutheme");
    export_theme_dir_to_pack(source_root.join(&saved.id), &pack_path)
        .expect("export custom theme to .shijutheme pack");
    assert!(pack_path.is_file(), "exported .shijutheme pack must exist");

    clear_active_icon_overrides();
    clear_frosted_memory_cache();
    set_test_themes_root(Some(imported_root.clone()));

    let imported_store = ThemeStore::new(&imported_root);
    let imported = import_theme_pack_into_store(&pack_path, &imported_store)
        .expect("import .shijutheme pack into fresh ThemeStore");

    assert_eq!(imported.chrome.glass_style, Some(GlassStyle::Obsidian));
    assert_eq!(imported.chrome.blur_radius_px, Some(24));
    assert_eq!(imported.chrome.specular_intensity, Some(82));
    assert_eq!(imported.chrome.ambient_glow, Some(AmbientGlowStyle::FrostStardust));
    assert_eq!(imported.chrome.window_backdrop, Some(WindowBackdropPreference::Vibrancy));
    assert!(imported.assets.background.is_some());
    assert!(imported.assets.sidebar_bg.is_some());
    assert!(imported.assets.composer_rim_texture.is_some());
    assert_eq!(imported.icons.family.as_deref(), Some("feather"));
    assert_eq!(
        imported.icons.overrides.get("composer.send"),
        Some(&ThemeIconSource::asset("icons/composer.send.svg"))
    );
    let imported_svg_path = imported_store
        .theme_icon_asset_path(&imported.id, "icons/composer.send.svg")
        .expect("imported custom icon path must be safe");
    assert_eq!(fs::read(&imported_svg_path).expect("read imported svg"), CUSTOM_SEND_SVG);

    // Apply imported theme through theme_state::State and verify full runtime wiring.
    let mut state = State::new(&AppSystemSettingsConfig {
        app_theme: format!("custom:{}", imported.id),
        visual_quality_mode: VisualQualityMode::Ultra,
        window_backdrop_mode: WindowBackdropMode::FollowTheme,
        ambient_glow_enabled: true,
        ..Default::default()
    });

    assert_eq!(state.active_custom_theme_id.as_deref(), Some(imported.id.as_str()));
    let skin = state.active_theme_skin.as_ref().expect("active theme skin must load");
    assert!(skin.background_path.as_ref().is_some_and(|p| p.is_file()));
    assert!(skin.sidebar_bg_path.as_ref().is_some_and(|p| p.is_file()));
    assert!(skin.composer_rim_texture_path.as_ref().is_some_and(|p| p.is_file()));
    assert!(skin.icon_asset_paths.get("composer.send").is_some_and(|p| p.is_file()));

    let pending_key = state
        .refresh_appearance_runtime(true)
        .expect("ultra mode with wallpaper must request frosted wallpaper generation");
    assert_eq!(pending_key.blur_radius, 24);
    assert!(pending_key.is_dark);
    assert!(state.native_backdrop_active);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::Vibrancy);
    assert!(state.sidebar_bg_handle.is_some());
    assert!(state.rim_texture_handle.is_some());

    assert!(state.glass_tokens.is_dark);
    assert_eq!(state.glass_tokens.glass_style, GlassStyle::Obsidian);
    assert_eq!(state.glass_tokens.effective_blur_radius_px, 24);
    assert_eq!(state.glass_tokens.effective_ambient_glow, AmbientGlowStyle::FrostStardust);
    assert!(state.glass_tokens.specular_top.a > 0.25);
    assert!(state.glass_tokens.canvas_bg.a < 1.0);

    // Run real offscreen frosted wallpaper generation and verify disk + memory cache.
    let cache_dir = frosted_cache_dir(&imported_root);
    let frosted =
        prepare_frosted_wallpaper(&cache_dir, &pending_key).expect("generate frosted wallpaper");
    assert!(frosted.cache_path.is_file(), "frosted cache png must be persisted on disk");
    assert!(frosted.cache_path.starts_with(&cache_dir));
    assert!(lookup_cached_frosted_handle(&pending_key).is_some());
    assert!(state.set_frosted_wallpaper_ready(pending_key.clone(), frosted.handle));
    assert!(state.frosted_wallpaper_handle().is_some());
    assert!(
        state.refresh_appearance_runtime(true).is_none(),
        "subsequent refresh should reuse cached frosted wallpaper"
    );

    // Verify desktop-assets icon overrides synced cleanly:
    // custom SVG takes priority on composer.send (Icon::ArrowUp), while feather family covers other slots.
    let active_overrides = active_icon_overrides();
    assert_eq!(active_overrides.family(), Some("feather"));
    assert!(active_overrides.slot_handles().contains_key(&Icon::ArrowUp));

    let expected_custom_send = svg::Handle::from_memory(CUSTOM_SEND_SVG.to_vec());
    assert_eq!(get_icon(Icon::ArrowUp), expected_custom_send);
    assert_ne!(get_icon(Icon::ArrowUp), default_send);

    let feather_search = get_named_icon_svg("feather", "search").expect("feather/search exists");
    assert_eq!(get_icon(Icon::Search), feather_search);
    assert_ne!(get_icon(Icon::Search), default_search);
}

#[test]
fn e2e_all_30_bundled_presets_resolve_glass_and_icons_cleanly() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let _guard = E2eAppearanceGuard::acquire(Some(themes_root.clone()));

    let report = ensure_bundled_presets(&themes_root).expect("seed all bundled presets");
    let preset_ids = list_bundled_preset_ids();
    assert_eq!(preset_ids.len(), 64, "expected exactly 64 bundled presets");
    assert_eq!(report.seeded.len(), 64, "all 64 bundled presets must seed on fresh root");
    for expected_id in [
        OBSIDIAN_GLASS_THEME_ID,
        PORCELAIN_GLASS_THEME_ID,
        WINDOWS_XP_BLISS_THEME_ID,
        WINDOWS_XP_BLISS_DARK_THEME_ID,
        WINDOWS_XP_CLASSIC_THEME_ID,
        WINDOWS_XP_CLASSIC_DARK_THEME_ID,
        WINDOWS_7_AERO_THEME_ID,
        WINDOWS_7_AERO_DARK_THEME_ID,
        WINDOWS_7_GLASS_THEME_ID,
        WINDOWS_7_GLASS_DARK_THEME_ID,
        QQ_2009_THEME_ID,
        QQ_2009_DARK_THEME_ID,
        WECHAT_THEME_ID,
        WECHAT_DARK_THEME_ID,
        CROSSFIRE_THEME_ID,
        CROSSFIRE_DARK_THEME_ID,
        QQ_SPEED_THEME_ID,
        QQ_SPEED_DARK_THEME_ID,
        NEED_FOR_SPEED_THEME_ID,
        NEED_FOR_SPEED_DARK_THEME_ID,
        AVA_WARFARE_THEME_ID,
        AVA_WARFARE_DARK_THEME_ID,
        HONOR_OF_KINGS_THEME_ID,
        HONOR_OF_KINGS_DARK_THEME_ID,
        DOTA1_ANCIENTS_THEME_ID,
        DOTA1_ANCIENTS_DARK_THEME_ID,
        DOTA2_MAP_THEME_ID,
        DOTA2_MAP_DARK_THEME_ID,
        QQ_XUANWU_THEME_ID,
        AUDITION_THEME_ID,
        QQ_XUANWU_DARK_THEME_ID,
        AUDITION_DARK_THEME_ID,
        COUNTER_STRIKE_THEME_ID,
        COUNTER_STRIKE_DARK_THEME_ID,
        TTPLAYER_CLASSIC_THEME_ID,
        TTPLAYER_CLASSIC_DARK_THEME_ID,
    ] {
        assert!(preset_ids.iter().any(|id| id == expected_id), "missing `{expected_id}`");
    }

    let store = ThemeStore::new(&themes_root);
    let mut state = State::new(&AppSystemSettingsConfig {
        app_theme: "Light".into(),
        visual_quality_mode: VisualQualityMode::Ultra,
        window_backdrop_mode: WindowBackdropMode::FollowTheme,
        ambient_glow_enabled: true,
        ..Default::default()
    });

    for preset_id in &preset_ids {
        let definition = store
            .load(preset_id)
            .unwrap_or_else(|err| panic!("failed to load bundled preset `{preset_id}`: {err}"));
        definition
            .validate()
            .unwrap_or_else(|err| panic!("bundled preset `{preset_id}` failed validation: {err}"));

        let iced_theme = to_iced_theme(&definition)
            .unwrap_or_else(|err| panic!("failed to convert preset `{preset_id}`: {err}"));
        let palette = iced_theme.palette();
        let contrast = palette.text.relative_contrast(palette.background);
        assert!(
            contrast >= 4.5,
            "bundled preset `{preset_id}` text/background contrast {contrast:.2}:1 < 4.5:1"
        );

        let expected_glass_style = definition
            .chrome
            .glass_style
            .unwrap_or_else(|| panic!("bundled preset `{preset_id}` missing glass_style"));
        let expected_icon_family = definition
            .icons
            .family
            .as_deref()
            .unwrap_or_else(|| panic!("bundled preset `{preset_id}` missing icons.family"));

        let config_key = format!("custom:{preset_id}");
        assert!(
            state.apply_app_theme(&config_key, None, Some(&store)),
            "apply_app_theme must succeed for `{config_key}`"
        );
        let _ = state.refresh_appearance_runtime(true);

        assert_eq!(state.active_custom_theme_id.as_deref(), Some(preset_id.as_str()));
        let skin = state
            .active_theme_skin
            .as_ref()
            .unwrap_or_else(|| panic!("missing ActiveThemeSkin for `{preset_id}`"));
        assert_eq!(
            state.glass_tokens.glass_style, expected_glass_style,
            "resolved glass_style mismatch for `{preset_id}`"
        );
        let (style, backdrop) = if preset_id == WINDOWS_XP_CLASSIC_THEME_ID {
            (GlassStyle::Solid, WindowBackdropPreference::None)
        } else {
            (GlassStyle::Liquid, WindowBackdropPreference::LiquidGlass)
        };
        assert_eq!(state.glass_tokens.glass_style, style, "{preset_id}");
        assert_eq!(state.requested_window_backdrop(true), backdrop, "{preset_id}");
        if definition.assets.background.is_some() {
            assert!(
                skin.background_path.as_ref().is_some_and(|p| p.is_file()),
                "preset `{preset_id}` background file must exist"
            );
        }
        if definition.assets.sidebar_bg.is_some() {
            assert!(
                state.sidebar_bg_handle.is_some(),
                "preset `{preset_id}` sidebar_bg_handle must load"
            );
        }
        if definition.assets.composer_rim_texture.is_some() {
            assert!(
                state.rim_texture_handle.is_some(),
                "preset `{preset_id}` rim_texture_handle must load"
            );
        }

        assert_eq!(
            active_icon_overrides().family(),
            Some(expected_icon_family),
            "preset `{preset_id}` failed to sync desktop-assets icon family"
        );
        for icon in [Icon::Home, Icon::LayoutSidebar, Icon::Search, Icon::ArrowUp, Icon::Gear] {
            let _ = get_icon(icon);
        }
    }
}

#[test]
fn e2e_obsidian_and_porcelain_pair_switches_with_color_scheme() {
    let temp = tempfile::tempdir().expect("tempdir");
    let themes_root = temp.path().join("themes");
    let _guard = E2eAppearanceGuard::acquire(Some(themes_root.clone()));

    ensure_bundled_presets(&themes_root).expect("seed bundled presets");

    let obsidian_key = format!("custom:{OBSIDIAN_GLASS_THEME_ID}");
    let porcelain_key = format!("custom:{PORCELAIN_GLASS_THEME_ID}");
    let pair = theme_pair(&obsidian_key).expect("obsidian-glass must have a light/dark pair");
    assert_eq!(pair.dark, obsidian_key);
    assert_eq!(pair.light, porcelain_key);
    assert_eq!(
        theme_pair(&porcelain_key).map(|p| (p.light, p.dark)),
        Some((pair.light, pair.dark))
    );

    let mut state = State::new(&AppSystemSettingsConfig {
        app_theme: obsidian_key.clone(),
        app_color_scheme: Some(AppColorScheme::System),
        visual_quality_mode: VisualQualityMode::Ultra,
        window_backdrop_mode: WindowBackdropMode::FollowTheme,
        ambient_glow_enabled: true,
        ..Default::default()
    });

    // System Dark -> obsidian-glass, System Light -> porcelain-glass, and back to Dark.
    assert!(state.system_mode_changed(Mode::Dark));
    assert_eq!(state.active_custom_theme_id.as_deref(), Some(OBSIDIAN_GLASS_THEME_ID));
    assert!(state.app_theme.extended_palette().is_dark);
    assert!(state.glass_tokens.is_dark);
    assert_eq!(state.glass_tokens.glass_style, GlassStyle::Liquid);

    assert!(state.system_mode_changed(Mode::Light));
    assert_eq!(state.active_custom_theme_id.as_deref(), Some(PORCELAIN_GLASS_THEME_ID));
    assert!(!state.app_theme.extended_palette().is_dark);
    assert!(!state.glass_tokens.is_dark);
    assert_eq!(state.glass_tokens.glass_style, GlassStyle::Liquid);

    assert!(state.system_mode_changed(Mode::Dark));
    assert_eq!(state.active_custom_theme_id.as_deref(), Some(OBSIDIAN_GLASS_THEME_ID));
    assert!(state.app_theme.extended_palette().is_dark);

    // Manual color scheme switches follow the same obsidian <-> porcelain pair.
    assert!(state.set_scheme(AppColorScheme::Light));
    assert_eq!(state.active_custom_theme_id.as_deref(), Some(PORCELAIN_GLASS_THEME_ID));
    assert!(!state.app_theme.extended_palette().is_dark);

    assert!(state.set_scheme(AppColorScheme::Dark));
    assert_eq!(state.active_custom_theme_id.as_deref(), Some(OBSIDIAN_GLASS_THEME_ID));
    assert!(state.app_theme.extended_palette().is_dark);

    // Verify Ultra + native liquid glass activates blur, ambient glow, and translucent canvas.
    let pending_key = state
        .refresh_appearance_runtime(true)
        .expect("obsidian-glass ultra must request frosted wallpaper");
    assert!(state.native_backdrop_active);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::LiquidGlass);
    assert_eq!(state.glass_tokens.effective_blur_radius_px, 24);
    assert_eq!(state.glass_tokens.effective_ambient_glow, AmbientGlowStyle::FrostStardust);
    assert!(state.glass_tokens.canvas_bg.a < 1.0);

    let frosted = prepare_frosted_wallpaper(&frosted_cache_dir(&themes_root), &pending_key)
        .expect("prepare obsidian-glass frosted wallpaper");
    assert!(frosted.cache_path.is_file());
    assert!(state.set_frosted_wallpaper_ready(pending_key.clone(), frosted.handle));
    assert!(state.frosted_wallpaper_handle().is_some());

    // Switching to ReducedTransparency must converge blur, ambient glow, and native backdrop to off.
    assert!(state.set_visual_quality_mode(VisualQualityMode::ReducedTransparency, true).is_none());
    assert!(!state.native_backdrop_active);
    assert_eq!(state.requested_window_backdrop(true), WindowBackdropPreference::None);
    assert_eq!(state.glass_tokens.effective_blur_radius_px, 0);
    assert_eq!(state.glass_tokens.effective_ambient_glow, AmbientGlowStyle::None);
    assert_eq!(state.glass_tokens.canvas_bg.a, 1.0);
    assert!(state.glass_tokens.sidebar_bg.a >= 0.96);
    assert!(state.glass_tokens.topbar_bg.a >= 0.96);
    assert!(state.frosted_wallpaper.is_none());
    assert!(
        !state.set_frosted_wallpaper_ready(
            pending_key,
            image::Handle::from_rgba(1, 1, vec![0, 0, 0, 255]),
        ),
        "stale frosted results must be rejected under ReducedTransparency"
    );
}
