use desktop_assets::assets::{self, Icon};
pub use desktop_assets::assets::file_icon_for;
use desktop_ui_controls::icons::file_icon_svg;
use iced::widget::svg::{self, Svg};
use iced::{Background, Border, Color, Length};
use unicode_width::UnicodeWidthChar;

pub fn menu_button_style(
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let hovered = matches!(status, iced::widget::button::Status::Hovered);

    let bg = if hovered {
        Some(Background::Color(Color::from_rgba(
            theme.palette().primary.r,
            theme.palette().primary.g,
            theme.palette().primary.b,
            0.10,
        )))
    } else {
        None
    };

    iced::widget::button::Style {
        background: bg,
        border: Border {
            radius: 6.0.into(),
            width: 0.0,
            color: theme.palette().primary,
        },
        text_color: theme.palette().text,
        ..Default::default()
    }
}

pub fn small_icon_svg<'a>(icon: Icon) -> Svg<'a> {
    Svg::new(assets::get_icon(icon))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .style(|theme: &iced::Theme, _status| svg::Style { color: Some(theme.palette().text) })
}

pub fn file_tab_icon_svg<'a>(icon: Icon) -> Svg<'a> {
    file_icon_svg(icon, 14.0)
}

pub fn truncate_title(s: &str, max: usize) -> String {
    let mut out = String::new();

    for (i, ch) in s.chars().enumerate() {
        if i >= max {
            out.push('…');
            break;
        }
        out.push(ch);
    }

    out
}

pub(crate) fn estimate_tab_title_width_px(title: &str) -> f32 {
    let width_units = title
        .chars()
        .take(40)
        .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(1) as f32)
        .sum::<f32>();

    (width_units * 7.2).max(32.0)
}

pub(crate) fn estimate_tab_width_px(title: &str) -> f32 {
    16.0 + 22.0 + 12.0 + 12.0 + estimate_tab_title_width_px(title)
}
