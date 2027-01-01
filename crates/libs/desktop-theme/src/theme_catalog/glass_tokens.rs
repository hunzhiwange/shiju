use config_ui::VisualQualityMode;
use iced::{Color, Shadow, Theme, Vector};
use theme_model::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, MAX_BLUR_RADIUS_PX, MAX_HAIRLINE_ALPHA,
    MAX_SPECULAR_INTENSITY, ThemeChrome,
};

use super::active::ActiveThemeSkin;
use super::model::parse_rrggbb;

pub const BALANCED_MAX_BLUR_RADIUS_PX: u8 = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedGlassTokens {
    pub is_dark: bool,
    pub glass_style: GlassStyle,
    pub quality_mode: VisualQualityMode,
    pub chrome_density: ChromeDensity,

    pub canvas_bg: Color,
    pub sidebar_bg: Color,
    pub sidebar_active_pill: Color,
    pub sidebar_hover_pill: Color,
    pub topbar_bg: Color,
    pub tab_active_bg: Color,
    pub tab_hover_bg: Color,
    pub glass_card_top: Color,
    pub glass_card_bottom: Color,
    pub composer_bg_top: Color,
    pub composer_bg_bottom: Color,
    pub composer_rim_top: Color,
    pub composer_rim_side: Color,
    pub composer_rim_bottom: Color,
    pub elevated_bg: Color,
    pub modal_backdrop: Color,

    pub hairline: Color,
    pub specular_top: Color,
    pub inner_highlight: Color,

    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_subtle: Color,

    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub radius_composer: f32,
    pub sidebar_fade_px: f32,
    pub effective_blur_radius_px: u8,
    pub effective_ambient_glow: AmbientGlowStyle,
    pub shadow_card: Shadow,
    pub shadow_elevated: Shadow,
}

fn mix_rgb(from: Color, to: Color, amount: f32) -> Color {
    let t = amount.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: 1.0,
    }
}

fn with_alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha.clamp(0.0, 1.0), ..color }
}

fn byte_alpha(value: u8) -> f32 {
    f32::from(value) / 255.0
}

fn parse_optional_color(value: Option<&str>) -> Option<Color> {
    value.and_then(|hex| parse_rrggbb(hex).ok())
}

fn default_blur_for_style(style: GlassStyle) -> u8 {
    match style {
        GlassStyle::Solid => 0,
        GlassStyle::Frosted => 20,
        GlassStyle::Liquid => 28,
        GlassStyle::Obsidian => 24,
    }
}

fn default_specular_for_style(style: GlassStyle) -> u8 {
    match style {
        GlassStyle::Solid => 0,
        GlassStyle::Frosted => 56,
        GlassStyle::Liquid => 82,
        GlassStyle::Obsidian => 72,
    }
}

fn default_ambient_glow_for_style(style: GlassStyle) -> AmbientGlowStyle {
    match style {
        GlassStyle::Liquid => AmbientGlowStyle::Subtle,
        GlassStyle::Solid | GlassStyle::Frosted | GlassStyle::Obsidian => AmbientGlowStyle::None,
    }
}

fn default_hairline_for_style(style: GlassStyle, is_dark: bool) -> u8 {
    match (style, is_dark) {
        (GlassStyle::Liquid, true) => 9,
        (GlassStyle::Obsidian, true) => 8,
        (GlassStyle::Frosted, true) => 8,
        (GlassStyle::Solid, true) => 8,
        (_, false) => 8,
    }
}

struct SurfaceBases {
    canvas: Color,
    sidebar: Color,
    topbar: Color,
    card_top: Color,
    card_bottom: Color,
    composer_top: Color,
    composer_bottom: Color,
    elevated: Color,
}

