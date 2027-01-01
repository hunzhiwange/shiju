use iced::theme::{Palette, palette};
use iced::{Color, Theme};

use super::super::{ActiveThemeSkin, ThemeChrome};
use super::{adapt_theme, palette_for_mode, theme_pair};

#[test]
fn flagship_obsidian_and_porcelain_glass_pair_switches_both_ways() {
    let from_dark =
        theme_pair("custom:obsidian-glass").expect("obsidian-glass must belong to a theme pair");
    let from_light =
        theme_pair("custom:porcelain-glass").expect("porcelain-glass must belong to a theme pair");

    assert_eq!(from_dark.name, "Obsidian Glass");
    assert_eq!(from_light.name, "Obsidian Glass");
    assert_eq!(from_dark.variant(false), "custom:porcelain-glass");
    assert_eq!(from_dark.variant(true), "custom:obsidian-glass");
    assert_eq!(from_light.variant(true), "custom:obsidian-glass");
    assert_eq!(from_light.variant(false), "custom:porcelain-glass");
}

#[test]
fn builtin_and_tahoe_pairs_resolve_and_unpaired_returns_none() {
    let tahoe = theme_pair("custom:tahoe-light").expect("tahoe pair");
    assert_eq!(tahoe.name, "Tahoe");
    assert_eq!(tahoe.variant(true), "custom:tahoe-dark");
    assert_eq!(tahoe.variant(false), "custom:tahoe-light");

    let xp = theme_pair("custom:windows-xp-bliss").expect("windows xp bliss pair");
    assert_eq!(xp.name, "Windows XP 蓝天白云");
    assert_eq!(xp.variant(false), "custom:windows-xp-bliss");
    assert_eq!(xp.variant(true), "custom:windows-xp-bliss-dark");
    assert_eq!(
        theme_pair("custom:windows-xp-bliss-dark").map(|pair| (pair.light, pair.dark)),
        Some(("custom:windows-xp-bliss", "custom:windows-xp-bliss-dark"))
    );

    let win7 = theme_pair("custom:windows-7-aero").expect("windows 7 aero pair");
    assert_eq!(win7.name, "Windows 7 琉璃晴空");
    assert_eq!(win7.variant(false), "custom:windows-7-aero");
    assert_eq!(win7.variant(true), "custom:windows-7-aero-dark");
    assert_eq!(
        theme_pair("custom:windows-7-aero-dark").map(|pair| (pair.light, pair.dark)),
        Some(("custom:windows-7-aero", "custom:windows-7-aero-dark"))
    );

    let glass = theme_pair("custom:windows-7-glass").expect("windows 7 glass pair");
    assert_eq!(glass.name, "Windows 7 透明玻璃");
    assert_eq!(glass.variant(true), "custom:windows-7-glass-dark");
    assert_eq!(
        theme_pair(glass.dark).map(|pair| pair.light),
        Some("custom:windows-7-glass")
    );

    let qq = theme_pair("custom:qq-2009").expect("qq 2009 pair");
    assert_eq!(qq.name, "QQ 2009");
    assert_eq!(qq.variant(false), "custom:qq-2009");
    assert_eq!(qq.variant(true), "custom:qq-2009-dark");
    assert_eq!(
        theme_pair("custom:qq-2009-dark").map(|pair| (pair.light, pair.dark)),
        Some(("custom:qq-2009", "custom:qq-2009-dark"))
    );

    for (expected_name, light, dark) in [
        ("Windows XP 经典版", "custom:windows-xp-classic", "custom:windows-xp-classic-dark"),
        ("微信", "custom:wechat", "custom:wechat-dark"),
        ("穿越火线", "custom:crossfire", "custom:crossfire-dark"),
        ("QQ飞车", "custom:qq-speed", "custom:qq-speed-dark"),
        ("极品飞车", "custom:need-for-speed", "custom:need-for-speed-dark"),
        ("战地之王", "custom:ava-warfare", "custom:ava-warfare-dark"),
        ("王者荣耀 王者峡谷", "custom:honor-of-kings", "custom:honor-of-kings-dark"),
        ("王者荣耀 KPL 夏季赛", "custom:fei-penta", "custom:fei-penta-dark"),
        ("dota1 远古遗迹", "custom:dota1-ancients", "custom:dota1-ancients-dark"),
        ("Dota 2 辉夜地图", "custom:dota2-map", "custom:dota2-map-dark"),
        ("QQ炫舞", "custom:qq-xuanwu", "custom:qq-xuanwu-dark"),
        ("劲舞团", "custom:audition", "custom:audition-dark"),
        ("反恐精英 CS", "custom:counter-strike", "custom:counter-strike-dark"),
        ("千千静听", "custom:ttplayer-classic", "custom:ttplayer-classic-dark"),
    ] {
        let pair = theme_pair(light).unwrap_or_else(|| panic!("missing pair for `{light}`"));
        assert_eq!(pair.name, expected_name);
        assert_eq!(pair.variant(false), light);
        assert_eq!(pair.variant(true), dark);
        assert_eq!(
            theme_pair(dark).map(|p| (p.name, p.light, p.dark)),
            Some((expected_name, light, dark))
        );
    }

    let iced_pair = theme_pair("Dark").expect("iced pair");
    assert_eq!(iced_pair.variant(false), "Light");
    assert_eq!(iced_pair.variant(true), "Dark");

    assert!(theme_pair("custom:shiju").is_none());
    assert!(theme_pair("custom:unknown-theme").is_none());
}

