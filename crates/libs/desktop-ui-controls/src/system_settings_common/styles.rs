use super::theme::is_dark_theme;
use crate::glass::{GlassElevation, ResolvedGlassTokens, glass_container_style};
use iced::gradient;
use iced::theme::palette;
use iced::widget::{button, checkbox, pick_list, text_editor, text_input, toggler};
use iced::{Background, Border, Color, Degrees, Gradient, Shadow, Theme, Vector};

fn glass_vertical_gradient(top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
    ))
}

pub(super) fn settings_toggle_style(theme: &Theme, status: toggler::Status) -> toggler::Style {
    let mut style = toggler::default(theme, status);
    style.foreground = Color::WHITE.into();
    let palette = theme.extended_palette();
    match status {
        toggler::Status::Hovered { is_toggled: true } => {
            style.background = palette.primary.strong.color.into();
        }
        toggler::Status::Hovered { is_toggled: false } => {
            style.background = palette.background.strongest.color.into();
        }
        toggler::Status::Disabled { .. } => {
            style.foreground = Color::WHITE.scale_alpha(0.8).into();
        }
        toggler::Status::Active { .. } => {}
    }
    style
}

pub fn settings_muted_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(if is_dark_theme(theme) {
            theme.palette().text.scale_alpha(0.72)
        } else {
            theme.palette().text.scale_alpha(0.62)
        }),
    }
}

pub fn settings_panel_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    let (top, bottom, border_color, shadow_color, shadow_blur) = if is_dark {
        let base = palette.background.base.color;
        (
            palette::mix(base, Color::WHITE, 0.05).scale_alpha(0.90),
            base.scale_alpha(0.93),
            Color::WHITE.scale_alpha(0.09),
            Color::BLACK.scale_alpha(0.20),
            12.0,
        )
    } else {
        (
            Color::from_rgba8(255, 255, 255, 0.94),
            Color::from_rgba8(246, 248, 253, 0.88),
            Color::from_rgba8(15, 23, 42, 0.08),
            Color::from_rgb8(15, 23, 42).scale_alpha(0.05),
            10.0,
        )
    };

    iced::widget::container::Style {
        background: Some(glass_vertical_gradient(top, bottom)),
        border: Border { width: 1.0, color: border_color, radius: 18.0.into() },
        shadow: Shadow {
            color: shadow_color,
            offset: Vector::new(0.0, 3.0),
            blur_radius: shadow_blur,
        },
        snap: false,
        ..Default::default()
    }
}

pub fn settings_panel_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Card, tokens.radius_lg)
}

pub fn settings_modal_backdrop_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark_theme(theme) {
            Color::from_rgba8(2, 6, 23, 0.64)
        } else {
            Color::from_rgba8(15, 23, 42, 0.30)
        })),
        ..Default::default()
    }
}

pub fn settings_modal_backdrop_glass_style(
    tokens: &ResolvedGlassTokens,
) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(tokens.modal_backdrop)),
        ..Default::default()
    }
}

pub fn settings_modal_card_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    let (top, bottom, border_color, shadow_color) = if is_dark {
        let base = palette.background.base.color;
        (
            palette::mix(base, Color::WHITE, 0.065).scale_alpha(0.96),
            base.scale_alpha(0.98),
            Color::WHITE.scale_alpha(0.11),
            Color::BLACK.scale_alpha(0.42),
        )
    } else {
        (
            Color::from_rgba8(255, 255, 255, 0.98),
            Color::from_rgba8(246, 248, 253, 0.96),
            Color::from_rgba8(15, 23, 42, 0.09),
            Color::from_rgb8(15, 23, 42).scale_alpha(0.14),
        )
    };

    iced::widget::container::Style {
        background: Some(glass_vertical_gradient(top, bottom)),
        border: Border { width: 1.0, color: border_color, radius: 24.0.into() },
        shadow: Shadow { color: shadow_color, offset: Vector::new(0.0, 24.0), blur_radius: 52.0 },
        snap: false,
        ..Default::default()
    }
}

