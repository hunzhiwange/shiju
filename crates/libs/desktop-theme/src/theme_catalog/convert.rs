use anyhow::Result;
use iced::Theme;
use iced::theme::Palette;

use super::model::{ThemeDefinition, parse_rrggbb};
use super::presets::WINDOWS_XP_BLISS_THEME_ID;

pub fn to_iced_theme(definition: &ThemeDefinition) -> Result<Theme> {
    definition.validate()?;
    // Early installations still have the original bundled palette on disk.
    let background = if definition.id == WINDOWS_XP_BLISS_THEME_ID
        && definition.palette.background == "#ece9d8"
    {
        "#f5f6f8"
    } else {
        &definition.palette.background
    };
    let palette = Palette {
        background: parse_rrggbb(background)?,
        text: parse_rrggbb(&definition.palette.text)?,
        primary: parse_rrggbb(&definition.palette.primary)?,
        success: parse_rrggbb(&definition.palette.success)?,
        warning: parse_rrggbb(&definition.palette.warning)?,
        danger: parse_rrggbb(&definition.palette.danger)?,
    };
    Ok(Theme::custom(definition.name.clone(), palette))
}
