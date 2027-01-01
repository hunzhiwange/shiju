use std::collections::BTreeMap;

use super::super::editor_glass::{apply_glass_preset, glass_style_label};
use super::super::editor_icons::{
    ICON_PICKER_PAGE_SIZE, available_icon_picker_families, clamp_icon_picker_page,
    filtered_named_icons, icon_picker_page_count, icon_picker_page_slice,
};
use super::super::preview::theme_preview_panel;
use super::super::state::{ThemeEditorTab, ThemeGlassPreset};
use super::{
    allocate_unique_theme_id, draft_from_definition, editor_tab_labels, new_theme_draft,
    slugify_theme_id, try_definition_from_draft,
};
use desktop_theme::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, IconStrokeStyle, IconTintMode, ThemeAssets,
    ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex,
    WindowBackdropPreference,
};

fn sample_custom_theme() -> ThemeDefinition {
    ThemeDefinition {
        id: "mint-night".to_string(),
        name: "Mint Night".to_string(),
        tagline: Some("Cool mint accents".to_string()),
        palette: ThemePaletteHex {
            background: "#0b1220".to_string(),
            text: "#e2e8f0".to_string(),
            primary: "#34d399".to_string(),
            success: "#22c55e".to_string(),
            warning: "#f59e0b".to_string(),
            danger: "#ef4444".to_string(),
        },
        assets: ThemeAssets::default(),
        chrome: ThemeChrome::default(),
        icons: ThemeIcons::default(),
    }
}

#[test]
fn slugify_theme_id_produces_valid_id() {
    assert_eq!(slugify_theme_id("Mint Night"), "mint-night");
    assert_eq!(slugify_theme_id("  Cool_Theme!! "), "cool_theme");
}

#[test]
fn allocate_unique_theme_id_appends_suffix_on_conflict() {
    let existing = vec!["mint-night".to_string(), "mint-night-2".to_string()];
    assert_eq!(allocate_unique_theme_id("mint-night", &existing), "mint-night-3");
}

#[test]
fn new_theme_draft_starts_editable_id() {
    let draft = new_theme_draft(&[]);
    assert!(!draft.id_readonly);
    assert!(!draft.id.is_empty());
    assert_eq!(draft.id, "theme");
}

#[test]
fn draft_from_definition_locks_id() {
    let draft = draft_from_definition(&sample_custom_theme());
    assert!(draft.id_readonly);
    assert_eq!(draft.id, "mint-night");
    assert_eq!(draft.name, "Mint Night");
    assert_eq!(draft.primary, "#34d399");
}

#[test]
fn try_definition_from_draft_rejects_invalid_hex() {
    let mut draft = draft_from_definition(&sample_custom_theme());
    draft.primary = "not-a-color".to_string();
    let err = try_definition_from_draft(&draft).expect_err("invalid hex");
    assert!(err.contains("primary") || err.contains("hex") || err.contains("颜色"));
}

#[test]
fn try_definition_from_draft_rejects_empty_name() {
    let mut draft = draft_from_definition(&sample_custom_theme());
    draft.name.clear();
    let err = try_definition_from_draft(&draft).expect_err("empty name");
    assert!(err.contains("名称") || err.to_lowercase().contains("name"));
}

#[test]
fn themes_editor_rejects_invalid_chrome_hex() {
    let mut draft = draft_from_definition(&sample_custom_theme());
    draft.chrome_input_bg = "not-hex".to_string();
    let err = try_definition_from_draft(&draft).expect_err("invalid chrome hex");
    assert!(
        err.contains("input_bg") || err.contains("hex") || err.contains("颜色"),
        "unexpected error: {err}"
    );
}

#[test]
fn try_definition_from_draft_keeps_relative_assets_and_chrome() {
    let mut definition = sample_custom_theme();
    definition.assets.cover = Some("cover.png".to_string());
    definition.chrome.input_bg = Some("#111827".to_string());
    definition.chrome.radius_px = Some(10);

    let draft = draft_from_definition(&definition);
    assert_eq!(draft.cover_relative.as_deref(), Some("cover.png"));
    assert_eq!(draft.chrome_input_bg, "#111827");
    assert_eq!(draft.chrome_radius_px, "10");

    let rebuilt = try_definition_from_draft(&draft).expect("valid draft");
    assert_eq!(rebuilt.assets.cover.as_deref(), Some("cover.png"));
    assert_eq!(rebuilt.chrome.input_bg.as_deref(), Some("#111827"));
    assert_eq!(rebuilt.chrome.radius_px, Some(10));
}