pub fn settings_modal_card_glass_style(
    tokens: &ResolvedGlassTokens,
) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, 24.0)
}

pub fn settings_text_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let palette = theme.palette();
    let extended = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let is_focused = matches!(status, text_input::Status::Focused { .. });
    let is_hovered = matches!(status, text_input::Status::Hovered)
        || matches!(status, text_input::Status::Focused { is_hovered: true });
    let is_disabled = matches!(status, text_input::Status::Disabled);

    let background = if is_disabled {
        extended.background.base.color.scale_alpha(if is_dark { 0.40 } else { 0.60 })
    } else if is_focused {
        if is_dark {
            extended.background.weak.color.scale_alpha(0.94)
        } else {
            Color::WHITE.scale_alpha(0.98)
        }
    } else if is_hovered {
        if is_dark {
            extended.background.base.color.scale_alpha(0.90)
        } else {
            Color::WHITE.scale_alpha(0.94)
        }
    } else if is_dark {
        extended.background.base.color.scale_alpha(0.78)
    } else {
        Color::WHITE.scale_alpha(0.90)
    };

    let border_color = if is_focused {
        palette.primary.scale_alpha(0.84)
    } else if is_hovered {
        if is_dark { Color::WHITE.scale_alpha(0.20) } else { Color::from_rgba8(15, 23, 42, 0.20) }
    } else {
        let idle_border = if is_dark {
            Color::WHITE.scale_alpha(0.10)
        } else {
            Color::from_rgba8(15, 23, 42, 0.10)
        };
        if is_disabled { idle_border.scale_alpha(0.55) } else { idle_border }
    };

    text_input::Style {
        background: Background::Color(background),
        border: Border { width: 1.0, color: border_color, radius: 14.0.into() },
        icon: palette.text.scale_alpha(0.65),
        placeholder: palette.text.scale_alpha(0.50),
        value: if is_disabled { palette.text.scale_alpha(0.55) } else { palette.text },
        selection: palette.primary.scale_alpha(0.20),
    }
}

pub fn settings_text_input_glass_style(
    tokens: &ResolvedGlassTokens,
    theme: &Theme,
    status: text_input::Status,
) -> text_input::Style {
    let primary = theme.palette().primary;
    let is_focused = matches!(status, text_input::Status::Focused { .. });
    let is_hovered = matches!(status, text_input::Status::Hovered)
        || matches!(status, text_input::Status::Focused { is_hovered: true });
    let is_disabled = matches!(status, text_input::Status::Disabled);

    let background = if is_disabled {
        tokens.composer_bg_bottom.scale_alpha(0.55)
    } else if is_focused {
        tokens.composer_bg_top
    } else if is_hovered {
        palette::mix(tokens.composer_bg_bottom, tokens.composer_bg_top, 0.55)
    } else {
        tokens.composer_bg_bottom
    };

    let border_color = if is_focused {
        primary.scale_alpha(0.84)
    } else if is_hovered {
        Color { a: (tokens.hairline.a * 2.0).clamp(0.16, 0.30), ..tokens.hairline }
    } else if is_disabled {
        tokens.hairline.scale_alpha(0.55)
    } else {
        tokens.hairline
    };

    text_input::Style {
        background: Background::Color(background),
        border: Border {
            width: 1.0,
            color: border_color,
            radius: tokens.radius_md.max(10.0).into(),
        },
        icon: tokens.text_muted,
        placeholder: tokens.text_muted,
        value: if is_disabled { tokens.text_subtle } else { tokens.text_primary },
        selection: primary.scale_alpha(0.22),
    }
}

pub fn settings_text_editor_style(
    theme: &Theme,
    status: text_editor::Status,
) -> text_editor::Style {
    let input = settings_text_input_style(
        theme,
        match status {
            text_editor::Status::Active => text_input::Status::Active,
            text_editor::Status::Hovered => text_input::Status::Hovered,
            text_editor::Status::Focused { is_hovered } => {
                text_input::Status::Focused { is_hovered }
            }
            text_editor::Status::Disabled => text_input::Status::Disabled,
        },
    );
    text_editor::Style {
        background: input.background,
        border: input.border,
        placeholder: input.placeholder,
        value: input.value,
        selection: input.selection,
    }
}