fn resolve_surface_bases(
    palette: &iced::theme::Palette,
    chrome: Option<&ThemeChrome>,
    glass_style: GlassStyle,
    is_dark: bool,
) -> SurfaceBases {
    let mut bases = match (glass_style, is_dark) {
        (GlassStyle::Obsidian, true) => {
            let canvas = mix_rgb(Color::from_rgb8(9, 9, 11), palette.background, 0.28);
            SurfaceBases {
                canvas,
                sidebar: mix_rgb(canvas, Color::from_rgb8(24, 24, 29), 0.72),
                topbar: mix_rgb(canvas, Color::from_rgb8(22, 22, 27), 0.65),
                card_top: mix_rgb(canvas, Color::from_rgb8(36, 37, 44), 0.78),
                card_bottom: mix_rgb(canvas, Color::from_rgb8(21, 22, 27), 0.82),
                composer_top: mix_rgb(canvas, Color::from_rgb8(42, 44, 52), 0.78),
                composer_bottom: mix_rgb(canvas, Color::from_rgb8(20, 21, 26), 0.85),
                elevated: mix_rgb(canvas, Color::from_rgb8(30, 31, 38), 0.85),
            }
        }
        (GlassStyle::Obsidian, false) => {
            let canvas = mix_rgb(Color::from_rgb8(246, 247, 250), palette.background, 0.45);
            SurfaceBases {
                canvas,
                sidebar: mix_rgb(canvas, Color::from_rgb8(236, 239, 245), 0.70),
                topbar: mix_rgb(canvas, Color::from_rgb8(242, 244, 248), 0.70),
                card_top: mix_rgb(Color::WHITE, canvas, 0.14),
                card_bottom: mix_rgb(Color::from_rgb8(247, 248, 252), canvas, 0.35),
                composer_top: Color::WHITE,
                composer_bottom: mix_rgb(Color::from_rgb8(244, 246, 251), canvas, 0.30),
                elevated: mix_rgb(Color::WHITE, canvas, 0.08),
            }
        }
        (GlassStyle::Liquid | GlassStyle::Frosted, true) => {
            let canvas = palette.background;
            let is_liquid = glass_style == GlassStyle::Liquid;
            SurfaceBases {
                canvas,
                sidebar: mix_rgb(canvas, Color::WHITE, 0.038),
                topbar: mix_rgb(canvas, Color::WHITE, 0.032),
                card_top: mix_rgb(canvas, Color::WHITE, if is_liquid { 0.095 } else { 0.075 }),
                card_bottom: mix_rgb(canvas, Color::WHITE, 0.035),
                composer_top: mix_rgb(canvas, Color::WHITE, if is_liquid { 0.11 } else { 0.085 }),
                composer_bottom: mix_rgb(canvas, Color::WHITE, 0.038),
                elevated: mix_rgb(canvas, Color::WHITE, 0.08),
            }
        }
        (GlassStyle::Liquid | GlassStyle::Frosted, false) => {
            let canvas = palette.background;
            SurfaceBases {
                canvas,
                sidebar: mix_rgb(canvas, Color::from_rgb8(241, 244, 249), 0.55),
                topbar: mix_rgb(canvas, Color::from_rgb8(248, 250, 252), 0.65),
                card_top: mix_rgb(Color::WHITE, canvas, 0.12),
                card_bottom: mix_rgb(Color::from_rgb8(246, 248, 252), canvas, 0.30),
                composer_top: Color::WHITE,
                composer_bottom: mix_rgb(Color::from_rgb8(244, 247, 252), canvas, 0.25),
                elevated: mix_rgb(Color::WHITE, canvas, 0.06),
            }
        }
        (GlassStyle::Solid, true) => {
            let canvas = palette.background;
            SurfaceBases {
                canvas,
                sidebar: mix_rgb(canvas, Color::WHITE, 0.032),
                topbar: mix_rgb(canvas, Color::WHITE, 0.024),
                card_top: mix_rgb(canvas, Color::WHITE, 0.055),
                card_bottom: mix_rgb(canvas, Color::WHITE, 0.045),
                composer_top: mix_rgb(canvas, Color::WHITE, 0.062),
                composer_bottom: mix_rgb(canvas, Color::WHITE, 0.048),
                elevated: mix_rgb(canvas, Color::WHITE, 0.075),
            }
        }
        (GlassStyle::Solid, false) => {
            let canvas = palette.background;
            SurfaceBases {
                canvas,
                sidebar: mix_rgb(canvas, Color::from_rgb8(244, 246, 250), 0.65),
                topbar: mix_rgb(canvas, Color::from_rgb8(248, 250, 252), 0.72),
                card_top: mix_rgb(Color::WHITE, canvas, 0.18),
                card_bottom: mix_rgb(Color::from_rgb8(248, 250, 252), canvas, 0.28),
                composer_top: Color::WHITE,
                composer_bottom: mix_rgb(Color::from_rgb8(249, 250, 252), canvas, 0.20),
                elevated: Color::WHITE,
            }
        }
    };

    if let Some(panel_bg) = chrome.and_then(|c| parse_optional_color(c.panel_bg.as_deref())) {
        bases.card_top = if is_dark {
            mix_rgb(panel_bg, Color::WHITE, 0.03)
        } else {
            mix_rgb(panel_bg, Color::WHITE, 0.35)
        };
        bases.card_bottom = panel_bg;
    }
    if let Some(input_bg) = chrome.and_then(|c| parse_optional_color(c.input_bg.as_deref())) {
        bases.composer_top = if is_dark {
            mix_rgb(input_bg, Color::WHITE, 0.04)
        } else {
            mix_rgb(input_bg, Color::WHITE, 0.30)
        };
        bases.composer_bottom = input_bg;
    }

    bases
}

