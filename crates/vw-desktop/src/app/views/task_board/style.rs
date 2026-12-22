use crate::app::Message;
use crate::app::components::system_settings_common::icon_svg;
use desktop_assets::assets::Icon;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_segment_button_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{button, container, row, svg, text, tooltip};
use iced::{Alignment, Border, Color, Element, Font, Length, Padding, Theme};

pub(super) const HEADER_HEIGHT: f32 = 48.0;
pub(super) const PANEL_INSET: f32 = 18.0;
pub(super) const SCROLL_INSET: f32 = 7.0;

pub(super) fn rail_surface(theme: &Theme) -> container::Style {
    surface(theme, 0.042)
}

pub(super) fn sidebar_surface(theme: &Theme) -> container::Style {
    surface(theme, 0.025)
}

pub(super) fn sidebar_view_surface(
    theme: &Theme,
    selected: bool,
    hovered: bool,
) -> container::Style {
    let ink = theme.palette().text;
    container::Style {
        background: if selected {
            Some(ink.scale_alpha(0.065).into())
        } else if hovered {
            Some(ink.scale_alpha(0.05).into())
        } else {
            None
        },
        border: iced::border::rounded(7),
        ..Default::default()
    }
}

pub(super) fn muted_icon(theme: &Theme, _: svg::Status) -> svg::Style {
    svg::Style { color: Some(theme.palette().text.scale_alpha(0.72)) }
}

pub(super) fn panel_heading(icon: Icon, title: &str) -> Element<'static, Message> {
    let icon = container(icon_svg(icon, 17.0).style(muted_icon))
        .center(32)
        .style(|theme| outlined_surface(theme, 0.05, 8.0));
    let title = container(
        SingleLineLabel::new(title.to_owned(), 20.0)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
    )
    .width(Length::Fill)
    .padding(Padding::ZERO.top(4));
    row![icon, title].spacing(8).align_y(Alignment::Center).width(Length::Fill).into()
}

pub(super) fn dark_tooltip<'a>(
    target: impl Into<Element<'a, Message>>,
    label: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    tooltip(
        target,
        container(text(label).size(12).wrapping(text::Wrapping::WordOrGlyph))
            .max_width(320)
            .padding([5, 8])
            .style(tooltip_dark_style),
        tooltip::Position::Bottom,
    )
    .gap(5)
    .padding(0)
    .into()
}

pub(super) fn outlined_surface(theme: &Theme, tint: f32, radius: f32) -> container::Style {
    let ink = theme.palette().text;
    container::Style {
        background: Some(ink.scale_alpha(tint).into()),
        border: Border { color: ink.scale_alpha(0.11), width: 1.0, radius: radius.into() },
        ..Default::default()
    }
}

pub(super) fn create_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    let accent = theme.palette().primary;
    style.background = match status {
        button::Status::Hovered => Some(accent.scale_alpha(0.12).into()),
        button::Status::Pressed => Some(accent.scale_alpha(0.18).into()),
        _ => None,
    };
    style.border = iced::border::rounded(8);
    style
}

pub(super) fn quiet_action(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    let ink = theme.palette().text;
    style.background = match status {
        button::Status::Hovered => Some(ink.scale_alpha(0.06).into()),
        button::Status::Pressed => Some(ink.scale_alpha(0.10).into()),
        _ => None,
    };
    style.border = iced::border::rounded(7);
    style
}

pub(super) fn toolbar_icon_button(
    theme: &Theme,
    status: button::Status,
    active: bool,
) -> button::Style {
    let mut style = quiet_action(theme, status);
    if active {
        let tint = match status {
            button::Status::Pressed => 0.15,
            button::Status::Hovered => 0.12,
            _ => 0.08,
        };
        style.background = Some(theme.palette().text.scale_alpha(tint).into());
    }
    style
}

pub(super) fn toolbar_icon_action<'a>(
    icon: Icon,
    label: &'a str,
    active: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let trigger = button(container(icon_svg(icon, 14.0).style(muted_icon)).center(16.0))
        .padding(7)
        .style(move |theme, status| toolbar_icon_button(theme, status, active))
        .on_press_maybe(on_press);
    if active {
        trigger.into()
    } else {
        tooltip(trigger, text(label).size(12), tooltip::Position::Bottom)
            .gap(5)
            .padding(6)
            .style(tooltip_dark_style)
            .into()
    }
}

pub(super) fn filter_count_surface(theme: &Theme) -> container::Style {
    let palette = theme.palette();
    container::Style {
        background: Some(palette.primary.scale_alpha(0.17).into()),
        text_color: Some(palette.text),
        border: iced::border::rounded(4),
        ..Default::default()
    }
}

pub(super) fn filter_save_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = primary_action_btn_style(theme, status);
    let palette = theme.palette();
    if status != button::Status::Disabled {
        let opacity = match status {
            button::Status::Hovered => 0.86,
            button::Status::Pressed => 0.74,
            _ => 1.0,
        };
        style.background = Some(palette.text.scale_alpha(opacity).into());
        style.text_color = palette.background;
    }
    style.border = iced::border::rounded(7);
    style
}

pub(super) fn task_entry_button(
    theme: &Theme,
    status: button::Status,
    selected: bool,
) -> button::Style {
    let mut style = quiet_action(theme, status);
    if selected {
        let ink = theme.palette().text;
        let tint = match status {
            button::Status::Pressed => 0.14,
            button::Status::Hovered => 0.11,
            _ => 0.075,
        };
        style.background = Some(ink.scale_alpha(tint).into());
        style.border.width = 1.0;
        style.border.color = ink.scale_alpha(0.13);
    }
    style
}

pub(super) fn filter_chip_surface(theme: &Theme) -> container::Style {
    let mut style = surface(theme, 0.032);
    style.border =
        Border { color: theme.palette().text.scale_alpha(0.09), width: 1.0, radius: 7.0.into() };
    style
}

pub(super) fn filter_group_surface(theme: &Theme) -> container::Style {
    let mut style = surface(theme, 0.032);
    style.border =
        Border { color: theme.palette().text.scale_alpha(0.10), width: 1.0, radius: 9.0.into() };
    style
}

fn surface(theme: &Theme, tint: f32) -> container::Style {
    let palette = theme.palette();
    let background = palette.background;
    let ink = palette.text;
    container::Style {
        background: Some(
            Color::from_rgb(
                background.r + (ink.r - background.r) * tint,
                background.g + (ink.g - background.g) * tint,
                background.b + (ink.b - background.b) * tint,
            )
            .into(),
        ),
        ..Default::default()
    }
}

pub(super) fn navigation_button(
    theme: &Theme,
    status: button::Status,
    selected: bool,
) -> button::Style {
    let mut style = settings_segment_button_style(theme, status, selected);
    let palette = theme.palette();
    style.background = match status {
        button::Status::Pressed => Some(palette.text.scale_alpha(0.10).into()),
        button::Status::Hovered if !selected => Some(palette.text.scale_alpha(0.06).into()),
        _ if selected => Some(palette.primary.scale_alpha(0.15).into()),
        _ => None,
    };
    style.text_color = palette.text.scale_alpha(if selected { 1.0 } else { 0.76 });
    style.border = Border { radius: 8.0.into(), ..Default::default() };
    style
}
