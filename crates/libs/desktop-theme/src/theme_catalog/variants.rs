use iced::theme::{Palette, palette};
use iced::{Color, Theme};

use super::{ActiveThemeSkin, ThemeChrome};

/// These are existing catalog keys. Each side keeps its own assets and edits.
#[derive(Clone, Copy)]
pub struct ThemePair {
    pub name: &'static str,
    pub light: &'static str,
    pub dark: &'static str,
}

impl ThemePair {
    pub fn variant(self, dark: bool) -> &'static str {
        if dark { self.dark } else { self.light }
    }
}

pub fn theme_pair(key: &str) -> Option<ThemePair> {
    const PAIRS: &[ThemePair] = &[
        ThemePair { name: "Iced", light: "Light", dark: "Dark" },
        ThemePair { name: "Solarized", light: "Solarized Light", dark: "Solarized Dark" },
        ThemePair { name: "Gruvbox", light: "Gruvbox Light", dark: "Gruvbox Dark" },
        ThemePair { name: "Catppuccin", light: "Catppuccin Latte", dark: "Catppuccin Mocha" },
        ThemePair { name: "Tokyo Night", light: "Tokyo Night Light", dark: "Tokyo Night" },
        ThemePair { name: "Kanagawa", light: "Kanagawa Lotus", dark: "Kanagawa Wave" },
        ThemePair {
            name: "Obsidian Glass",
            light: "custom:porcelain-glass",
            dark: "custom:obsidian-glass",
        },
        ThemePair { name: "Tahoe", light: "custom:tahoe-light", dark: "custom:tahoe-dark" },
        ThemePair {
            name: "Windows XP 蓝天白云",
            light: "custom:windows-xp-bliss",
            dark: "custom:windows-xp-bliss-dark",
        },
        ThemePair {
            name: "Windows XP 经典版",
            light: "custom:windows-xp-classic",
            dark: "custom:windows-xp-classic-dark",
        },
        ThemePair {
            name: "Windows 7 琉璃晴空",
            light: "custom:windows-7-aero",
            dark: "custom:windows-7-aero-dark",
        },
        ThemePair {
            name: "Windows 7 透明玻璃",
            light: "custom:windows-7-glass",
            dark: "custom:windows-7-glass-dark",
        },
        ThemePair { name: "QQ 2009", light: "custom:qq-2009", dark: "custom:qq-2009-dark" },
        ThemePair { name: "微信", light: "custom:wechat", dark: "custom:wechat-dark" },
        ThemePair {
            name: "穿越火线", light: "custom:crossfire", dark: "custom:crossfire-dark"
        },
        ThemePair { name: "QQ飞车", light: "custom:qq-speed", dark: "custom:qq-speed-dark" },
        ThemePair {
            name: "极品飞车",
            light: "custom:need-for-speed",
            dark: "custom:need-for-speed-dark",
        },
        ThemePair {
            name: "战地之王",
            light: "custom:ava-warfare",
            dark: "custom:ava-warfare-dark",
        },
        ThemePair {
            name: "王者荣耀 王者峡谷",
            light: "custom:honor-of-kings",
            dark: "custom:honor-of-kings-dark",
        },
        ThemePair {
            name: "王者荣耀 KPL 夏季赛",
            light: "custom:fei-penta",
            dark: "custom:fei-penta-dark",
        },
        ThemePair {
            name: "dota1 远古遗迹",
            light: "custom:dota1-ancients",
            dark: "custom:dota1-ancients-dark",
        },
        ThemePair {
            name: "Dota 2 辉夜地图",
            light: "custom:dota2-map",
            dark: "custom:dota2-map-dark",
        },
        ThemePair { name: "QQ炫舞", light: "custom:qq-xuanwu", dark: "custom:qq-xuanwu-dark" },
        ThemePair { name: "劲舞团", light: "custom:audition", dark: "custom:audition-dark" },
        ThemePair {
            name: "反恐精英 CS",
            light: "custom:counter-strike",
            dark: "custom:counter-strike-dark",
        },
        ThemePair {
            name: "千千静听",
            light: "custom:ttplayer-classic",
            dark: "custom:ttplayer-classic-dark",
        },
    ];
    PAIRS.iter().find(|pair| pair.light == key || pair.dark == key).copied()
}

// Work in display RGB so small amounts of a bright tint stay subtle on dark surfaces.
fn tint(from: Color, to: Color, amount: f32) -> Color {
    let channel = |a: f32, b: f32| a + (b - a) * amount;
    Color::from_rgb(channel(from.r, to.r), channel(from.g, to.g), channel(from.b, to.b))
}

