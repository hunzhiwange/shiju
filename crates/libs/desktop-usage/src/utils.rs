use iced::widget::svg;
use iced::widget::{
    Space, Svg, button, container, row, text,
    tooltip::{Position as TooltipPosition, Tooltip},
};
use iced::{Alignment, Color, Length, Theme};

use desktop_assets::assets::{self, Icon};

fn muted_label_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(theme.extended_palette().background.weak.text.scale_alpha(0.9)),
    }
}

fn primary_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.palette().text) }
}

fn icon_svg_style(theme: &Theme) -> svg::Style {
    svg::Style { color: Some(theme.palette().text) }
}

fn icon_button_style(
    theme: &Theme,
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
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 6.0.into() },
        text_color: theme.palette().text,
        ..Default::default()
    }
}

fn tooltip_container_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        text_color: Some(theme.palette().text),
        background: Some(iced::Background::Color(theme.palette().background)),
        border: iced::Border {
            width: 1.0,
            color: theme.extended_palette().background.strong.color,
            radius: 8.0.into(),
        },
        shadow: iced::Shadow::default(),
        snap: false,
    }
}

pub fn section_title<'a, Message: 'a>(label: &'a str) -> iced::Element<'a, Message> {
    text(label).size(14).into()
}

pub fn kv<'a, Message: 'a>(label: &'a str, value: String) -> iced::Element<'a, Message> {
    row![
        text(label).size(12).style(muted_label_text_style),
        Space::new().width(Length::Fill),
        text(value).size(12).style(primary_text_style)
    ]
    .align_y(Alignment::Center)
    .into()
}

pub fn icon_svg(icon: Icon) -> Svg<'static> {
    Svg::new(assets::get_icon(icon)).width(Length::Fixed(14.0)).height(Length::Fixed(14.0))
}

pub fn icon_btn<'a, Message: Clone + 'static>(icon: Icon, tip: &'a str, msg: Message) -> iced::Element<'a, Message> {
    let btn = button(icon_svg(icon).style(|theme: &Theme, _status| icon_svg_style(theme)))
        .on_press(msg)
        .height(Length::Fixed(24.0))
        .padding([4, 6])
        .style(icon_button_style);

    let tip_content =
        container(text(tip.to_string()).size(12)).padding([6, 10]).style(tooltip_container_style);
    Tooltip::new(btn, tip_content, TooltipPosition::Bottom).gap(8).into()
}

pub fn fmt_ms(i18n: desktop_i18n::I18n, ms: u64) -> String {
    let ts = (ms / 1000) as i64;
    let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(ts) else {
        return i18n.__("暂无").to_string();
    };
    let Ok(fmt) =
        time::format_description::parse_borrowed::<2>("[year]-[month]-[day] [hour]:[minute]")
    else {
        return i18n.__("暂无").to_string();
    };
    dt.format(&fmt).unwrap_or_else(|_| i18n.__("暂无").to_string())
}

pub fn fmt_usd(v: f64) -> String {
    format!("US${:.4}", v)
}

#[cfg(test)]
#[path = "utils_tests.rs"]
mod utils_tests;