#[test]
fn try_definition_from_draft_keeps_per_zone_image_fit_and_alpha() {
    let mut definition = sample_custom_theme();
    definition.chrome.panel_alpha = Some(200);
    definition.chrome.chat_header_alpha = Some(160);
    definition.chrome.chat_body_alpha = Some(180);
    definition.chrome.chat_input_alpha = Some(220);
    definition.chrome.chat_header_image_fit = Some("contain".to_string());
    definition.chrome.chat_body_image_fit = Some("fill".to_string());
    definition.chrome.chat_input_image_fit = Some("scale_down".to_string());

    let draft = draft_from_definition(&definition);
    assert_eq!(draft.chrome_panel_alpha, "200");
    assert_eq!(draft.chrome_chat_header_alpha, "160");
    assert_eq!(draft.chrome_chat_body_alpha, "180");
    assert_eq!(draft.chrome_chat_input_alpha, "220");
    assert_eq!(draft.chrome_chat_header_image_fit, "contain");
    assert_eq!(draft.chrome_chat_body_image_fit, "fill");
    assert_eq!(draft.chrome_chat_input_image_fit, "scale_down");

    let rebuilt = try_definition_from_draft(&draft).expect("valid draft");
    assert_eq!(rebuilt.chrome.panel_alpha, Some(200));
    assert_eq!(rebuilt.chrome.chat_header_alpha, Some(160));
    assert_eq!(rebuilt.chrome.chat_body_alpha, Some(180));
    assert_eq!(rebuilt.chrome.chat_input_alpha, Some(220));
    assert_eq!(rebuilt.chrome.chat_header_image_fit.as_deref(), Some("contain"));
    assert_eq!(rebuilt.chrome.chat_body_image_fit.as_deref(), Some("fill"));
    assert_eq!(rebuilt.chrome.chat_input_image_fit.as_deref(), Some("scale_down"));
}

#[test]
fn try_definition_from_draft_roundtrips_glass_blend_textures_and_icons() {
    let mut definition = sample_custom_theme();
    definition.assets.sidebar_bg = Some("sidebar_bg.webp".to_string());
    definition.assets.composer_rim_texture = Some("composer_rim_texture.png".to_string());
    definition.chrome.glass_style = Some(GlassStyle::Obsidian);
    definition.chrome.blur_radius_px = Some(28);
    definition.chrome.specular_intensity = Some(78);
    definition.chrome.hairline_alpha = Some(12);
    definition.chrome.ambient_glow = Some(AmbientGlowStyle::FrostStardust);
    definition.chrome.window_backdrop = Some(WindowBackdropPreference::Vibrancy);
    definition.chrome.sidebar_alpha = Some(222);
    definition.chrome.topbar_alpha = Some(216);
    definition.chrome.modal_alpha = Some(238);
    definition.chrome.sidebar_fade_px = Some(32);
    definition.chrome.chrome_density = Some(ChromeDensity::Minimal);
    let mut overrides = BTreeMap::new();
    overrides.insert("composer.send".to_string(), ThemeIconSource::named("feather", "send"));
    overrides.insert("nav.home".to_string(), ThemeIconSource::asset("icons/nav.home.svg"));
    definition.icons = ThemeIcons {
        family: Some("shiju-glass".to_string()),
        stroke_style: Some(IconStrokeStyle::Thin),
        tint_mode: Some(IconTintMode::AdaptiveGlass),
        overrides,
    };

    let draft = draft_from_definition(&definition);
    assert_eq!(draft.sidebar_bg_relative.as_deref(), Some("sidebar_bg.webp"));
    assert_eq!(draft.composer_rim_texture_relative.as_deref(), Some("composer_rim_texture.png"));
    assert_eq!(draft.glass_style, Some(GlassStyle::Obsidian));
    assert_eq!(draft.blur_radius_px, Some(28));
    assert_eq!(draft.specular_intensity, Some(78));
    assert_eq!(draft.hairline_alpha, Some(12));
    assert_eq!(draft.ambient_glow, Some(AmbientGlowStyle::FrostStardust));
    assert_eq!(draft.window_backdrop, Some(WindowBackdropPreference::Vibrancy));
    assert_eq!(draft.sidebar_alpha, Some(222));
    assert_eq!(draft.topbar_alpha, Some(216));
    assert_eq!(draft.modal_alpha, Some(238));
    assert_eq!(draft.sidebar_fade_px, Some(32));
    assert_eq!(draft.chrome_density, Some(ChromeDensity::Minimal));
    assert_eq!(draft.icon_family.as_deref(), Some("shiju-glass"));
    assert_eq!(draft.icon_stroke_style, Some(IconStrokeStyle::Thin));
    assert_eq!(draft.icon_tint_mode, Some(IconTintMode::AdaptiveGlass));
    assert_eq!(draft.icon_overrides.len(), 2);

    let rebuilt = try_definition_from_draft(&draft).expect("valid glass & icons draft");
    assert_eq!(rebuilt, definition);
}

