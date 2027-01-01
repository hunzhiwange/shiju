use std::path::PathBuf;

use config_ui::VisualQualityMode;
use iced::{Color, Theme};
use theme_model::{AmbientGlowStyle, ChromeDensity, GlassStyle, ThemeChrome};

use super::{BALANCED_MAX_BLUR_RADIUS_PX, resolve_glass_tokens};
use crate::theme_catalog::ActiveThemeSkin;

fn skin_with_chrome(chrome: ThemeChrome, with_wallpaper: bool) -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: "test-glass".to_string(),
        background_path: with_wallpaper.then(|| PathBuf::from("/tmp/test-wallpaper.webp")),
        chrome,
        ..ActiveThemeSkin::default()
    }
}

#[test]
fn obsidian_dark_produces_deep_canvas_subtle_sidebar_and_frost_specular() {
    let skin = skin_with_chrome(
        ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            blur_radius_px: Some(24),
            specular_intensity: Some(78),
            hairline_alpha: Some(9),
            ambient_glow: Some(AmbientGlowStyle::FrostStardust),
            chrome_density: Some(ChromeDensity::Minimal),
            sidebar_fade_px: Some(42),
            ..ThemeChrome::default()
        },
        true,
    );

    let tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&skin), VisualQualityMode::Ultra, false, true);

    assert!(tokens.is_dark);
    assert_eq!(tokens.glass_style, GlassStyle::Obsidian);
    assert_eq!(tokens.quality_mode, VisualQualityMode::Ultra);
    assert_eq!(tokens.chrome_density, ChromeDensity::Minimal);
    assert_eq!(tokens.effective_blur_radius_px, 24);
    assert_eq!(tokens.effective_ambient_glow, AmbientGlowStyle::FrostStardust);
    assert_eq!(tokens.sidebar_fade_px, 42.0);

    // Obsidian canvas should remain deep near-black, with sidebar only subtly elevated.
    assert!(tokens.canvas_bg.r < 0.10 && tokens.canvas_bg.g < 0.10 && tokens.canvas_bg.b < 0.12);
    assert!(tokens.sidebar_bg.r > tokens.canvas_bg.r);
    assert!(tokens.glass_card_top.r > tokens.glass_card_bottom.r);
    assert!(tokens.composer_bg_top.r > tokens.composer_bg_bottom.r);

    // Hairline should be delicate ~9% white; specular top should be cool frost-white.
    assert!((tokens.hairline.a - 0.09).abs() < 1e-4);
    assert_eq!(tokens.hairline.r, 1.0);
    assert!(tokens.specular_top.a > 0.25);
    assert!(tokens.specular_top.b >= tokens.specular_top.r);
    assert!(tokens.text_subtle.a >= 0.35 && tokens.text_subtle.a <= 0.42);
}

#[test]
fn liquid_and_frosted_styles_adapt_to_wallpaper_and_native_backdrop() {
    let liquid_skin = skin_with_chrome(
        ThemeChrome {
            glass_style: Some(GlassStyle::Liquid),
            blur_radius_px: Some(28),
            ambient_glow: Some(AmbientGlowStyle::Aurora),
            ..ThemeChrome::default()
        },
        true,
    );
    let liquid = resolve_glass_tokens(
        &Theme::Light,
        Some(&liquid_skin),
        VisualQualityMode::Ultra,
        true,
        true,
    );
    assert!(!liquid.is_dark);
    assert_eq!(liquid.glass_style, GlassStyle::Liquid);
    assert_eq!(liquid.effective_blur_radius_px, 28);
    assert_eq!(liquid.effective_ambient_glow, AmbientGlowStyle::Aurora);
    assert!(liquid.canvas_bg.a < 0.75, "native backdrop should allow canvas translucency");
    assert!(liquid.sidebar_bg.a < 0.75);
    assert!(liquid.topbar_bg.a < 0.75);
    assert!(liquid.hairline.r < 0.2, "light mode hairline should use deep ink");

    let frosted_skin = skin_with_chrome(
        ThemeChrome { glass_style: Some(GlassStyle::Frosted), ..ThemeChrome::default() },
        true,
    );
    let frosted = resolve_glass_tokens(
        &Theme::Dark,
        Some(&frosted_skin),
        VisualQualityMode::Ultra,
        false,
        true,
    );
    assert_eq!(frosted.glass_style, GlassStyle::Frosted);
    assert_eq!(frosted.effective_blur_radius_px, 20);
    assert_eq!(frosted.canvas_bg.a, 1.0, "without native backdrop canvas must stay opaque");
    assert!(frosted.glass_card_top.a < 0.90, "frosted card over wallpaper should be translucent");
}

