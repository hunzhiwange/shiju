use std::ops::Range;

use iced::widget::{MouseArea, container, row, text};
use iced::{Color, Element, Length};

use crate::DiffTheme;
use crate::git_panel::diff_view::{DiffMessage as Message, DiffViewState};

use super::super::super::super::utils::{Lang, get_word_diff_ranges, render_line_content};
use super::super::super::markers::{
    LineMarkerKind, LineNumberTone, line_marker_cell_emphasis, line_number_cell_with_tone,
};
use super::super::super::selection::{is_diff_hovered, is_diff_selected};
use super::super::super::wrap_diff_row_with_context_menu;
use super::super::super::{
    DiffSplitPaneTone, diff_highlight_enabled, diff_line_number_with_background,
    diff_split_divider, diff_split_pane, diff_split_pane_with_background, diff_split_row,
    merged_line, split_line_number_area,
};
use super::super::diff_cache::WordDiffMap;
use super::super::diff_line_select_button;
use crate::git_panel::diff_view::DiffRenderCtx;

const WORD_DIFF_MAX_LINE_LEN: usize = 512;

pub fn should_compute_word_diff(
    app: &DiffViewState<'_>,
    old_len: usize,
    new_len: usize,
    old_line: &str,
    new_line: &str,
) -> bool {
    diff_highlight_enabled(app)
        && old_len == new_len
        && old_line != new_line
        && old_line.len() <= WORD_DIFF_MAX_LINE_LEN
        && new_line.len() <= WORD_DIFF_MAX_LINE_LEN
}

