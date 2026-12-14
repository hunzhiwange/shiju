use iced::{Border, Color};

use super::DiffRenderCtx;
use super::DiffViewState;
use super::GitDiffLineRange;

pub fn selected_border() -> Border {
    Border { width: 1.0, color: Color::from_rgba8(255, 210, 0, 0.95), radius: 2.0.into() }
}

pub fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r * (1.0 - t) + b.r * t,
        a.g * (1.0 - t) + b.g * t,
        a.b * (1.0 - t) + b.b * t,
        1.0,
    )
}

fn active_range<'a>(app: &'a DiffViewState<'_>) -> Option<&'a GitDiffLineRange> { app.active_range }

pub fn is_range_selected(app: &DiffViewState<'_>, file: &str, line: usize, is_old: bool) -> bool {
    let Some(r) = active_range(app) else {
        return false;
    };
    if r.file != file || r.is_old != is_old {
        return false;
    }
    let (a, b) = if r.start <= r.end { (r.start, r.end) } else { (r.end, r.start) };
    line >= a && line <= b
}

pub fn is_diff_selected(
    app: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    file: &str,
    line: usize,
    is_old: bool,
) -> bool {
    is_range_selected(app, file, line, is_old)
        || render_ctx.is_diff_line_selected(file, line, is_old)
}

pub fn is_diff_hovered(app: &DiffViewState<'_>, file: &str, line: usize, is_old: bool) -> bool {
    app.hovered_line
        .is_some_and(|(f, l, o)| f == file && *l == line && *o == is_old)
}