#[test]
fn apply_glass_preset_fills_harmonious_values_for_all_presets() {
    for (preset, expected_style) in [
        (ThemeGlassPreset::ObsidianGlass, GlassStyle::Obsidian),
        (ThemeGlassPreset::LiquidGlass, GlassStyle::Liquid),
        (ThemeGlassPreset::ClassicFrosted, GlassStyle::Frosted),
        (ThemeGlassPreset::SolidMinimal, GlassStyle::Solid),
    ] {
        let mut draft = draft_from_definition(&sample_custom_theme());
        apply_glass_preset(&mut draft, preset);
        assert_eq!(draft.glass_style, Some(expected_style));
        let definition = try_definition_from_draft(&draft).expect("preset must validate");
        assert_eq!(definition.chrome.glass_style, Some(expected_style));
        let label = glass_style_label(
            desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            expected_style,
        );
        assert!(!label.is_empty());
    }
}

#[test]
fn icon_picker_search_filters_and_paginates_within_36_per_page() {
    assert!(ICON_PICKER_PAGE_SIZE <= 36);
    assert_eq!(ICON_PICKER_PAGE_SIZE, 36);

    let families = available_icon_picker_families();
    assert!(families.iter().any(|f| f == "feather"));
    assert!(families.iter().any(|f| f == "bootstrap"));

    let all_feather = filtered_named_icons("feather", "");
    assert!(all_feather.len() > ICON_PICKER_PAGE_SIZE);
    let pages = icon_picker_page_count(all_feather.len());
    assert!(pages >= 2);
    assert_eq!(icon_picker_page_slice(&all_feather, 0).len(), ICON_PICKER_PAGE_SIZE);
    assert_eq!(clamp_icon_picker_page(9999, all_feather.len()), pages - 1);
    assert!(icon_picker_page_slice(&all_feather, 9999).len() <= ICON_PICKER_PAGE_SIZE);

    let arrow_matches = filtered_named_icons("feather", "arrow up");
    assert!(arrow_matches.contains(&"arrow-up"));
    assert!(arrow_matches.iter().all(|name| name.contains("arrow") && name.contains("up")));

    let empty = filtered_named_icons("feather", "definitely-nonexistent-icon-xyz");
    assert!(empty.is_empty());
    assert_eq!(icon_picker_page_count(0), 1);
    assert_eq!(clamp_icon_picker_page(5, 0), 0);
    assert!(icon_picker_page_slice(&empty, 0).is_empty());
}

#[test]
fn theme_preview_panel_builds_for_glass_and_custom_icons() {
    let mut draft = draft_from_definition(&sample_custom_theme());
    apply_glass_preset(&mut draft, ThemeGlassPreset::ObsidianGlass);
    draft.icon_family = Some("shiju-glass".to_string());
    draft
        .icon_overrides
        .insert("composer.send".to_string(), ThemeIconSource::named("feather", "send"));

    for locale in [config_ui::DesktopLocale::SimplifiedChinese, config_ui::DesktopLocale::English] {
        let preview = theme_preview_panel::<()>(locale, &draft);
        std::hint::black_box(preview);
    }
}

#[test]
fn editor_tab_labels_keep_expected_order_and_unique_tabs() {
    let labels = editor_tab_labels();
    assert_eq!(
        labels,
        &[
            ("基本信息", ThemeEditorTab::Basics),
            ("调色板", ThemeEditorTab::Palette),
            ("玻璃与光影", ThemeEditorTab::Glass),
            ("资源", ThemeEditorTab::Assets),
            ("图标定制", ThemeEditorTab::Icons),
            ("控件皮肤", ThemeEditorTab::Chrome),
            ("预览", ThemeEditorTab::Preview),
        ]
    );
    for (_, expected_tab) in labels {
        assert_eq!(labels.iter().filter(|(_, tab)| tab == expected_tab).count(), 1);
    }
}

#[test]
fn cleared_colors_use_defaults_and_transparent_backgrounds_round_trip() {
    let mut draft = draft_from_definition(&sample_custom_theme());
    draft.background = "#ffffff00".into();
    draft.text.clear();
    draft.chrome_input_text = " ".into();
    draft.chrome_input_bg = "#12345680".into();
    draft.chrome_panel_bg = "#11223300".into();

    let saved = try_definition_from_draft(&draft).expect("valid optional colors");
    let theme = desktop_theme::to_iced_theme(&saved).expect("valid theme");
    assert_eq!(theme.palette().background.a, 0.0);
    assert_eq!(theme.palette().text, iced::Theme::Light.palette().text);
    assert_eq!(saved.chrome.input_text, None);
    let reopened = draft_from_definition(&saved);
    assert_eq!(reopened.chrome_input_bg, "#12345680");
    assert_eq!(reopened.chrome_panel_bg, "#11223300");
    assert!(reopened.chrome_input_text.is_empty());
}
