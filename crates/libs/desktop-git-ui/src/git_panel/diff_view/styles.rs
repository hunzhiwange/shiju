use iced::widget::{MouseArea, Row, Space, container};
use iced::{Background, Border, Color, Element, Length};

use super::{DiffViewState, DiffMessage as Message};

use super::{DIFF_SPLIT_DIVIDER_WIDTH, DiffSplitPaneTone, markers};

pub fn is_dark_theme(theme: &iced::Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

pub fn blend_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r * (1.0 - t) + b.r * t,
        a.g * (1.0 - t) + b.g * t,
        a.b * (1.0 - t) + b.b * t,
        a.a * (1.0 - t) + b.a * t,
    )
}

pub fn diff_pane_base_background(theme: &iced::Theme, tone: DiffSplitPaneTone) -> Color {
    let ext = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    match tone {
        DiffSplitPaneTone::Neutral => {
            if is_dark {
                ext.background.base.color.scale_alpha(0.08)
            } else {
                ext.background.base.color.scale_alpha(0.96)
            }
        }
        DiffSplitPaneTone::Empty => {
            if is_dark {
                ext.background.weak.color.scale_alpha(0.08)
            } else {
                ext.background.weak.color.scale_alpha(0.36)
            }
        }
        DiffSplitPaneTone::Add => {
            if is_dark {
                ext.success.base.color.scale_alpha(0.34)
            } else {
                ext.success.base.color.scale_alpha(0.24)
            }
        }
        DiffSplitPaneTone::Delete => {
            if is_dark {
                ext.danger.base.color.scale_alpha(0.20)
            } else {
                ext.danger.base.color.scale_alpha(0.14)
            }
        }
    }
}

pub fn diff_pane_background(
    theme: &iced::Theme,
    tone: DiffSplitPaneTone,
    emphasized: bool,
) -> Color {
    let ext = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let base_bg = diff_pane_base_background(theme, tone);

    if emphasized {
        let hover_tint = ext.background.strong.color.scale_alpha(if is_dark { 0.12 } else { 0.04 });
        blend_color(base_bg, hover_tint, 0.22)
    } else {
        base_bg
    }
}

pub fn merge_diff_row_style(
    theme: &iced::Theme,
    tone: DiffSplitPaneTone,
    emphasized: bool,
) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(diff_pane_background(theme, tone, emphasized))),
        border: Border::default(),
        ..Default::default()
    }
}

pub fn merge_diff_row_background_style(
    theme: &iced::Theme,
    background: Color,
    emphasized: bool,
) -> iced::widget::container::Style {
    let ext = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let row_background = if emphasized {
        let hover_tint = ext.background.strong.color.scale_alpha(if is_dark { 0.12 } else { 0.04 });
        blend_color(background, hover_tint, 0.22)
    } else {
        background
    };

    iced::widget::container::Style {
        background: Some(Background::Color(row_background)),
        border: Border::default(),
        ..Default::default()
    }
}

pub fn diff_split_pane_style(
    theme: &iced::Theme,
    tone: DiffSplitPaneTone,
    emphasized: bool,
) -> iced::widget::container::Style {
    let ext = theme.extended_palette();
    let background = diff_pane_background(theme, tone, emphasized);
    let accent = match tone {
        DiffSplitPaneTone::Add => Some(ext.success.base.color),
        DiffSplitPaneTone::Delete => Some(ext.danger.base.color),
        DiffSplitPaneTone::Neutral | DiffSplitPaneTone::Empty => None,
    };
    let border_color = accent.unwrap_or(Color::TRANSPARENT).scale_alpha(0.0);

    iced::widget::container::Style {
        background: Some(Background::Color(background)),
        border: Border { width: 0.0, color: border_color, radius: 0.0.into() },
        ..Default::default()
    }
}

