use iced::widget::{MouseArea, container, row, text};
use iced::{Background, Border, Color, Element, Length};

use desktop_assets::assets::Icon;
use crate::DiffTheme;
use crate::git_panel::diff_view::{DiffViewState, DiffMessage as Message};

use super::super::super::ui::small_plain_icon_button;
use super::super::super::utils::{Lang, render_line_content};
use super::super::markers::{
    LineMarkerKind, LineNumberTone, empty_line_number_cell, line_marker_cell_emphasis,
};
use super::super::selection::{is_diff_hovered, is_diff_selected};
use super::super::wrap_diff_row_with_context_menu;
use super::super::{
    DiffRenderCtx, DiffSplitPaneTone, diff_highlight_enabled, diff_split_divider, diff_split_pane,
    diff_split_row, merge_diff_row, split_line_number_area,
};
use super::diff_line_select_spacer;
use super::start_end::GapRange;

pub fn gap_summary_text_style(theme: &iced::Theme) -> iced::widget::text::Style {
    let ext = theme.extended_palette();
    let is_dark =
        theme.palette().background.r + theme.palette().background.g + theme.palette().background.b
            < 1.5;

    iced::widget::text::Style {
        color: Some(if is_dark {
            theme.palette().text.scale_alpha(0.98)
        } else {
            ext.background.strong.text.scale_alpha(0.92)
        }),
    }
}

pub fn gap_expand_container_style(theme: &iced::Theme) -> iced::widget::container::Style {
    let ext = theme.extended_palette();
    let is_dark =
        theme.palette().background.r + theme.palette().background.g + theme.palette().background.b
            < 1.5;

    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark {
            ext.background.weak.color.scale_alpha(0.28)
        } else {
            ext.background.weak.color.scale_alpha(0.82)
        })),
        border: Border {
            width: 1.0,
            color: ext.background.strong.color.scale_alpha(if is_dark { 0.24 } else { 0.10 }),
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

fn gap_summary_chip(
    hidden_count: usize,
    locale: config_ui::DesktopLocale,
) -> Element<'static, Message> {
    container(
        text(
            desktop_i18n::I18n::new(locale)
                .format("%u 行未修改", &[hidden_count.into()])
                .expect("valid gap count"),
        )
        .size(12)
        .style(gap_summary_text_style),
    )
    .padding([1, 4])
    .into()
}