pub fn settings_text_editor_glass_style(
    tokens: &ResolvedGlassTokens,
    theme: &Theme,
    status: text_editor::Status,
) -> text_editor::Style {
    let input = settings_text_input_glass_style(
        tokens,
        theme,
        match status {
            text_editor::Status::Active => text_input::Status::Active,
            text_editor::Status::Hovered => text_input::Status::Hovered,
            text_editor::Status::Focused { is_hovered } => {
                text_input::Status::Focused { is_hovered }
            }
            text_editor::Status::Disabled => text_input::Status::Disabled,
        },
    );
    text_editor::Style {
        background: input.background,
        border: input.border,
        placeholder: input.placeholder,
        value: input.value,
        selection: input.selection,
    }
}

pub fn rounded_action_btn_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let bg = match status {
        button::Status::Hovered => Some(
            if is_dark {
                palette.background.weak.color.scale_alpha(0.9)
            } else {
                palette.background.weak.color
            }
            .into(),
        ),
        button::Status::Pressed => Some(
            if is_dark {
                palette.background.strong.color.scale_alpha(0.94)
            } else {
                palette.background.strong.color
            }
            .into(),
        ),
        button::Status::Disabled => Some(palette.background.weak.color.scale_alpha(0.50).into()),
        button::Status::Active => Some(
            if is_dark {
                palette.background.base.color.scale_alpha(0.52)
            } else {
                Color::WHITE.scale_alpha(0.56)
            }
            .into(),
        ),
    };

    button::Style {
        background: bg,
        text_color: if status == button::Status::Disabled {
            theme.palette().text.scale_alpha(0.55)
        } else {
            theme.palette().text
        },
        border: Border {
            radius: 10.0.into(),
            width: 1.0,
            color: if is_dark {
                Color::WHITE.scale_alpha(0.11)
            } else {
                Color::from_rgba8(15, 23, 42, 0.08)
            },
        },
        ..Default::default()
    }
}

pub fn round_icon_btn_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let bg = match status {
        button::Status::Hovered => Some(
            if is_dark {
                palette.background.weak.color.scale_alpha(0.92)
            } else {
                palette.background.weak.color
            }
            .into(),
        ),
        button::Status::Pressed => Some(
            if is_dark {
                palette.background.strong.color.scale_alpha(0.96)
            } else {
                palette.background.strong.color
            }
            .into(),
        ),
        _ => Some(
            if is_dark {
                palette.background.base.color.scale_alpha(0.58)
            } else {
                Color::WHITE.scale_alpha(0.76)
            }
            .into(),
        ),
    };

    button::Style {
        background: bg,
        text_color: theme.palette().text,
        border: Border {
            radius: 999.0.into(),
            width: 1.0,
            color: if is_dark {
                Color::WHITE.scale_alpha(0.11)
            } else {
                Color::from_rgba8(15, 23, 42, 0.08)
            },
        },
        ..Default::default()
    }
}