#[test]
fn default_skinless_theme_enables_liquid_glass_tokens() {
    let balanced =
        resolve_glass_tokens(&Theme::Light, None, VisualQualityMode::Balanced, true, true);
    assert_eq!(balanced.glass_style, GlassStyle::Liquid);
    assert_eq!(balanced.effective_blur_radius_px, BALANCED_MAX_BLUR_RADIUS_PX);
    assert_eq!(balanced.effective_ambient_glow, AmbientGlowStyle::Subtle);
    assert!(balanced.canvas_bg.a < 0.75);
    assert!(balanced.sidebar_bg.a < 0.75);
    assert!(balanced.topbar_bg.a < 0.75);
    assert!(balanced.specular_top.a > 0.25);

    let ultra_dark =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Ultra, false, true);
    assert_eq!(ultra_dark.glass_style, GlassStyle::Liquid);
    assert_eq!(ultra_dark.effective_blur_radius_px, 28);
    assert_eq!(ultra_dark.effective_ambient_glow, AmbientGlowStyle::Subtle);
    assert_eq!(ultra_dark.canvas_bg.a, 1.0);
    assert!(ultra_dark.specular_top.a > 0.25);
}

#[test]
fn solid_style_without_wallpaper_stays_opaque_and_clean() {
    let solid_skin = skin_with_chrome(
        ThemeChrome { glass_style: Some(GlassStyle::Solid), ..ThemeChrome::default() },
        false,
    );
    let tokens = resolve_glass_tokens(
        &Theme::Light,
        Some(&solid_skin),
        VisualQualityMode::Balanced,
        false,
        true,
    );

    assert_eq!(tokens.glass_style, GlassStyle::Solid);
    assert_eq!(tokens.effective_blur_radius_px, 0);
    assert_eq!(tokens.effective_ambient_glow, AmbientGlowStyle::None);
    assert_eq!(tokens.canvas_bg.a, 1.0);
    assert_eq!(tokens.sidebar_bg.a, 1.0);
    assert_eq!(tokens.topbar_bg.a, 1.0);
    assert_eq!(tokens.glass_card_top.a, 1.0);
    assert_eq!(tokens.composer_bg_top.a, 1.0);
    assert_eq!(tokens.elevated_bg.a, 1.0);
    assert_eq!(tokens.specular_top, Color::TRANSPARENT);
    assert_eq!(tokens.inner_highlight, Color::TRANSPARENT);
    assert!(
        tokens.sidebar_bg.r > 0.94 && tokens.sidebar_bg.g > 0.94 && tokens.sidebar_bg.b > 0.95,
        "light solid sidebar should stay bright porcelain rather than muddy gray"
    );
}

#[test]
fn reduced_transparency_zeroes_blur_and_glow_and_forces_opaque_surfaces() {
    let skin = skin_with_chrome(
        ThemeChrome {
            glass_style: Some(GlassStyle::Liquid),
            blur_radius_px: Some(36),
            specular_intensity: Some(90),
            hairline_alpha: Some(6),
            ambient_glow: Some(AmbientGlowStyle::Aurora),
            panel_alpha: Some(120),
            sidebar_alpha: Some(110),
            topbar_alpha: Some(100),
            modal_alpha: Some(140),
            ..ThemeChrome::default()
        },
        true,
    );

    let tokens = resolve_glass_tokens(
        &Theme::Dark,
        Some(&skin),
        VisualQualityMode::ReducedTransparency,
        true,
        true,
    );

    assert_eq!(tokens.quality_mode, VisualQualityMode::ReducedTransparency);
    assert_eq!(tokens.effective_blur_radius_px, 0);
    assert_eq!(tokens.effective_ambient_glow, AmbientGlowStyle::None);
    assert_eq!(tokens.canvas_bg.a, 1.0, "reduced transparency must disable window translucency");
    assert!(tokens.sidebar_bg.a >= 0.96);
    assert!(tokens.topbar_bg.a >= 0.96);
    assert!(tokens.glass_card_top.a >= 0.96);
    assert!(tokens.glass_card_bottom.a >= 0.96);
    assert!(tokens.composer_bg_top.a >= 0.96);
    assert!(tokens.composer_bg_bottom.a >= 0.96);
    assert!(tokens.elevated_bg.a >= 0.96);
    assert!(tokens.hairline.a >= 0.16, "reduced transparency should raise border contrast");
    assert!(tokens.specular_top.a < 0.10, "reduced transparency should tone down specular glare");
}

