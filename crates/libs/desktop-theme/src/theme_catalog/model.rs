pub use theme_model::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, IconStrokeStyle, IconTintMode, ThemeAssets,
    ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex,
    WindowBackdropPreference,
};

use anyhow::Result;
use theme_model::validate_hex_color;

pub(super) fn parse_rrggbb(value: &str) -> Result<iced::Color> {
    validate_hex_color("color", value)?;
    let r = u8::from_str_radix(&value[1..3], 16)?;
    let g = u8::from_str_radix(&value[3..5], 16)?;
    let b = u8::from_str_radix(&value[5..7], 16)?;
    let alpha = if value.len() == 9 { u8::from_str_radix(&value[7..], 16)? } else { 255 };
    Ok(iced::Color::from_rgba8(r, g, b, f32::from(alpha) / 255.0))
}