pub fn danger_action_btn_style(theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (Color::from_rgb8(196, 43, 40), Color::WHITE),
        button::Status::Hovered => (Color::from_rgb8(174, 34, 31), Color::WHITE),
        button::Status::Pressed => (Color::from_rgb8(145, 27, 25), Color::WHITE),
        button::Status::Disabled => {
            (theme.extended_palette().background.weak.color, theme.palette().text.scale_alpha(0.55))
        }
    };

    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border { radius: 8.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn white_label_button_background(color: Color) -> Color {
    const TARGET_CONTRAST: f32 = 4.6;
    let color = Color { a: 1.0, ..color };
    if Color::WHITE.relative_contrast(color) >= TARGET_CONTRAST {
        return color;
    }
    let max_luminance = 1.05 / TARGET_CONTRAST - 0.05;
    let black_mix = 1.0 - max_luminance / color.relative_luminance();
    palette::mix(color, Color::BLACK, black_mix)
}

pub fn primary_action_btn_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let active_background = white_label_button_background(palette.primary.base.color);
    let (background, text_color) = match status {
        button::Status::Active => (active_background, Color::WHITE),
        button::Status::Hovered => {
            let strong = palette.primary.strong.color;
            let background = if Color::WHITE.is_readable_on(strong) {
                Color { a: 1.0, ..strong }
            } else {
                palette::mix(active_background, Color::BLACK, 0.12)
            };
            (background, Color::WHITE)
        }
        button::Status::Pressed => {
            (palette::mix(active_background, Color::BLACK, 0.24), Color::WHITE)
        }
        button::Status::Disabled => {
            (palette.background.weak.color, theme.palette().text.scale_alpha(0.55))
        }
    };

    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border { radius: 8.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn settings_icon_tile_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(theme.palette().text.scale_alpha(0.045).into()),
        border: Border { radius: 12.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn settings_text_editor_style_for(
    enabled: bool,
) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |theme, status| {
        settings_text_editor_style(
            theme,
            if enabled { status } else { text_editor::Status::Disabled },
        )
    }
}

pub fn settings_pick_list_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let palette = theme.palette();
    let extended = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let is_active = matches!(status, pick_list::Status::Active);
    let is_hovered = matches!(status, pick_list::Status::Hovered)
        || matches!(status, pick_list::Status::Opened { is_hovered: true });
    let is_open = matches!(status, pick_list::Status::Opened { .. });

    let background = if is_open {
        if is_dark {
            extended.background.weak.color.scale_alpha(0.94)
        } else {
            Color::WHITE.scale_alpha(0.98)
        }
    } else if is_hovered {
        if is_dark {
            extended.background.base.color.scale_alpha(0.90)
        } else {
            Color::WHITE.scale_alpha(0.94)
        }
    } else if is_active {
        if is_dark {
            extended.background.base.color.scale_alpha(0.78)
        } else {
            Color::WHITE.scale_alpha(0.90)
        }
    } else {
        extended.background.base.color
    };

    let border_color = if is_open {
        palette.primary.scale_alpha(0.82)
    } else if is_hovered {
        if is_dark { Color::WHITE.scale_alpha(0.20) } else { Color::from_rgba8(15, 23, 42, 0.20) }
    } else if is_dark {
        Color::WHITE.scale_alpha(0.10)
    } else {
        Color::from_rgba8(15, 23, 42, 0.10)
    };

    pick_list::Style {
        text_color: palette.text,
        placeholder_color: palette.text.scale_alpha(0.50),
        handle_color: if is_open {
            palette.primary.scale_alpha(0.92)
        } else {
            palette.text.scale_alpha(0.68)
        },
        background: Background::Color(background),
        border: Border { width: 1.0, color: border_color, radius: 14.0.into() },
    }
}

pub fn settings_pick_list_menu_style(theme: &Theme) -> iced::overlay::menu::Style {
    let palette = theme.palette();
    let extended = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    iced::overlay::menu::Style {
        background: Background::Color(if is_dark {
            extended.background.base.color.scale_alpha(0.96)
        } else {
            Color::from_rgba8(255, 255, 255, 0.98)
        }),
        border: Border {
            width: 1.0,
            color: if is_dark {
                Color::WHITE.scale_alpha(0.11)
            } else {
                Color::from_rgba8(15, 23, 42, 0.10)
            },
            radius: 16.0.into(),
        },
        text_color: palette.text,
        selected_text_color: palette.text,
        selected_background: Background::Color(if is_dark {
            palette.primary.scale_alpha(0.24)
        } else {
            palette.primary.scale_alpha(0.10)
        }),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(if is_dark { 0.38 } else { 0.12 }),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 24.0,
        },
    }
}

