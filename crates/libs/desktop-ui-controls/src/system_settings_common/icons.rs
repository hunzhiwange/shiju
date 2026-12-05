//! 系统设置页面复用的通用控件、样式与辅助能力。

use desktop_assets::assets::{self, Icon};
use super::theme::is_dark_theme;
use iced::widget::{
    button, container,
    svg::{self, Svg},
    text,
    tooltip::{Position as TooltipPosition, Tooltip},
};
use iced::{Background, Border, Color, Element, Length, Shadow};

pub fn icon_svg<'a>(icon: Icon, size: f32) -> Svg<'a> {
    Svg::new(assets::get_icon(icon)).width(Length::Fixed(size)).height(Length::Fixed(size))
}

pub fn provider_logo_svg(provider_id: &str, size: f32) -> Svg<'static> {
    Svg::new(assets::get_provider_icon(provider_id))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(provider_logo_svg_style)
}

pub fn provider_logo_svg_style(theme: &iced::Theme, _status: svg::Status) -> svg::Style {
    let color = if is_dark_theme(theme) { Some(theme.palette().text) } else { None };
    svg::Style { color }
}

pub fn icon_btn_svg_style(theme: &iced::Theme, _status: svg::Status) -> svg::Style {
    svg::Style { color: Some(theme.palette().text) }
}

pub fn icon_btn_style(
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let bg = match status {
        iced::widget::button::Status::Hovered => Some(palette.background.weak.color.into()),
        iced::widget::button::Status::Pressed => Some(palette.background.strong.color.into()),
        _ => None,
    };

    iced::widget::button::Style {
        background: bg,
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 8.0.into() },
        text_color: theme.palette().text,
        ..Default::default()
    }
}

pub fn icon_btn_tooltip_style(theme: &iced::Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        text_color: Some(theme.palette().text),
        background: Some(Background::Color(theme.palette().background)),
        border: Border {
            width: 1.0,
            color: theme.extended_palette().background.strong.color,
            radius: 8.0.into(),
        },
        shadow: Shadow::default(),
        snap: false,
    }
}

pub fn icon_btn<Message: Clone + 'static>(icon: Icon, tip: &'static str, on: Option<Message>) -> Element<'static, Message> {
    icon_btn_with_tooltip_position(icon, tip, on, TooltipPosition::FollowCursor)
}

pub fn icon_btn_with_tooltip_position<Message: Clone + 'static>(
    icon: Icon,
    tip: &'static str,
    on: Option<Message>,
    position: TooltipPosition,
) -> Element<'static, Message> {
    let btn = {
        let base = button(icon_svg(icon, 14.0).style(icon_btn_svg_style))
            .padding([4, 6])
            .style(icon_btn_style);

        if let Some(msg) = on { base.on_press(msg) } else { base }
    };

    let tip_content = container(text(tip).size(12)).padding([6, 10]).style(icon_btn_tooltip_style);

    Tooltip::new(btn, tip_content, position).gap(6).into()
}
