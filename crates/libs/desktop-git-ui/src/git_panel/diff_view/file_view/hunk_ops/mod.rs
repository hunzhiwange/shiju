use iced::{Color, Element};

use crate::git_panel::diff_view::DiffRenderCtx;
use crate::DiffTheme;
use crate::git_panel::diff_view::{DiffViewState, DiffMessage as Message};
use similar::DiffOp;

use super::standard;
use crate::git_panel::utils::Lang;

mod deletes;
mod inserts;
mod replaces;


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