#[allow(clippy::too_many_arguments)]
pub fn render_replace_ops(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    old_index: usize,
    old_len: usize,
    new_index: usize,
    new_len: usize,
    old_lines: &[&str],
    new_lines: &[&str],
    lang: Lang,
    effective_theme: DiffTheme,
    add_line_bg: Color,
    add_word_bg: Color,
    del_line_bg: Color,
    del_word_bg: Color,
    hover_color: Color,
    hover_mix: f32,
    hover_tint: Color,
    has_selection: bool,
    is_modified: bool,
) -> Vec<Element<'static, Message>> {
    render_replace_ops_cached(
        app,
        render_ctx,
        file,
        old_index,
        old_len,
        new_index,
        new_len,
        old_lines,
        new_lines,
        None,
        None,
        lang,
        effective_theme,
        add_line_bg,
        add_word_bg,
        del_line_bg,
        del_word_bg,
        hover_color,
        hover_mix,
        hover_tint,
        has_selection,
        is_modified,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_replace_ops_cached(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    old_index: usize,
    old_len: usize,
    new_index: usize,
    new_len: usize,
    old_lines: &[&str],
    new_lines: &[&str],
    word_diffs: Option<&WordDiffMap>,
    row_slice: Option<Range<usize>>,
    lang: Lang,
    effective_theme: DiffTheme,
    add_line_bg: Color,
    add_word_bg: Color,
    del_line_bg: Color,
    del_word_bg: Color,
    _hover_color: Color,
    _hover_mix: f32,
    _hover_tint: Color,
    _has_selection: bool,
    _is_modified: bool,
) -> Vec<Element<'static, Message>> {
    let mut elems = Vec::new();
    let highlight_enabled = diff_highlight_enabled(app);
    let can_word_diff = old_len == new_len && highlight_enabled;

    let mut fallback_old_highlights: Vec<Vec<Range<usize>>> = Vec::new();
    let mut fallback_new_highlights: Vec<Vec<Range<usize>>> = Vec::new();
    if can_word_diff && word_diffs.is_none() {
        fallback_old_highlights = vec![vec![]; old_len];
        fallback_new_highlights = vec![vec![]; new_len];
        for k in 0..old_len {
            let old_line = old_lines.get(old_index + k).copied().unwrap_or("");
            let new_line = new_lines.get(new_index + k).copied().unwrap_or("");

            if should_compute_word_diff(app, old_len, new_len, old_line, new_line) {
                let (o, n) = get_word_diff_ranges(old_line, new_line);
                fallback_old_highlights[k] = o;
                fallback_new_highlights[k] = n;
            }
        }
    }

    fn lookup_word_ranges<'a>(
        can_word_diff: bool,
        word_diffs: Option<&'a WordDiffMap>,
        fallback: &'a [Vec<Range<usize>>],
        old_idx: usize,
        new_idx: usize,
        k: usize,
        is_old: bool,
    ) -> &'a [Range<usize>] {
        if !can_word_diff {
            return &[];
        }
        if let Some(cached) = word_diffs {
            cached
                .get(&(old_idx, new_idx))
                .map(
                    |(old_ranges, new_ranges)| {
                        if is_old { old_ranges.as_slice() } else { new_ranges.as_slice() }
                    },
                )
                .unwrap_or(&[])
        } else {
            fallback.get(k).map(Vec::as_slice).unwrap_or(&[])
        }
    }

    if app.merge_view {
        let total = old_len + new_len;
        let slice = row_slice.unwrap_or(0..total);
        let old_start = slice.start.min(old_len);
        let old_end = slice.end.min(old_len);
        for k in old_start..old_end {
            let old_idx = old_index + k;
            let content = old_lines.get(old_idx).unwrap_or(&"");
            let old_num = (old_idx + 1).to_string();
            let selected = is_diff_selected(app, render_ctx, file, old_idx, true);
            let hovered = is_diff_hovered(app, file, old_idx, true);
            let marker_emphasis = hovered || selected;
            let old_num_area: Element<'static, Message> =
                MouseArea::new(line_number_cell_with_tone(old_num.clone(), LineNumberTone::Delete))
                    .on_press(Message::DiffDragSelectStart(
                        file.to_string(),
                        old_idx,
                        true,
                        (*content).to_string(),
                    ))
                    .on_enter(Message::DiffDragSelectHover(file.to_string(), old_idx, true))
                    .into();
            let old_num_area = diff_line_number_with_background(old_num_area, del_line_bg);
            let content_row = render_line_content(
                content,
                lang,
                effective_theme,
                highlight_enabled,
                lookup_word_ranges(
                    can_word_diff,
                    word_diffs,
                    &fallback_old_highlights,
                    old_idx,
                    new_index + k,
                    k,
                    true,
                ),
                Color::TRANSPARENT,
                del_word_bg,
            );
            let content_area: Element<'static, Message> =
                MouseArea::new(container(content_row).width(Length::Fill).padding([0, 2]))
                    .on_press(Message::DiffDragSelectStart(
                        file.to_string(),
                        old_idx,
                        true,
                        (*content).to_string(),
                    ))
                    .on_enter(Message::DiffDragSelectHover(file.to_string(), old_idx, true))
                    .into();

            let old_line_checked = render_ctx.is_old_line_staged(file, old_idx);
            let stage_old_cb = diff_line_select_button(
                old_line_checked,
                Message::ToggleStageOldLine(file.to_string(), old_idx, !old_line_checked),
                render_ctx.read_only,
            );

            let r = merged_line(
                LineMarkerKind::Delete,
                marker_emphasis,
                stage_old_cb,
                old_num_area,
                content_area,
                del_line_bg,
            );
            let wrapped = MouseArea::new(r)
                .on_enter(Message::DiffHoverEnter(file.to_string(), old_idx, true))
                .on_exit(Message::DiffHoverExit(file.to_string(), old_idx, true));
            elems.push(wrap_diff_row_with_context_menu(
                app,
                file,
                old_idx,
                true,
                (*content).to_string(),
                wrapped.into(),
            ));
        }
        let new_start = slice.start.saturating_sub(old_len).min(new_len);
        let new_end = slice.end.saturating_sub(old_len).min(new_len);
        for k in new_start..new_end {
            let new_idx = new_index + k;
            let content = new_lines.get(new_idx).unwrap_or(&"");
            let new_num = (new_idx + 1).to_string();
            let selected = is_diff_selected(app, render_ctx, file, new_idx, false);
            let hovered = is_diff_hovered(app, file, new_idx, false);
            let marker_emphasis = hovered || selected;
            let new_num_area: Element<'static, Message> =
                MouseArea::new(line_number_cell_with_tone(new_num.clone(), LineNumberTone::Add))
                    .on_press(Message::DiffDragSelectStart(
                        file.to_string(),
                        new_idx,
                        false,
                        (*content).to_string(),
                    ))
                    .on_enter(Message::DiffDragSelectHover(file.to_string(), new_idx, false))
                    .into();
            let new_num_area = diff_line_number_with_background(new_num_area, add_line_bg);
            let content_row = render_line_content(
                content,
                lang,
                effective_theme,
                highlight_enabled,
                lookup_word_ranges(
                    can_word_diff,
                    word_diffs,
                    &fallback_new_highlights,
                    old_index + k,
                    new_idx,
                    k,
                    false,
                ),
                Color::TRANSPARENT,
                add_word_bg,
            );
            let content_area: Element<'static, Message> =
                MouseArea::new(container(content_row).width(Length::Fill).padding([0, 2]))
                    .on_press(Message::DiffDragSelectStart(
                        file.to_string(),
                        new_idx,
                        false,
                        (*content).to_string(),
                    ))
                    .on_enter(Message::DiffDragSelectHover(file.to_string(), new_idx, false))
                    .into();

            let line_checked = render_ctx.is_new_line_staged(file, new_idx);
            let stage_cb = diff_line_select_button(
                line_checked,
                Message::ToggleStageLine(file.to_string(), new_idx, !line_checked),
                render_ctx.read_only,
            );

            let r = merged_line(
                LineMarkerKind::Add,
                marker_emphasis,
                stage_cb,
                new_num_area,
                content_area,
                add_line_bg,
            );
            let wrapped = MouseArea::new(r)
                .on_enter(Message::DiffHoverEnter(file.to_string(), new_idx, false))
                .on_exit(Message::DiffHoverExit(file.to_string(), new_idx, false));
            elems.push(wrap_diff_row_with_context_menu(
                app,
                file,
                new_idx,
                false,
                (*content).to_string(),
                wrapped.into(),
            ));
        }
    } else {
        let count = std::cmp::max(old_len, new_len);
        let slice = row_slice.unwrap_or(0..count);
        let k_start = slice.start.min(count);
        let k_end = slice.end.min(count);
        for k in k_start..k_end {
            let has_old = k < old_len;
            let has_new = k < new_len;
            let old_idx = old_index + k;
            let new_idx = new_index + k;
            let hovered_old = has_old && is_diff_hovered(app, file, old_idx, true);
            let hovered_new = has_new && is_diff_hovered(app, file, new_idx, false);
            let hovered_any = hovered_old || hovered_new;
            let (hover_line, hover_is_old, row_text) = if has_old {
                (old_idx, true, old_lines.get(old_idx).copied().unwrap_or("").to_string())
            } else {
                (new_idx, false, new_lines.get(new_idx).copied().unwrap_or("").to_string())
            };
            let old_content = if has_old { old_lines.get(old_idx).unwrap_or(&"") } else { &"" };
            let new_content = if has_new { new_lines.get(new_idx).unwrap_or(&"") } else { &"" };

            let old_ranges = if has_old {
                lookup_word_ranges(
                    can_word_diff,
                    word_diffs,
                    &fallback_old_highlights,
                    old_idx,
                    new_idx,
                    k,
                    true,
                )
            } else {
                &[]
            };
            let new_ranges = if has_new {
                lookup_word_ranges(
                    can_word_diff,
                    word_diffs,
                    &fallback_new_highlights,
                    old_idx,
                    new_idx,
                    k,
                    false,
                )
            } else {
                &[]
            };
            let left_num_area = split_line_number_area(
                file,
                if has_old { Some((old_idx, true)) } else { None },
                &row_text,
                if has_old { LineNumberTone::Delete } else { LineNumberTone::Neutral },
            );
            let left_num_area = if has_old {
                diff_line_number_with_background(left_num_area, del_line_bg)
            } else {
                left_num_area
            };
            let right_num_area = split_line_number_area(
                file,
                if has_new { Some((new_idx, false)) } else { None },
                &row_text,
                if has_new { LineNumberTone::Add } else { LineNumberTone::Neutral },
            );
            let right_num_area = if has_new {
                diff_line_number_with_background(right_num_area, add_line_bg)
            } else {
                right_num_area
            };

            let old_part = if has_old {
                let selected = is_diff_selected(app, render_ctx, file, old_idx, true);
                let marker_emphasis = selected || hovered_any;
                let old_line_checked = render_ctx.is_old_line_staged(file, old_idx);
                let stage_old_cb = diff_line_select_button(
                    old_line_checked,
                    Message::ToggleStageOldLine(file.to_string(), old_idx, !old_line_checked),
                    render_ctx.read_only,
                );
                let row = render_line_content(
                    old_content,
                    lang,
                    effective_theme,
                    diff_highlight_enabled(app),
                    old_ranges,
                    Color::TRANSPARENT,
                    del_word_bg,
                );
                let content_area: Element<'static, Message> =
                    MouseArea::new(container(row).width(Length::Fill))
                        .on_press(Message::DiffDragSelectStart(
                            file.to_string(),
                            old_idx,
                            true,
                            old_content.to_string(),
                        ))
                        .on_enter(Message::DiffDragSelectHover(file.to_string(), old_idx, true))
                        .into();
                diff_split_pane_with_background(
                    container(
                        row![
                            left_num_area,
                            line_marker_cell_emphasis(LineMarkerKind::None, false),
                            stage_old_cb,
                            content_area
                        ]
                        .spacing(4)
                        .align_y(iced::Alignment::Center)
                        .width(Length::Fill),
                    )
                    .padding([0, 2])
                    .into(),
                    del_line_bg,
                    marker_emphasis,
                )
            } else {
                diff_split_pane(
                    container(
                        row![left_num_area, container(text("")).width(Length::Fill)]
                            .width(Length::Fill),
                    )
                    .padding([0, 2])
                    .into(),
                    DiffSplitPaneTone::Empty,
                    hovered_any,
                )
            };

            let new_part = if has_new {
                let selected = is_diff_selected(app, render_ctx, file, new_idx, false);
                let marker_emphasis = selected || hovered_any;
                let line_checked = render_ctx.is_new_line_staged(file, new_idx);
                let stage_cb = diff_line_select_button(
                    line_checked,
                    Message::ToggleStageLine(file.to_string(), new_idx, !line_checked),
                    render_ctx.read_only,
                );
                let row = render_line_content(
                    new_content,
                    lang,
                    effective_theme,
                    diff_highlight_enabled(app),
                    new_ranges,
                    Color::TRANSPARENT,
                    add_word_bg,
                );
                let content_area: Element<'static, Message> =
                    MouseArea::new(container(row).width(Length::Fill))
                        .on_press(Message::DiffDragSelectStart(
                            file.to_string(),
                            new_idx,
                            false,
                            new_content.to_string(),
                        ))
                        .on_enter(Message::DiffDragSelectHover(file.to_string(), new_idx, false))
                        .into();
                diff_split_pane_with_background(
                    container(
                        row![
                            right_num_area,
                            line_marker_cell_emphasis(LineMarkerKind::None, false),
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
                    marker_emphasis,
                )
            } else {
                diff_split_pane(
                    container(
                        row![right_num_area, container(text("")).width(Length::Fill)]
                            .width(Length::Fill),
                    )
                    .padding([0, 2])
                    .into(),
                    DiffSplitPaneTone::Empty,
                    hovered_any,
                )
            };

            let r = container(diff_split_row([old_part, diff_split_divider(), new_part]))
                .width(Length::Fill);
            let wrapped = MouseArea::new(r)
                .on_enter(Message::DiffHoverEnter(file.to_string(), hover_line, hover_is_old))
                .on_exit(Message::DiffHoverExit(file.to_string(), hover_line, hover_is_old));
            elems.push(wrap_diff_row_with_context_menu(
                app,
                file,
                hover_line,
                hover_is_old,
                row_text,
                wrapped.into(),
            ));
        }
    }

    elems
}