pub fn resolve_glass_tokens(
    theme: &Theme,
    skin: Option<&ActiveThemeSkin>,
    quality: VisualQualityMode,
    native_backdrop_active: bool,
    ambient_glow_enabled: bool,
) -> ResolvedGlassTokens {
    let palette = theme.palette();
    let is_dark = theme.extended_palette().is_dark;
    let chrome = skin.map(|s| &s.chrome);
    let has_wallpaper = skin.is_some_and(ActiveThemeSkin::has_wallpaper_assets);

    let glass_style = chrome.and_then(|c| c.glass_style).unwrap_or(GlassStyle::Liquid);
    let chrome_density = chrome.and_then(|c| c.chrome_density).unwrap_or(ChromeDensity::Balanced);
    let reduced = quality == VisualQualityMode::ReducedTransparency;
    let native_backdrop_effective = native_backdrop_active && !reduced;

    let configured_blur = chrome
        .and_then(|c| c.blur_radius_px)
        .unwrap_or_else(|| default_blur_for_style(glass_style))
        .min(MAX_BLUR_RADIUS_PX);
    let effective_blur_radius_px = match quality {
        VisualQualityMode::ReducedTransparency => 0,
        VisualQualityMode::Balanced => configured_blur.min(BALANCED_MAX_BLUR_RADIUS_PX),
        VisualQualityMode::Ultra => configured_blur,
    };

    let effective_ambient_glow = if reduced || !ambient_glow_enabled {
        AmbientGlowStyle::None
    } else {
        chrome
            .and_then(|c| c.ambient_glow)
            .unwrap_or_else(|| default_ambient_glow_for_style(glass_style))
    };

    let bases = resolve_surface_bases(&palette, chrome, glass_style, is_dark);

    let (canvas_alpha, sidebar_alpha, topbar_alpha, card_alpha, composer_alpha, elevated_alpha) =
        if reduced {
            (1.0, 1.0, 1.0, 0.98, 0.98, 0.99)
        } else {
            let canvas_a = if native_backdrop_effective {
                match glass_style {
                    GlassStyle::Liquid => {
                        if is_dark {
                            0.66
                        } else {
                            0.64
                        }
                    }
                    GlassStyle::Frosted => {
                        if is_dark {
                            0.74
                        } else {
                            0.72
                        }
                    }
                    GlassStyle::Obsidian => {
                        if is_dark {
                            0.78
                        } else {
                            0.74
                        }
                    }
                    GlassStyle::Solid => {
                        if is_dark {
                            0.84
                        } else {
                            0.82
                        }
                    }
                }
            } else {
                1.0
            };

            let sidebar_a =
                chrome.and_then(|c| c.sidebar_alpha).map(byte_alpha).unwrap_or_else(|| {
                    if native_backdrop_effective {
                        match glass_style {
                            GlassStyle::Liquid => 0.62,
                            GlassStyle::Frosted => 0.70,
                            GlassStyle::Obsidian => 0.76,
                            GlassStyle::Solid => 0.86,
                        }
                    } else if has_wallpaper {
                        chrome.and_then(|c| c.panel_alpha).map(byte_alpha).unwrap_or(
                            match glass_style {
                                GlassStyle::Liquid => 0.68,
                                GlassStyle::Frosted => 0.76,
                                GlassStyle::Obsidian => 0.82,
                                GlassStyle::Solid => 0.88,
                            },
                        )
                    } else {
                        match glass_style {
                            GlassStyle::Solid => 1.0,
                            GlassStyle::Obsidian => 0.98,
                            GlassStyle::Frosted => 0.96,
                            GlassStyle::Liquid => 0.94,
                        }
                    }
                });

            let topbar_a =
                chrome.and_then(|c| c.topbar_alpha).map(byte_alpha).unwrap_or_else(|| {
                    if native_backdrop_effective {
                        match glass_style {
                            GlassStyle::Liquid => 0.58,
                            GlassStyle::Frosted => 0.68,
                            GlassStyle::Obsidian => 0.74,
                            GlassStyle::Solid => 0.86,
                        }
                    } else if has_wallpaper {
                        chrome
                            .and_then(|c| c.chat_header_alpha.or(c.panel_alpha))
                            .map(byte_alpha)
                            .unwrap_or(match glass_style {
                                GlassStyle::Liquid => 0.66,
                                GlassStyle::Frosted => 0.74,
                                GlassStyle::Obsidian => 0.80,
                                GlassStyle::Solid => 0.88,
                            })
                    } else {
                        match glass_style {
                            GlassStyle::Solid => 1.0,
                            GlassStyle::Obsidian => 0.98,
                            GlassStyle::Frosted => 0.96,
                            GlassStyle::Liquid => 0.94,
                        }
                    }
                });

            let card_a = chrome
                .and_then(|c| c.chat_body_alpha.or(c.panel_alpha))
                .map(byte_alpha)
                .unwrap_or_else(|| {
                    if has_wallpaper || native_backdrop_effective {
                        match glass_style {
                            GlassStyle::Liquid => 0.72,
                            GlassStyle::Frosted => 0.80,
                            GlassStyle::Obsidian => 0.84,
                            GlassStyle::Solid => 0.92,
                        }
                    } else {
                        match glass_style {
                            GlassStyle::Solid => 1.0,
                            GlassStyle::Obsidian => 0.94,
                            GlassStyle::Frosted => 0.92,
                            GlassStyle::Liquid => 0.88,
                        }
                    }
                });

            let composer_a = chrome
                .and_then(|c| c.chat_input_alpha.or(c.panel_alpha))
                .map(byte_alpha)
                .unwrap_or_else(|| {
                    if has_wallpaper || native_backdrop_effective {
                        match glass_style {
                            GlassStyle::Liquid => 0.74,
                            GlassStyle::Frosted => 0.82,
                            GlassStyle::Obsidian => 0.86,
                            GlassStyle::Solid => 0.94,
                        }
                    } else {
                        match glass_style {
                            GlassStyle::Solid => 1.0,
                            GlassStyle::Obsidian => 0.95,
                            GlassStyle::Frosted => 0.93,
                            GlassStyle::Liquid => 0.90,
                        }
                    }
                });

            let elevated_a =
                chrome.and_then(|c| c.modal_alpha).map(byte_alpha).unwrap_or(match glass_style {
                    GlassStyle::Solid => 1.0,
                    GlassStyle::Obsidian => 0.94,
                    GlassStyle::Frosted => 0.92,
                    GlassStyle::Liquid => 0.88,
                });

            (canvas_a, sidebar_a, topbar_a, card_a, composer_a, elevated_a)
        };

    let (sidebar_active_pill, sidebar_hover_pill, tab_active_bg, tab_hover_bg) = if reduced {
        if is_dark {
            (
                mix_rgb(bases.sidebar, mix_rgb(Color::WHITE, palette.primary, 0.20), 0.16),
                mix_rgb(bases.sidebar, Color::WHITE, 0.09),
                mix_rgb(bases.topbar, Color::WHITE, 0.14),
                mix_rgb(bases.topbar, Color::WHITE, 0.08),
            )
        } else {
            let ink = Color::from_rgb8(15, 23, 42);
            (
                mix_rgb(bases.sidebar, mix_rgb(ink, palette.primary, 0.22), 0.11),
                mix_rgb(bases.sidebar, ink, 0.06),
                Color::WHITE,
                mix_rgb(bases.topbar, ink, 0.06),
            )
        }
    } else if is_dark {
        (
            with_alpha(mix_rgb(Color::WHITE, palette.primary, 0.12), 0.10),
            with_alpha(Color::WHITE, 0.055),
            with_alpha(Color::WHITE, 0.10),
            with_alpha(Color::WHITE, 0.05),
        )
    } else {
        let ink = Color::from_rgb8(15, 23, 42);
        (
            with_alpha(mix_rgb(ink, palette.primary, 0.18), 0.08),
            with_alpha(ink, 0.045),
            with_alpha(Color::WHITE, 0.86),
            with_alpha(ink, 0.045),
        )
    };

    let hairline_pct = chrome
        .and_then(|c| c.hairline_alpha)
        .unwrap_or_else(|| default_hairline_for_style(glass_style, is_dark))
        .min(MAX_HAIRLINE_ALPHA);
    let hairline_a = if reduced {
        (f32::from(hairline_pct) / 100.0).max(0.16)
    } else {
        f32::from(hairline_pct) / 100.0
    };
    let hairline_base = if is_dark { Color::WHITE } else { Color::from_rgb8(15, 23, 42) };
    let hairline = with_alpha(hairline_base, hairline_a);

    let specular_pct = chrome
        .and_then(|c| c.specular_intensity)
        .unwrap_or_else(|| default_specular_for_style(glass_style))
        .min(MAX_SPECULAR_INTENSITY);
    let specular_factor = f32::from(specular_pct) / 100.0;
    let specular_base = if !is_dark {
        Color::WHITE
    } else if glass_style == GlassStyle::Obsidian {
        Color::from_rgb8(236, 244, 255)
    } else {
        mix_rgb(Color::WHITE, palette.primary, 0.08)
    };

    let (specular_top, inner_highlight, composer_rim_top, composer_rim_side, composer_rim_bottom) =
        if specular_pct == 0 {
            (
                Color::TRANSPARENT,
                Color::TRANSPARENT,
                hairline,
                hairline,
                with_alpha(hairline, hairline.a * 0.85),
            )
        } else {
            let specular_a = if reduced {
                specular_factor * if is_dark { 0.08 } else { 0.16 }
            } else {
                specular_factor * if is_dark { 0.42 } else { 0.85 }
            };
            let top = with_alpha(specular_base, specular_a);
            let inner = with_alpha(specular_base, specular_a * if is_dark { 0.35 } else { 0.45 });
            let rim_top = if reduced {
                with_alpha(specular_base, (hairline.a * 1.15).min(0.24))
            } else {
                with_alpha(
                    specular_base,
                    (specular_a * 1.15).min(if is_dark { 0.52 } else { 0.92 }),
                )
            };
            let rim_side = with_alpha(
                specular_base,
                (hairline.a + specular_a * 0.25).min(if is_dark { 0.24 } else { 0.45 }),
            );
            let rim_bottom = with_alpha(hairline, (hairline.a * 0.85).clamp(0.04, 0.20));
            (top, inner, rim_top, rim_side, rim_bottom)
        };

    let text_primary = with_alpha(
        palette.text,
        if reduced {
            1.0
        } else if is_dark {
            0.95
        } else {
            0.94
        },
    );
    let text_secondary = with_alpha(
        palette.text,
        if reduced {
            0.84
        } else if is_dark {
            0.72
        } else {
            0.70
        },
    );
    let text_muted = with_alpha(
        palette.text,
        if reduced {
            0.68
        } else if is_dark {
            0.54
        } else {
            0.52
        },
    );
    let text_subtle = with_alpha(
        palette.text,
        if reduced {
            0.52
        } else if is_dark {
            0.38
        } else {
            0.40
        },
    );

    let (default_sm, default_md, default_lg, default_composer, default_fade_px) =
        match chrome_density {
            ChromeDensity::Minimal => (8.0, 12.0, 16.0, 20.0, 42.0),
            ChromeDensity::Balanced => (7.0, 10.0, 14.0, 18.0, 36.0),
            ChromeDensity::Compact => (6.0, 8.0, 12.0, 14.0, 28.0),
        };
    let (radius_sm, radius_md, radius_lg, radius_composer) =
        if let Some(radius_px) = chrome.and_then(|c| c.radius_px) {
            let md = (radius_px as f32).clamp(4.0, 24.0);
            ((md - 3.0).max(4.0), md, (md + 4.0).min(24.0), (md + 8.0).min(26.0))
        } else {
            (default_sm, default_md, default_lg, default_composer)
        };
    let sidebar_fade_px =
        chrome.and_then(|c| c.sidebar_fade_px).map(f32::from).unwrap_or(default_fade_px);

    let shadow_card = if is_dark {
        Shadow {
            color: Color::BLACK.scale_alpha(if reduced { 0.22 } else { 0.36 }),
            offset: Vector::new(0.0, 8.0),
            blur_radius: if reduced { 10.0 } else { 22.0 },
        }
    } else {
        Shadow {
            color: Color::from_rgb8(15, 23, 42).scale_alpha(if reduced { 0.06 } else { 0.08 }),
            offset: Vector::new(0.0, 6.0),
            blur_radius: if reduced { 10.0 } else { 18.0 },
        }
    };
    let shadow_elevated = if is_dark {
        Shadow {
            color: Color::BLACK.scale_alpha(if reduced { 0.34 } else { 0.52 }),
            offset: Vector::new(0.0, 14.0),
            blur_radius: if reduced { 16.0 } else { 32.0 },
        }
    } else {
        Shadow {
            color: Color::from_rgb8(15, 23, 42).scale_alpha(if reduced { 0.12 } else { 0.14 }),
            offset: Vector::new(0.0, 12.0),
            blur_radius: if reduced { 16.0 } else { 28.0 },
        }
    };

    let card_bottom_alpha = (card_alpha + if reduced { 0.01 } else { 0.02 }).min(1.0);
    let composer_bottom_alpha = (composer_alpha + if reduced { 0.01 } else { 0.02 }).min(1.0);

    ResolvedGlassTokens {
        is_dark,
        glass_style,
        quality_mode: quality,
        chrome_density,
        canvas_bg: with_alpha(bases.canvas, canvas_alpha * palette.background.a),
        sidebar_bg: with_alpha(bases.sidebar, sidebar_alpha),
        sidebar_active_pill,
        sidebar_hover_pill,
        topbar_bg: with_alpha(bases.topbar, topbar_alpha),
        tab_active_bg,
        tab_hover_bg,
        glass_card_top: with_alpha(bases.card_top, card_alpha * bases.card_bottom.a),
        glass_card_bottom: with_alpha(bases.card_bottom, card_bottom_alpha * bases.card_bottom.a),
        composer_bg_top: with_alpha(bases.composer_top, composer_alpha * bases.composer_bottom.a),
        composer_bg_bottom: with_alpha(bases.composer_bottom, composer_bottom_alpha * bases.composer_bottom.a),
        composer_rim_top,
        composer_rim_side,
        composer_rim_bottom,
        elevated_bg: with_alpha(bases.elevated, elevated_alpha),
        modal_backdrop: Color::BLACK.scale_alpha(if is_dark { 0.58 } else { 0.30 }),
        hairline,
        specular_top,
        inner_highlight,
        text_primary,
        text_secondary,
        text_muted,
        text_subtle,
        radius_sm,
        radius_md,
        radius_lg,
        radius_composer,
        sidebar_fade_px,
        effective_blur_radius_px,
        effective_ambient_glow,
        shadow_card,
        shadow_elevated,
    }
}

#[cfg(test)]
#[path = "glass_tokens_tests.rs"]
mod glass_tokens_tests;