#[test]
fn balanced_quality_caps_blur_radius_and_ambient_toggle_gates_glow() {
    let skin = skin_with_chrome(
        ThemeChrome {
            glass_style: Some(GlassStyle::Liquid),
            blur_radius_px: Some(38),
            ambient_glow: Some(AmbientGlowStyle::Subtle),
            ..ThemeChrome::default()
        },
        true,
    );

    let balanced =
        resolve_glass_tokens(&Theme::Dark, Some(&skin), VisualQualityMode::Balanced, false, true);
    assert_eq!(balanced.effective_blur_radius_px, BALANCED_MAX_BLUR_RADIUS_PX);
    assert_eq!(balanced.effective_ambient_glow, AmbientGlowStyle::Subtle);

    let glow_off =
        resolve_glass_tokens(&Theme::Dark, Some(&skin), VisualQualityMode::Ultra, false, false);
    assert_eq!(glow_off.effective_blur_radius_px, 38);
    assert_eq!(glow_off.effective_ambient_glow, AmbientGlowStyle::None);
}

#[test]
fn specular_zero_turns_off_specular_and_uses_hairline_for_composer_rim() {
    let skin = skin_with_chrome(
        ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            specular_intensity: Some(0),
            hairline_alpha: Some(8),
            ..ThemeChrome::default()
        },
        false,
    );

    let tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&skin), VisualQualityMode::Ultra, false, true);

    assert_eq!(tokens.specular_top, Color::TRANSPARENT);
    assert_eq!(tokens.inner_highlight, Color::TRANSPARENT);
    assert_eq!(tokens.composer_rim_top, tokens.hairline);
    assert_eq!(tokens.composer_rim_side, tokens.hairline);
}

#[test]
fn chrome_radius_and_density_scale_geometry() {
    let compact_skin = skin_with_chrome(
        ThemeChrome { chrome_density: Some(ChromeDensity::Compact), ..ThemeChrome::default() },
        false,
    );
    let compact = resolve_glass_tokens(
        &Theme::Dark,
        Some(&compact_skin),
        VisualQualityMode::Balanced,
        false,
        true,
    );
    assert_eq!(compact.radius_md, 8.0);
    assert_eq!(compact.sidebar_fade_px, 28.0);

    let custom_radius_skin = skin_with_chrome(
        ThemeChrome {
            radius_px: Some(14),
            panel_bg: Some("#112233".to_string()),
            input_bg: Some("#1a2b3c".to_string()),
            ..ThemeChrome::default()
        },
        false,
    );
    let custom = resolve_glass_tokens(
        &Theme::Dark,
        Some(&custom_radius_skin),
        VisualQualityMode::Balanced,
        false,
        true,
    );
    assert_eq!(custom.radius_sm, 11.0);
    assert_eq!(custom.radius_md, 14.0);
    assert_eq!(custom.radius_lg, 18.0);
    assert_eq!(custom.radius_composer, 22.0);
    assert_eq!(Color { a: 1.0, ..custom.glass_card_bottom }, Color::from_rgb8(0x11, 0x22, 0x33));
    assert_eq!(Color { a: 1.0, ..custom.composer_bg_bottom }, Color::from_rgb8(0x1a, 0x2b, 0x3c));
}

#[test]
fn transparent_control_backgrounds_survive_wallpaper_and_glass_gradients() {
    let skin = skin_with_chrome(
        ThemeChrome {
            panel_bg: Some("#11223300".into()),
            input_bg: Some("#44556600".into()),
            panel_alpha: Some(220),
            ..ThemeChrome::default()
        },
        true,
    );
    for theme in [Theme::Light, Theme::Dark] {
        let tokens =
            resolve_glass_tokens(&theme, Some(&skin), VisualQualityMode::Ultra, false, true);
        assert_eq!(tokens.glass_card_top.a, 0.0);
        assert_eq!(tokens.glass_card_bottom.a, 0.0);
        assert_eq!(tokens.composer_bg_top.a, 0.0);
        assert_eq!(tokens.composer_bg_bottom.a, 0.0);
    }
}
