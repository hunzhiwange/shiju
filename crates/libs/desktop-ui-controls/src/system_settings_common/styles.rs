use iced::{Color, Theme};
use iced::widget::toggler;

/// 常规设置开关的共享样式。
pub(super) fn settings_toggle_style(theme: &Theme, status: toggler::Status) -> toggler::Style {
    let mut style = toggler::default(theme, status);
    // 保持开关滑块稳定可见，悬停时只改变轨道颜色。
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

use super::theme::is_dark_theme;
use iced::theme::palette;
use iced::widget::{button, checkbox, pick_list, text_editor, text_input};
use iced::{Background, Border, Shadow, Vector};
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

    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark {
            palette.background.base.color.scale_alpha(0.92)
        } else {
            Color::from_rgba8(255, 255, 255, 0.88)
        })),
        border: Border {
            width: 1.0,
            color: if is_dark {
                palette.background.strong.color.scale_alpha(0.9)
            } else {
                Color::from_rgba8(15, 23, 42, 0.08)
            },
            radius: 18.0.into(),
        },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(if is_dark { 0.07 } else { 0.03 }),
            offset: Vector::new(0.0, 3.0),
            blur_radius: 7.0,
        },
        snap: false,
        ..Default::default()
    }
}
pub fn settings_modal_backdrop_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark_theme(theme) {
            Color::from_rgba8(2, 6, 23, 0.70)
        } else {
            Color::from_rgba8(15, 23, 42, 0.30)
        })),
        ..Default::default()
    }
}
pub fn settings_modal_card_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark {
            palette.background.base.color.scale_alpha(0.98)
        } else {
            Color::from_rgba8(255, 255, 255, 0.97)
        })),
        border: Border {
            width: 1.0,
            color: if is_dark {
                palette.background.strong.color.scale_alpha(0.96)
            } else {
                theme.palette().primary.scale_alpha(0.10)
            },
            radius: 24.0.into(),
        },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(if is_dark { 0.34 } else { 0.14 }),
            offset: Vector::new(0.0, 24.0),
            blur_radius: 52.0,
        },
        snap: false,
        ..Default::default()
    }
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
            extended.background.weak.color.scale_alpha(0.96)
        } else {
            Color::WHITE.scale_alpha(0.98)
        }
    } else if is_hovered {
        if is_dark {
            extended.background.base.color.scale_alpha(0.96)
        } else {
            Color::WHITE.scale_alpha(0.94)
        }
    } else if is_dark {
        extended.background.base.color.scale_alpha(0.84)
    } else {
        Color::WHITE.scale_alpha(0.90)
    };

    let border_color = if is_focused {
        palette.primary.scale_alpha(0.84)
    } else if is_hovered {
        extended.background.strong.color.scale_alpha(0.92)
    } else {
        let idle_border = if is_dark {
            extended.background.strong.color.scale_alpha(0.82)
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
                palette.background.strong.color.scale_alpha(0.86)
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
                palette.background.strong.color.scale_alpha(0.86)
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

pub fn primary_action_btn_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let base = palette.primary.base;
    const MIN_TEXT_CONTRAST: f32 = 4.5;
    // Leave room for rounding when the darkened accent reaches the renderer.
    const DARK_THEME_TARGET_CONTRAST: f32 = 4.6;
    let white_background = if Color::WHITE.relative_contrast(base.color) >= MIN_TEXT_CONTRAST {
        base.color
    } else if palette.is_dark {
        let max_luminance = 1.05 / DARK_THEME_TARGET_CONTRAST - 0.05;
        let black_mix = 1.0 - max_luminance / base.color.relative_luminance();
        palette::mix(base.color, Color::BLACK, black_mix)
    } else {
        // A small adjustment preserves the accent on light themes near the threshold.
        palette::mix(base.color, Color::BLACK, 0.02)
    };
    let use_white = Color::WHITE.relative_contrast(white_background) >= MIN_TEXT_CONTRAST;
    let (active_background, active_text) = if use_white {
        (white_background, Color::WHITE)
    } else {
        (base.color, base.text)
    };
    let (background, text_color) = match status {
        button::Status::Active => (active_background, active_text),
        button::Status::Hovered => {
            let strong = palette.primary.strong.color;
            let background = if active_text.is_readable_on(strong) {
                strong
            } else {
                let shade = if active_text.relative_luminance()
                    > active_background.relative_luminance()
                {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
                palette::mix(active_background, shade, 0.12)
            };
            (background, active_text)
        }
        button::Status::Pressed if use_white => {
            (palette::mix(active_background, Color::BLACK, 0.24), active_text)
        }
        button::Status::Pressed => (palette.primary.weak.color, palette.primary.weak.text),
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
            extended.background.base.color.scale_alpha(0.96)
        } else {
            Color::WHITE.scale_alpha(0.94)
        }
    } else if is_active {
        if is_dark {
            extended.background.base.color.scale_alpha(0.84)
        } else {
            Color::WHITE.scale_alpha(0.90)
        }
    } else {
        extended.background.base.color
    };

    let border_color = if is_open {
        palette.primary.scale_alpha(0.82)
    } else if is_hovered {
        extended.background.strong.color.scale_alpha(0.92)
    } else if is_dark {
        extended.background.strong.color.scale_alpha(0.82)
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
            extended.background.base.color.scale_alpha(0.98)
        } else {
            Color::from_rgba8(255, 255, 255, 0.98)
        }),
        border: Border {
            width: 1.0,
            color: if is_dark {
                extended.background.strong.color.scale_alpha(0.94)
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
            color: Color::BLACK.scale_alpha(if is_dark { 0.30 } else { 0.12 }),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 22.0,
        },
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
            extended.background.base.color.scale_alpha(0.96)
        } else {
            Color::WHITE.scale_alpha(0.94)
        }
    } else if is_dark {
        extended.background.base.color.scale_alpha(0.82)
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
                extended.background.strong.color.scale_alpha(0.82)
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
                palette.background.strong.color.scale_alpha(0.80)
            } else {
                Color::from_rgba8(15, 23, 42, 0.08)
            },
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}