fn accent(source: Color, surface: Color, ink: Color) -> Color {
    // Preserve the strength of neutral foregrounds, especially on monochrome themes.
    let source = if source.r == source.g && source.g == source.b {
        let value = 1.0 - source.r;
        Color::from_rgb(value, value, value)
    } else {
        source
    };
    for step in 0..10 {
        let color = tint(source, ink, step as f32 / 10.0);
        if color.relative_contrast(surface) >= 4.5 {
            return color;
        }
    }
    ink
}

fn is_achromatic(color: Color) -> bool {
    color.r == color.g && color.g == color.b
}

/// Generate only the missing side, always from the authored palette.
pub fn palette_for_mode(source: Palette, dark: bool) -> Palette {
    if palette::is_dark(source.background) == dark {
        return source;
    }
    let monochrome = is_achromatic(source.background) && is_achromatic(source.text);
    let (surface, ink) = match (dark, monochrome) {
        (true, true) => (Color::from_rgb8(11, 11, 11), Color::from_rgb8(241, 241, 241)),
        (true, false) => (Color::from_rgb8(11, 12, 16), Color::from_rgb8(241, 243, 248)),
        (false, true) => (Color::from_rgb8(248, 248, 248), Color::from_rgb8(24, 24, 24)),
        (false, false) => (Color::from_rgb8(247, 248, 251), Color::from_rgb8(20, 24, 36)),
    };
    let mut background = tint(surface, source.text, if dark { 0.06 } else { 0.08 });
    background.a = source.background.a;
    let text = tint(ink, source.background, if dark { 0.16 } else { 0.18 });
    let adapt = |color| accent(color, background, text);
    Palette {
        background,
        text,
        primary: adapt(source.primary),
        success: adapt(source.success),
        warning: adapt(source.warning),
        danger: adapt(source.danger),
    }
}

fn hex(color: Color) -> String {
    let [r, g, b, _] = color.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn adapt_chrome(chrome: &mut ThemeChrome, colors: Palette) {
    let is_dark = palette::is_dark(colors.background);
    let surface = if is_dark {
        tint(colors.background, colors.text, 0.035)
    } else {
        tint(colors.background, Color::WHITE, 0.55)
    };
    let border = if is_dark {
        tint(colors.background, colors.text, 0.085)
    } else {
        tint(colors.background, colors.text, 0.10)
    };
    let button_text = if colors.primary.relative_contrast(Color::WHITE)
        > colors.primary.relative_contrast(Color::BLACK)
    {
        Color::WHITE
    } else {
        Color::BLACK
    };
    for (value, color) in [
        (&mut chrome.panel_bg, colors.background),
        (&mut chrome.panel_border, border),
        (&mut chrome.input_bg, surface),
        (&mut chrome.input_border, border),
        (&mut chrome.input_text, colors.text),
        (&mut chrome.button_bg, colors.primary),
        (&mut chrome.button_text, button_text),
    ] {
        if let Some(original) = value {
            let mut adapted = hex(color);
            if let Some(alpha) = original.get(7..9) {
                adapted.push_str(alpha);
            }
            *original = adapted;
        }
    }
}

/// Adapt the in-memory skin with the palette. Never change the theme package.
pub fn adapt_theme(theme: &mut Theme, skin: Option<&mut ActiveThemeSkin>, dark: bool) {
    if theme.extended_palette().is_dark == dark {
        return;
    }
    let palette = palette_for_mode(theme.palette(), dark);
    if let Some(skin) = skin {
        adapt_chrome(&mut skin.chrome, palette);
        // A light wallpaper under dark panels (or the reverse) needs a stronger scrim.
        if skin.has_wallpaper_assets() {
            let chrome = &mut skin.chrome;
            chrome.panel_alpha = Some(chrome.panel_alpha.unwrap_or_default().max(224));
            for alpha in [
                &mut chrome.chat_body_alpha,
                &mut chrome.chat_header_alpha,
                &mut chrome.chat_input_alpha,
                &mut chrome.sidebar_alpha,
                &mut chrome.topbar_alpha,
            ]
            .into_iter()
            .flatten()
            {
                *alpha = (*alpha).max(224);
            }
        }
    }
    *theme = Theme::custom(theme.to_string(), palette);
}

#[cfg(test)]
#[path = "variants_tests.rs"]
mod variants_tests;