pub fn settings_pick_list_menu_glass_style(
    tokens: &ResolvedGlassTokens,
    theme: &Theme,
) -> iced::overlay::menu::Style {
    let primary = theme.palette().primary;
    iced::overlay::menu::Style {
        background: Background::Color(tokens.elevated_bg),
        border: Border {
            width: 1.0,
            color: tokens.hairline,
            radius: tokens.radius_lg.max(12.0).into(),
        },
        text_color: tokens.text_primary,
        selected_text_color: tokens.text_primary,
        selected_background: Background::Color(if tokens.is_dark {
            primary.scale_alpha(0.24)
        } else {
            primary.scale_alpha(0.10)
        }),
        shadow: tokens.shadow_elevated,
    }
}

pub fn settings_checkbox_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let palette = theme.palette();
    let extended = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let (is_checked, is_hovered, is_disabled) = match status {
        checkbox::Status::Active { is_checked } => (is_checked, false, false),
        checkbox::Status::Hovered { is_checked } => (is_checked, true, false),
        checkbox::Status::Disabled { is_checked } => (is_checked, false, true),
    };

    let background = if is_checked {
        if is_hovered {
            palette.primary.scale_alpha(0.94)
        } else if is_disabled {
            palette.primary.scale_alpha(0.36)
        } else {
            palette.primary.scale_alpha(0.86)
        }
    } else if is_disabled {
        extended.background.base.color.scale_alpha(if is_dark { 0.36 } else { 0.58 })
    } else if is_hovered {
        if is_dark {
            extended.background.base.color.scale_alpha(0.94)
        } else {
            Color::WHITE.scale_alpha(0.94)
        }
    } else if is_dark {
        extended.background.base.color.scale_alpha(0.80)
    } else {
        Color::WHITE.scale_alpha(0.90)
    };

    checkbox::Style {
        background: Background::Color(background),
        icon_color: if is_checked { Color::WHITE } else { Color::TRANSPARENT },
        border: Border {
            width: 1.0,
            color: if is_checked {
                palette.primary.scale_alpha(if is_disabled { 0.36 } else { 0.84 })
            } else if !is_disabled {
                palette.text.scale_alpha(if is_hovered { 0.66 } else { 0.50 })
            } else if is_dark {
                Color::WHITE.scale_alpha(0.10)
            } else {
                Color::from_rgba8(15, 23, 42, 0.10)
            },
            radius: 8.0.into(),
        },
        text_color: Some(if is_disabled {
            palette.text.scale_alpha(0.48)
        } else {
            palette.text.scale_alpha(0.94)
        }),
    }
}

pub fn settings_segment_button_style(
    theme: &Theme,
    status: button::Status,
    is_active: bool,
) -> button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    let background = if is_active {
        Some(Background::Color(if is_dark {
            theme.palette().primary.scale_alpha(0.24)
        } else {
            theme.palette().primary.scale_alpha(0.10)
        }))
    } else {
        match status {
            button::Status::Hovered => Some(Background::Color(if is_dark {
                palette.background.weak.color.scale_alpha(0.70)
            } else {
                palette.background.weak.color
            })),
            button::Status::Pressed => Some(Background::Color(if is_dark {
                palette.background.strong.color.scale_alpha(0.86)
            } else {
                palette.background.strong.color
            })),
            _ => Some(Background::Color(if is_dark {
                palette.background.base.color.scale_alpha(0.40)
            } else {
                Color::WHITE.scale_alpha(0.52)
            })),
        }
    };

    button::Style {
        background,
        text_color: if is_active {
            theme.palette().primary.scale_alpha(0.96)
        } else {
            theme.palette().text.scale_alpha(0.92)
        },
        border: Border {
            width: 1.0,
            color: if is_active {
                theme.palette().primary.scale_alpha(0.28)
            } else if is_dark {
                Color::WHITE.scale_alpha(0.10)
            } else {
                Color::from_rgba8(15, 23, 42, 0.08)
            },
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}