pub fn render_gap(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    old_lines: &[&str],
    range: GapRange,
    lang: Lang,
    effective_theme: DiffTheme,
    bg_default: Color,
    _hover_tint: Color,
    _has_selection: bool,
) -> Vec<Element<'static, Message>> {
    let mut elements: Vec<Element<'static, Message>> = Vec::new();

    let gap_len = range.end_old.saturating_sub(range.start_old);
    if gap_len == 0 {
        return elements;
    }

    let (exp_down, exp_up) =
        app.context_expansions.get(&(file.to_string(), range.gap_id)).cloned().unwrap_or((0, 0));

    let default_ctx = 3;

    let visible_top = default_ctx + exp_down;
    let visible_bottom = default_ctx + exp_up;

    let render_line = |k: usize| {
        let old_idx = range.start_old + k;
        let new_idx = range.start_new + k;

        let content = old_lines.get(old_idx).unwrap_or(&"");

        let new_num = (new_idx + 1).to_string();
        let hovered_or_selected = is_diff_selected(app, render_ctx, file, old_idx, true)
            || is_diff_selected(app, render_ctx, file, new_idx, false)
            || is_diff_hovered(app, file, old_idx, true)
            || is_diff_hovered(app, file, new_idx, false);

        let new_num_area: Element<'static, Message> =
            MouseArea::new(super::super::markers::line_number_cell_with_tone(
                new_num.clone(),
                LineNumberTone::Neutral,
            ))
            .on_press(Message::DiffDragSelectStart(
                file.to_string(),
                new_idx,
                false,
                (*content).to_string(),
            ))
            .on_enter(Message::DiffDragSelectHover(
                file.to_string(),
                new_idx,
                false,
            ))
            .into();

        if app.merge_view {
            let content_row = render_line_content(
                content,
                lang,
                effective_theme,
                diff_highlight_enabled(app),
                &[],
                bg_default,
                bg_default,
            );

            let content_area: Element<'static, Message> =
                MouseArea::new(container(content_row).width(Length::Fill).padding([0, 2]))
                    .on_press(Message::DiffDragSelectStart(
                        file.to_string(),
                        new_idx,
                        false,
                        (*content).to_string(),
                    ))
                    .on_enter(Message::DiffDragSelectHover(
                        file.to_string(),
                        new_idx,
                        false,
                    ))
                    .into();

            let r = row![
                line_marker_cell_emphasis(LineMarkerKind::None, hovered_or_selected),
                diff_line_select_spacer(),
                new_num_area,
                content_area
            ];

            let r = container(r).width(Length::Fill);

            wrap_diff_row_with_context_menu(
                app,
                file,
                old_idx,
                true,
                (*content).to_string(),
                MouseArea::new(r)
                    .on_enter(Message::DiffHoverEnter(
                        file.to_string(),
                        old_idx,
                        true,
                    ))
                    .on_exit(Message::DiffHoverExit(
                        file.to_string(),
                        old_idx,
                        true,
                    ))
                    .into(),
            )
        } else {
            let left_num_area = split_line_number_area(
                file,
                Some((old_idx, true)),
                content,
                LineNumberTone::Neutral,
            );
            let right_num_area = split_line_number_area(
                file,
                Some((new_idx, false)),
                content,
                LineNumberTone::Neutral,
            );
            let left_row = render_line_content(
                content,
                lang,
                effective_theme,
                diff_highlight_enabled(app),
                &[],
                bg_default,
                bg_default,
            );
            let right_row = render_line_content(
                content,
                lang,
                effective_theme,
                diff_highlight_enabled(app),
                &[],
                bg_default,
                bg_default,
            );

            let left_area: Element<'static, Message> =
                MouseArea::new(container(left_row).width(Length::Fill).padding([0, 2]))
                    .on_press(Message::DiffDragSelectStart(
                        file.to_string(),
                        old_idx,
                        true,
                        (*content).to_string(),
                    ))
                    .on_enter(Message::DiffDragSelectHover(
                        file.to_string(),
                        old_idx,
                        true,
                    ))
                    .into();

            let right_area: Element<'static, Message> =
                MouseArea::new(container(right_row).width(Length::Fill).padding([0, 2]))
                    .on_press(Message::DiffDragSelectStart(
                        file.to_string(),
                        new_idx,
                        false,
                        (*content).to_string(),
                    ))
                    .on_enter(Message::DiffDragSelectHover(
                        file.to_string(),
                        new_idx,
                        false,
                    ))
                    .into();

            let left_part = diff_split_pane(
                container(
                    row![left_num_area, left_area]
                        .spacing(4)
                        .align_y(iced::Alignment::Center)
                        .width(Length::Fill),
                )
                .padding([0, 2])
                .into(),
                DiffSplitPaneTone::Neutral,
                hovered_or_selected,
            );
            let right_part = diff_split_pane(
                container(
                    row![right_num_area, right_area]
                        .spacing(4)
                        .align_y(iced::Alignment::Center)
                        .width(Length::Fill),
                )
                .padding([0, 2])
                .into(),
                DiffSplitPaneTone::Neutral,
                hovered_or_selected,
            );
            let r = merge_diff_row(
                container(diff_split_row([
                    line_marker_cell_emphasis(LineMarkerKind::None, hovered_or_selected),
                    left_part,
                    diff_split_divider(),
                    right_part,
                ]))
                .width(Length::Fill)
                .into(),
                DiffSplitPaneTone::Neutral,
                hovered_or_selected,
            );

            wrap_diff_row_with_context_menu(
                app,
                file,
                old_idx,
                true,
                (*content).to_string(),
                MouseArea::new(r)
                    .on_enter(Message::DiffHoverEnter(
                        file.to_string(),
                        old_idx,
                        true,
                    ))
                    .on_exit(Message::DiffHoverExit(
                        file.to_string(),
                        old_idx,
                        true,
                    ))
                    .into(),
            )
        }
    };

    let vis_top = std::cmp::min(visible_top, gap_len);
    let vis_bottom = std::cmp::min(visible_bottom, gap_len);
    let total = vis_top.saturating_add(vis_bottom);

    if total >= gap_len {
        for k in 0..gap_len {
            elements.push(render_line(k));
        }
    } else {

        for k in 0..vis_top {
            elements.push(render_line(k));
        }

        let hidden_count = gap_len.saturating_sub(total);
        let expand_content = container(
            row![
                gap_summary_chip(hidden_count, app.desktop_locale),
                iced::widget::Space::new().width(Length::Fill).height(Length::Shrink),
                small_plain_icon_button(
                    Some(Icon::ChevronUp),
                    desktop_i18n::I18n::new(app.desktop_locale).__("展开上方").to_owned(),
                    Message::ExpandContext(
                        file.to_string(),
                        range.gap_id,
                        crate::git_panel::diff_view::ExpandDirection::Up,
                    ),
                ),
                small_plain_icon_button(
                    Some(Icon::ChevronDown),
                    desktop_i18n::I18n::new(app.desktop_locale).__("展开下方").to_owned(),
                    Message::ExpandContext(
                        file.to_string(),
                        range.gap_id,
                        crate::git_panel::diff_view::ExpandDirection::Down,
                    ),
                ),
                small_plain_icon_button(
                    Some(Icon::ArrowsFullscreen),
                    desktop_i18n::I18n::new(app.desktop_locale).__("全部展开").to_owned(),
                    Message::ExpandContext(
                        file.to_string(),
                        range.gap_id,
                        crate::git_panel::diff_view::ExpandDirection::All,
                    ),
                ),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        )
        .width(Length::Fill)
        .padding([3, 6])
        .style(gap_expand_container_style);
        let expand_btn: Element<'static, Message> = if app.merge_view {
            container(
                row![
                    line_marker_cell_emphasis(LineMarkerKind::None, false),
                    diff_line_select_spacer(),
                    empty_line_number_cell(),
                    expand_content
                ]
                .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .into()
        } else {
            let left_part = diff_split_pane(
                container(
                    row![empty_line_number_cell(), container(text("")).width(Length::Fill)]
                        .width(Length::Fill),
                )
                .padding([0, 2])
                .into(),
                DiffSplitPaneTone::Empty,
                false,
            );
            let right_part = diff_split_pane(
                container(
                    row![empty_line_number_cell(), expand_content]
                        .spacing(4)
                        .align_y(iced::Alignment::Center)
                        .width(Length::Fill),
                )
                .padding([0, 2])
                .into(),
                DiffSplitPaneTone::Empty,
                false,
            );
            merge_diff_row(
                container(diff_split_row([
                    line_marker_cell_emphasis(LineMarkerKind::None, false),
                    left_part,
                    diff_split_divider(),
                    right_part,
                ]))
                .width(Length::Fill)
                .into(),
                DiffSplitPaneTone::Empty,
                false,
            )
        };
        elements.push(expand_btn);

        for k in (gap_len.saturating_sub(vis_bottom))..gap_len {
            elements.push(render_line(k));
        }
    }

    elements
}
