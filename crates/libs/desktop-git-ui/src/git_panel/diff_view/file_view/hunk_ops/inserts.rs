use iced::widget::{MouseArea, container, row, text};
use iced::{Color, Element, Length};

use crate::DiffTheme;
use crate::git_panel::diff_view::{DiffViewState, DiffMessage as Message};

use super::super::super::super::utils::{Lang, render_line_content};
use super::super::super::markers::{
    LineMarkerKind, LineNumberTone, line_marker_cell_emphasis, line_number_cell_with_tone,
};
use super::super::super::selection::{is_diff_hovered, is_diff_selected};
use super::super::super::wrap_diff_row_with_context_menu;
use super::super::super::{
    DiffSplitPaneTone, diff_highlight_enabled, diff_line_number_with_background,
    diff_split_divider, diff_split_pane, diff_split_pane_with_background, diff_split_row,
    merge_diff_row, merge_diff_row_with_background, split_line_number_area,
};
use super::super::diff_line_select_button;
use crate::git_panel::diff_view::DiffRenderCtx;

pub fn render_insert_ops(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    new_index: usize,
    new_len: usize,
    new_lines: &[&str],
    lang: Lang,
    effective_theme: DiffTheme,
    add_line_bg: Color,
    add_word_bg: Color,
    _hover_color: Color,
    _hover_mix: f32,
    _hover_tint: Color,
    _has_selection: bool,
    _is_modified: bool,
) -> Vec<Element<'static, Message>> {
    let mut elems = Vec::with_capacity(new_len);
    for k in 0..new_len {
        let new_idx = new_index + k;
        let content = new_lines.get(new_idx).unwrap_or(&"");
        let new_num = (new_idx + 1).to_string();
        let selected = is_diff_selected(app, render_ctx, file, new_idx, false);
        let hovered = is_diff_hovered(app, file, new_idx, false);
        let hovered_or_selected = hovered || selected;
        let new_num_area: Element<'static, Message> =
            MouseArea::new(line_number_cell_with_tone(new_num.clone(), LineNumberTone::Add))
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
        let new_num_area = diff_line_number_with_background(new_num_area, add_line_bg);

        let content_row = render_line_content(
            content,
            lang,
            effective_theme,
            diff_highlight_enabled(app),
            &[],
            Color::TRANSPARENT,
            add_word_bg,
        );
        let content_area: Element<'static, Message> =
            MouseArea::new(container(content_row).width(Length::Fill))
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
        let line_checked = render_ctx.is_new_line_staged(file, new_idx);
        let stage_cb = diff_line_select_button(
            line_checked,
            Message::ToggleStageLine(file.to_string(), new_idx, !line_checked),
            render_ctx.read_only,
        );

        if app.merge_view {
            let r = merge_diff_row_with_background(
                container(
                    row![
                        line_marker_cell_emphasis(LineMarkerKind::Add, hovered_or_selected),
                        stage_cb,
                        new_num_area,
                        container(content_area).padding([0, 2])
                    ]
                    .align_y(iced::Alignment::Center),
                )
                .width(Length::Fill)
                .into(),
                add_line_bg,
                hovered_or_selected,
            );
            let wrapped = MouseArea::new(r)
                .on_enter(Message::DiffHoverEnter(
                    file.to_string(),
                    new_idx,
                    false,
                ))
                .on_exit(Message::DiffHoverExit(
                    file.to_string(),
                    new_idx,
                    false,
                ));
            elems.push(wrap_diff_row_with_context_menu(
                app,
                file,
                new_idx,
                false,
                (*content).to_string(),
                wrapped.into(),
            ));
        } else {
            let left_num_area =
                split_line_number_area(file, None, content, LineNumberTone::Neutral);
            let right_num_area =
                split_line_number_area(file, Some((new_idx, false)), content, LineNumberTone::Add);
            let right_num_area = diff_line_number_with_background(right_num_area, add_line_bg);
            let left_part = diff_split_pane(
                container(
                    row![left_num_area, container(text("")).width(Length::Fill)]
                        .width(Length::Fill),
                )
                .padding([0, 2])
                .into(),
                DiffSplitPaneTone::Empty,
                hovered_or_selected,
            );

            let right_part = diff_split_pane_with_background(
                container(
                    row![
                        right_num_area,
                        line_marker_cell_emphasis(LineMarkerKind::Add, hovered_or_selected),
                        stage_cb,
                        content_area
                    ]
                    .spacing(4)
                    .align_y(iced::Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([0, 2])
                .into(),
                add_line_bg,
                hovered_or_selected,
            );
            let r = merge_diff_row(
                container(diff_split_row([left_part, diff_split_divider(), right_part]))
                    .width(Length::Fill)
                    .into(),
                DiffSplitPaneTone::Add,
                hovered_or_selected,
            );
            let wrapped = MouseArea::new(r)
                .on_enter(Message::DiffHoverEnter(
                    file.to_string(),
                    new_idx,
                    false,
                ))
                .on_exit(Message::DiffHoverExit(
                    file.to_string(),
                    new_idx,
                    false,
                ));
            elems.push(wrap_diff_row_with_context_menu(
                app,
                file,
                new_idx,
                false,
                (*content).to_string(),
                wrapped.into(),
            ));
        }
    }

    elems
}
