use super::{
    color_luminance, resolve_preedit_background, resolve_preedit_text,
};
use crate::core::{Color, theme};

#[test]
fn transparent_window_in_xp_light_theme_uses_opaque_light_preedit_background() {
    let xp_theme_bg = Color::from_rgb8(0xf5, 0xf6, 0xf8);
    let xp_text = Color::from_rgb8(0x0b, 0x1a, 0x33);

    let text = resolve_preedit_text(xp_text, xp_text, theme::Mode::Light);
    let bg = resolve_preedit_background(
        Color::TRANSPARENT,
        xp_theme_bg,
        text,
        theme::Mode::Light,
    );

    assert_eq!(text, xp_text);
    assert_eq!(bg, xp_theme_bg);
    assert!((color_luminance(bg) - color_luminance(text)).abs() > 0.7);
}

#[test]
fn transparent_window_in_dark_theme_uses_opaque_dark_preedit_background() {
    let xp_dark_bg = Color::from_rgb8(0x0d, 0x15, 0x26);
    let xp_dark_text = Color::from_rgb8(0xed, 0xf2, 0xfa);

    let text =
        resolve_preedit_text(xp_dark_text, xp_dark_text, theme::Mode::Dark);
    let bg = resolve_preedit_background(
        Color::TRANSPARENT,
        xp_dark_bg,
        text,
        theme::Mode::Dark,
    );

    assert_eq!(text, xp_dark_text);
    assert_eq!(bg, xp_dark_bg);
}

#[test]
fn opaque_window_style_preserves_custom_style_background() {
    let custom_style_bg = Color::from_rgb8(0xff, 0xff, 0xff);
    let theme_bg = Color::from_rgb8(0xf5, 0xf6, 0xf8);
    let text = Color::from_rgb8(0x0b, 0x1a, 0x33);

    let bg = resolve_preedit_background(
        custom_style_bg,
        theme_bg,
        text,
        theme::Mode::Light,
    );

    assert_eq!(bg, custom_style_bg);
}

#[test]
fn fully_transparent_style_and_theme_still_contrast_with_dark_text() {
    let dark_text = Color::from_rgb8(0x0b, 0x1a, 0x33);

    let bg = resolve_preedit_background(
        Color::TRANSPARENT,
        Color::TRANSPARENT,
        dark_text,
        theme::Mode::Dark,
    );

    assert_eq!(bg, theme::Palette::LIGHT.background);
    assert!(color_luminance(bg) > 0.9);
}

#[test]
fn translucent_window_style_composites_over_theme_background() {
    let translucent_white = Color::from_rgba(1.0, 1.0, 1.0, 0.5);
    let theme_bg = Color::from_rgb(0.8, 0.8, 0.8);
    let text = Color::from_rgb8(0x10, 0x10, 0x10);

    let bg = resolve_preedit_background(
        translucent_white,
        theme_bg,
        text,
        theme::Mode::Light,
    );

    assert!((bg.r - 0.9).abs() < 1e-5);
    assert!((bg.g - 0.9).abs() < 1e-5);
    assert!((bg.b - 0.9).abs() < 1e-5);
    assert!((bg.a - 1.0).abs() < 1e-5);
}
