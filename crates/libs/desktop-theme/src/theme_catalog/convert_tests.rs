use iced::theme::Palette;
use iced::{Color, Theme};

use super::{
    ThemeAssets, ThemeChrome, ThemeDefinition, ThemeIcons, ThemePaletteHex, to_iced_theme,
};

#[test]
fn theme_definition_to_iced_theme_uses_custom_palette() {
    let definition = ThemeDefinition {
        id: "mint-night".to_string(),
        name: "Mint Night".to_string(),
        tagline: None,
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
    };

    let theme = to_iced_theme(&definition).expect("convert");
    assert!(matches!(theme, Theme::Custom(_)));
    assert_eq!(theme.to_string(), "Mint Night");

    let palette = theme.palette();
    assert_eq!(
        palette,
        Palette {
            background: Color::from_rgb8(0x0b, 0x12, 0x20),
            text: Color::from_rgb8(0xe2, 0xe8, 0xf0),
            primary: Color::from_rgb8(0x34, 0xd3, 0x99),
            success: Color::from_rgb8(0x22, 0xc5, 0x5e),
            warning: Color::from_rgb8(0xf5, 0x9e, 0x0b),
            danger: Color::from_rgb8(0xef, 0x44, 0x44),
        }
    );
}

#[test]
fn generated_variants_keep_readable_text_and_accents_in_both_directions() {
    use super::{ThemeStore, ensure_bundled_presets, palette_for_mode};
    use iced::theme::palette::is_dark;

    let root = tempfile::tempdir().unwrap();
    ensure_bundled_presets(root.path()).unwrap();
    let mut themes = Theme::ALL.to_vec();
    for definition in ThemeStore::new(root.path()).list().unwrap() {
        themes.push(to_iced_theme(&definition).unwrap());
    }
    for theme in themes {
        let source = theme.palette();
        let dark = is_dark(source.background);
        assert_eq!(palette_for_mode(source, dark), source);
        let other = palette_for_mode(source, !dark);
        assert_ne!(is_dark(other.background), dark, "{theme}");
        for color in [other.text, other.primary, other.success, other.warning, other.danger] {
            assert!(color.relative_contrast(other.background) >= 4.5, "{theme} {color:?}");
            if theme.to_string() == "Monochrome" {
                assert_eq!(color.r, color.g);
                assert_eq!(color.g, color.b);
            }
        }
    }
}

#[test]
fn adapt_theme_uses_obsidian_dark_ladder_and_soft_hairline_borders() {
    use super::{ActiveThemeSkin, adapt_theme};

    let mut theme = Theme::Light;
    let mut skin = ActiveThemeSkin {
        theme_id: "light-source".to_string(),
        chrome: ThemeChrome {
            panel_bg: Some("#ffffff".to_string()),
            panel_border: Some("#cbd5e1".to_string()),
            input_bg: Some("#f8fafc".to_string()),
            input_border: Some("#cbd5e1".to_string()),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    };

    adapt_theme(&mut theme, Some(&mut skin), true);
    let dark_bg = theme.palette().background;
    assert!(
        dark_bg.r < 0.12 && dark_bg.g < 0.12 && dark_bg.b < 0.14,
        "adapted dark background should stay deep obsidian, got {dark_bg:?}"
    );
    let border_hex = skin.chrome.panel_border.as_deref().expect("panel_border");
    let border = super::model::parse_rrggbb(border_hex).expect("valid border hex");
    assert!(
        (border.r - dark_bg.r).abs() < 0.12,
        "adapted dark hairline border should be subtle rather than harsh bright gray: bg={dark_bg:?}, border={border:?}"
    );
}
