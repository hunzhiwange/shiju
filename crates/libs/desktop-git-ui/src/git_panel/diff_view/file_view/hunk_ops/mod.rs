use iced::widget::Space;
use iced::{Color, Element, Length};

use crate::DiffTheme;
use crate::git_panel::diff_view::DiffRenderCtx;
use crate::git_panel::diff_view::{DiffMessage as Message, DiffViewState};
use similar::DiffOp;

use super::diff_cache::{WordDiffMap, compute_diff_line_virtual_window};
use super::standard;
use crate::git_panel::utils::Lang;

mod deletes;
mod inserts;
mod replaces;

fn op_row_count(op: &DiffOp, merge_view: bool) -> usize {
    match op {
        DiffOp::Equal { len, .. } => *len,
        DiffOp::Delete { old_len, .. } => *old_len,
        DiffOp::Insert { new_len, .. } => *new_len,
        DiffOp::Replace { old_len, new_len, .. } => {
            if merge_view {
                old_len.saturating_add(*new_len)
            } else {
                (*old_len).max(*new_len)
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_hunk_ops_virtualized(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    group: &[DiffOp],
    _hunk_index: usize,
    old_lines: &[&str],
    new_lines: &[&str],
    word_diffs: &WordDiffMap,
    lang: Lang,
    effective_theme: DiffTheme,
    bg_default: Color,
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
    let total_rows: usize = group.iter().map(|op| op_row_count(op, app.merge_view)).sum();
    let window =
        compute_diff_line_virtual_window(total_rows, app.scroll_offset_y, app.scroll_viewport_h);
    let mut col: Vec<Element<'static, Message>> = Vec::new();
    if window.top_spacer_px > 0.0 {
        col.push(Space::new().height(Length::Fixed(window.top_spacer_px)).into());
    }

    let mut row_cursor = 0usize;
    for op in group.iter() {
        let rows = op_row_count(op, app.merge_view);
        let op_end = row_cursor.saturating_add(rows);
        if op_end <= window.start || row_cursor >= window.end {
            row_cursor = op_end;
            continue;
        }
        let lo = window.start.saturating_sub(row_cursor);
        let hi = window.end.min(op_end).saturating_sub(row_cursor);
        row_cursor = op_end;

        match op {
            DiffOp::Equal { old_index, new_index, .. } => {
                for k in lo..hi {
                    let old_idx = old_index + k;
                    let new_idx = new_index + k;
                    let content = old_lines.get(old_idx).unwrap_or(&"");
                    col.push(standard::render_equal_line(
                        app,
                        render_ctx,
                        file,
                        old_idx,
                        new_idx,
                        content,
                        lang,
                        effective_theme,
                        bg_default,
                        hover_tint,
                        has_selection,
                    ));
                }
            }
            DiffOp::Delete { old_index, new_index, .. } => {
                let elems = deletes::render_delete_ops(
                    app,
                    render_ctx,
                    file,
                    old_index + lo,
                    hi - lo,
                    *new_index,
                    old_lines,
                    lang,
                    effective_theme,
                    del_line_bg,
                    del_word_bg,
                    hover_color,
                    hover_mix,
                    hover_tint,
                    has_selection,
                    is_modified,
                );
                col.extend(elems);
            }
            DiffOp::Insert { new_index, .. } => {
                let elems = inserts::render_insert_ops(
                    app,
                    render_ctx,
                    file,
                    new_index + lo,
                    hi - lo,
                    new_lines,
                    lang,
                    effective_theme,
                    add_line_bg,
                    add_word_bg,
                    hover_color,
                    hover_mix,
                    hover_tint,
                    has_selection,
                    is_modified,
                );
                col.extend(elems);
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                let elems = replaces::render_replace_ops_cached(
                    app,
                    render_ctx,
                    file,
                    *old_index,
                    *old_len,
                    *new_index,
                    *new_len,
                    old_lines,
                    new_lines,
                    Some(word_diffs),
                    Some(lo..hi),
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
                );
                col.extend(elems);
            }
        }
    }

    if window.bottom_spacer_px > 0.0 {
        col.push(Space::new().height(Length::Fixed(window.bottom_spacer_px)).into());
    }
    col
}

pub fn render_hunk_ops(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    group: &[DiffOp],
    _hunk_index: usize,
    old_lines: &[&str],
    new_lines: &[&str],
    lang: Lang,
    effective_theme: DiffTheme,
    bg_default: Color,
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
    let mut col: Vec<Element<'static, Message>> = Vec::new();
    for op in group.iter() {
        match op {
            DiffOp::Equal { old_index, new_index, len } => {
                for k in 0..*len {
                    let old_idx = old_index + k;
                    let new_idx = new_index + k;
                    let content = old_lines.get(old_idx).unwrap_or(&"");
                    col.push(standard::render_equal_line(
                        app,
                        render_ctx,
                        file,
                        old_idx,
                        new_idx,
                        content,
                        lang,
                        effective_theme,
                        bg_default,
                        hover_tint,
                        has_selection,
                    ));
                }
            }
            DiffOp::Delete { old_index, old_len, new_index } => {
                let elems = deletes::render_delete_ops(
                    app,
                    render_ctx,
                    file,
                    *old_index,
                    *old_len,
                    *new_index,
                    old_lines,
                    lang,
                    effective_theme,
                    del_line_bg,
                    del_word_bg,
                    hover_color,
                    hover_mix,
                    hover_tint,
                    has_selection,
                    is_modified,
                );
                col.extend(elems);
            }
            DiffOp::Insert { new_index, new_len, .. } => {
                let elems = inserts::render_insert_ops(
                    app,
                    render_ctx,
                    file,
                    *new_index,
                    *new_len,
                    new_lines,
                    lang,
                    effective_theme,
                    add_line_bg,
                    add_word_bg,
                    hover_color,
                    hover_mix,
                    hover_tint,
                    has_selection,
                    is_modified,
                );
                col.extend(elems);
            }
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                let elems = replaces::render_replace_ops(
                    app,
                    render_ctx,
                    file,
                    *old_index,
                    *old_len,
                    *new_index,
                    *new_len,
                    old_lines,
                    new_lines,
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
                );
                col.extend(elems);
            }
        }
    }
    col
}

#[cfg(test)]
mod inserts_tests;

#[cfg(test)]
mod mod_tests;

#[cfg(test)]
mod replaces_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod deletes_tests;
