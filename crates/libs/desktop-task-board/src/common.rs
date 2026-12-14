use iced::{Background, Border, Color, Theme};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::system_settings_common::{
    danger_action_btn_style, primary_action_btn_style, rounded_action_btn_style,
};

pub const SUBTASK_BADGE_SIZE: f32 = 18.0;

pub fn provider_logo_handle(provider_id: &str) -> iced::widget::svg::Handle {
    desktop_assets::assets::get_provider_icon(provider_id)
}

pub fn auto_icon() -> iced::widget::svg::Handle {
    assets::get_icon(Icon::Star)
}

pub fn button_style_primary(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = primary_action_btn_style(theme, status);
    style.border.radius = 12.0.into();
    style.shadow = iced::Shadow {
        color: theme.palette().primary.scale_alpha(0.20),
        offset: iced::Vector::new(0.0, 10.0),
        blur_radius: 22.0,
    };
    style
}

pub fn button_style_secondary(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    style.border.radius = 12.0.into();
    style
}

pub fn button_style_danger(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = danger_action_btn_style(theme, status);
    style.border.radius = 12.0.into();
    style
}

pub fn button_style_success(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let bg = match status {
        iced::widget::button::Status::Hovered => Color::from_rgb8(22, 163, 74).scale_alpha(0.92),
        iced::widget::button::Status::Pressed => Color::from_rgb8(21, 128, 61).scale_alpha(0.94),
        _ => Color::from_rgb8(34, 197, 94).scale_alpha(0.90),
    };
    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::WHITE,
        border: Border {
            radius: 12.0.into(),
            width: 1.0,
            color: Color::from_rgb8(22, 163, 74).scale_alpha(0.42),
        },
        shadow: iced::Shadow {
            color: theme.extended_palette().success.base.color.scale_alpha(0.16),
            offset: iced::Vector::new(0.0, 10.0),
            blur_radius: 22.0,
        },
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "common_tests.rs"]
mod common_tests;