#[test]
fn palette_for_mode_preserves_matching_side_and_keeps_opposite_side_readable() {
    let source = Palette {
        background: Color::from_rgb8(0x09, 0x09, 0x0b),
        text: Color::from_rgb8(0xf1, 0xf3, 0xf8),
        primary: Color::from_rgb8(0x6e, 0xa8, 0xff),
        success: Color::from_rgb8(0x4a, 0xde, 0x80),
        warning: Color::from_rgb8(0xf5, 0xb9, 0x5b),
        danger: Color::from_rgb8(0xf8, 0x71, 0x71),
    };

    assert_eq!(palette_for_mode(source, true), source);

    let light = palette_for_mode(source, false);
    assert!(!palette::is_dark(light.background));
    assert!(light.text.relative_contrast(light.background) >= 4.5);
    assert!(light.primary.relative_contrast(light.background) >= 4.5);
}

#[test]
fn adapt_theme_raises_wallpaper_scrim_when_flipping_polarity() {
    let mut theme = Theme::custom(
        "Obsidian Glass".to_string(),
        Palette {
            background: Color::from_rgb8(0x09, 0x09, 0x0b),
            text: Color::from_rgb8(0xf1, 0xf3, 0xf8),
            primary: Color::from_rgb8(0x6e, 0xa8, 0xff),
            success: Color::from_rgb8(0x4a, 0xde, 0x80),
            warning: Color::from_rgb8(0xf5, 0xb9, 0x5b),
            danger: Color::from_rgb8(0xf8, 0x71, 0x71),
        },
    );
    let mut skin = ActiveThemeSkin {
        theme_id: "obsidian-glass".to_string(),
        background_path: Some(std::path::PathBuf::from("background.webp")),
        chrome: ThemeChrome {
            panel_alpha: Some(190),
            sidebar_alpha: Some(195),
            topbar_alpha: Some(185),
            chat_body_alpha: Some(192),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    };

    adapt_theme(&mut theme, Some(&mut skin), false);

    assert!(!theme.extended_palette().is_dark);
    assert!(skin.chrome.panel_alpha.unwrap_or_default() >= 224);
    assert!(skin.chrome.sidebar_alpha.unwrap_or_default() >= 224);
    assert!(skin.chrome.topbar_alpha.unwrap_or_default() >= 224);
    assert!(skin.chrome.chat_body_alpha.unwrap_or_default() >= 224);
}
