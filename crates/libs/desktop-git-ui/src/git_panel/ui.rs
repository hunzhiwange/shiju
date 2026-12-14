use iced::{Element, Length, Border, Background, Color};
use iced::widget::{Space, button, container, text, svg, Svg, Tooltip};
use iced::widget::tooltip::Position as TooltipPosition;
use desktop_assets::assets::{Icon, get_icon};
use super::diff_view::context_menu::is_dark_theme;
pub fn icon_svg_sized(icon: Icon, size: f32) -> Svg<'static> {
    Svg::new(get_icon(icon)).width(Length::Fixed(size)).height(Length::Fixed(size)).style(
        |theme: &iced::Theme, _status| svg::Style {
            color: Some(theme.palette().text),
        },
    )
}
pub fn with_tooltip<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    tip: String,
    compact: bool,
    gap: f32,
) -> Element<'a, Message> {
    let tip_text = if compact { text(tip).size(12) } else { text(tip) };
    let radius = if compact { 4.0 } else { 8.0 };
    let padding = if compact { [4, 8] } else { [6, 10] };
    let tip_content = container(tip_text).padding(padding).style(move |theme: &iced::Theme| {
        let palette = theme.extended_palette();
        if is_dark_theme(theme) {
            iced::widget::container::Style {
                text_color: Some(palette.background.strong.text),
                background: Some(Background::Color(palette.background.base.color)),
                border: Border {
                    width: 1.0,
                    color: palette.background.strong.color,
                    radius: radius.into(),
                },
                shadow: iced::Shadow::default(),
                snap: false,
            }
        } else {
            iced::widget::container::Style {
                text_color: Some(Color::WHITE),
                background: Some(Background::Color(Color::from_rgba8(12, 13, 15, 0.97))),
                border: Border {
                    width: 1.0,
                    color: Color::from_rgba8(255, 255, 255, 0.08),
                    radius: 10.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.32),
                    offset: iced::Vector::new(0.0, 6.0),
                    blur_radius: 20.0,
                },
                snap: false,
            }
        }
    });
    Tooltip::new(content, tip_content, TooltipPosition::Bottom).gap(gap).into()
}
pub fn small_plain_icon_button_style(
    theme: &iced::Theme,
    status: button::Status,
) -> button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        button::Status::Pressed => Some(palette.background.strong.color.scale_alpha(0.18).into()),
        _ => None,
    };
    button::Style {
        background,
        border: Border { radius: 6.0.into(), ..Default::default() },
        text_color: palette.background.strong.text,
        ..Default::default()
    }
}

pub fn secondary_action_button_style(theme: &iced::Theme, status: button::Status) -> button::Style {
    use desktop_ui_controls::system_settings_common::rounded_action_btn_style;

    let mut style = rounded_action_btn_style(theme, status);
    style.border.width = 0.0;
    if matches!(status, button::Status::Active | button::Status::Disabled) {
        style.background = None;
    }
    style
}

pub fn small_plain_icon_button<Message: Clone + 'static>(
    icon: Option<Icon>,
    tip: String,
    on: Message,
) -> Element<'static, Message> {
    small_plain_icon_button_maybe(icon, tip, Some(on))
}

pub(crate) fn small_plain_icon_button_maybe<Message: Clone + 'static>(
    icon: Option<Icon>,
    tip: String,
    on: Option<Message>,
) -> Element<'static, Message> {
    let content: Element<'static, Message> = if let Some(icon) = icon {
        icon_svg_sized(icon, 12.0).into()
    } else {
        Space::new().width(Length::Fixed(12.0)).height(Length::Fixed(12.0)).into()
    };
    let button = button(content)
        .on_press_maybe(on)
        .padding([2, 4])
        .width(Length::Fixed(20.0))
        .style(small_plain_icon_button_style);
    with_tooltip(button, tip, true, 4.0)
}

pub mod shared;
pub mod disabled_buttons;
pub mod glyph_buttons;
pub mod icon_buttons;
pub use disabled_buttons::*;
pub use glyph_buttons::*;
pub use icon_buttons::*;

#[cfg(test)]
#[path = "ui/disabled_buttons_tests.rs"]
mod disabled_buttons_tests;

#[cfg(test)]
#[path = "ui/glyph_buttons_tests.rs"]
mod glyph_buttons_tests;

#[cfg(test)]
#[path = "ui/icon_buttons_tests.rs"]
mod icon_buttons_tests;

#[cfg(test)]
#[path = "ui/shared_tests.rs"]
mod shared_tests;