pub fn diff_split_pane_background_style(
    theme: &iced::Theme,
    background: Color,
    emphasized: bool,
) -> iced::widget::container::Style {
    let ext = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let pane_background = if emphasized {
        let hover_tint = ext.background.strong.color.scale_alpha(if is_dark { 0.12 } else { 0.04 });
        blend_color(background, hover_tint, 0.22)
    } else {
        background
    };

    iced::widget::container::Style {
        background: Some(Background::Color(pane_background)),
        border: Border::default(),
        ..Default::default()
    }
}

pub fn diff_split_divider_style(theme: &iced::Theme) -> iced::widget::container::Style {
    let ext = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark {
            ext.background.strong.color.scale_alpha(0.20)
        } else {
            ext.background.strong.color.scale_alpha(0.12)
        })),
        ..Default::default()
    }
}

pub fn merge_diff_row<'a, Message: 'a>(
    content: Element<'a, Message>,
    tone: DiffSplitPaneTone,
    emphasized: bool,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .style(move |theme: &iced::Theme| merge_diff_row_style(theme, tone, emphasized))
        .into()
}

pub(super) fn merged_line<M: 'static>(
    marker: markers::LineMarkerKind,
    emphasized: bool,
    selection: Element<'static, M>,
    number: Element<'static, M>,
    content: Element<'static, M>,
    background: Color,
) -> Element<'static, M> {
    let cells = iced::widget::row![
        markers::line_marker_cell_emphasis(marker, emphasized),
        selection,
        number,
        content,
    ]
    .align_y(iced::Alignment::Center)
    .width(Length::Fill);
    merge_diff_row_with_background(cells.into(), background, emphasized)
}

pub fn merge_diff_row_with_background<'a, Message: 'a>(
    content: Element<'a, Message>,
    background: Color,
    emphasized: bool,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .style(move |theme: &iced::Theme| {
            merge_diff_row_background_style(theme, background, emphasized)
        })
        .into()
}

pub fn diff_highlight_enabled(_app: &DiffViewState<'_>) -> bool {
    true
}

pub fn diff_split_pane<'a, Message: 'a>(
    content: Element<'a, Message>,
    tone: DiffSplitPaneTone,
    emphasized: bool,
) -> Element<'a, Message> {
    container(content)
        .width(Length::FillPortion(1))
        .height(Length::Shrink)
        .padding([0, 3])
        .style(move |theme: &iced::Theme| diff_split_pane_style(theme, tone, emphasized))
        .into()
}

pub fn diff_split_pane_with_background<'a, Message: 'a>(
    content: Element<'a, Message>,
    background: Color,
    emphasized: bool,
) -> Element<'a, Message> {
    container(content)
        .width(Length::FillPortion(1))
        .height(Length::Shrink)
        .style(move |theme: &iced::Theme| {
            diff_split_pane_background_style(theme, background, emphasized)
        })
        .into()
}

pub fn diff_line_number_with_background<'a, Message: 'a>(
    content: Element<'a, Message>,
    _background: Color,
) -> Element<'a, Message> {
    content
}

pub fn diff_split_divider<'a, Message: 'a>() -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fixed(DIFF_SPLIT_DIVIDER_WIDTH))
        .height(Length::Fill)
        .style(diff_split_divider_style)
        .into()
}

pub fn split_line_number_area(
    file: &str,
    line_info: Option<(usize, bool)>,
    content: &str,
    tone: markers::LineNumberTone,
) -> Element<'static, Message> {
    match line_info {
        Some((line, is_old)) => {
            MouseArea::new(markers::line_number_cell_with_tone((line + 1).to_string(), tone))
                .on_press(Message::DiffDragSelectStart(
                    file.to_string(),
                    line,
                    is_old,
                    content.to_string(),
                ))
                .on_enter(Message::DiffDragSelectHover(
                    file.to_string(),
                    line,
                    is_old,
                ))
                .into()
        }
        None => markers::empty_line_number_cell(),
    }
}

pub fn diff_split_row<'a, Message: 'a>(
    children: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    Row::with_children(children).width(Length::Fill).height(Length::Shrink).into()
}
