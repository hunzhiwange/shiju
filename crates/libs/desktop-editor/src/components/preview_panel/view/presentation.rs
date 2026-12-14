#[cfg(not(target_arch = "wasm32"))]
use iced::{Color, Theme};
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BadgeTone {
    Ready,
    Working,
    Error,
    Neutral,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn active_preview_lsp_badge_dot_color(theme: &Theme, tone: BadgeTone) -> Color {
    let palette = theme.extended_palette();
    match tone {
        BadgeTone::Ready => palette.success.base.color,
        BadgeTone::Working => palette.warning.base.color,
        BadgeTone::Error => palette.danger.base.color,
        BadgeTone::Neutral => palette.background.strong.color,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn active_preview_lsp_badge_colors(
    theme: &Theme,
    tone: BadgeTone,
) -> (Color, Color, Color) {
    let palette = theme.extended_palette();
    match tone {
        BadgeTone::Ready => (
            palette.success.base.color.scale_alpha(0.12),
            palette.success.base.color,
            palette.success.base.color.scale_alpha(0.32),
        ),
        BadgeTone::Working => (
            palette.warning.base.color.scale_alpha(0.12),
            palette.warning.base.color,
            palette.warning.base.color.scale_alpha(0.32),
        ),
        BadgeTone::Error => (
            palette.danger.base.color.scale_alpha(0.10),
            palette.danger.base.color,
            palette.danger.base.color.scale_alpha(0.26),
        ),
        BadgeTone::Neutral => (
            palette.background.weak.color,
            palette.background.weak.text,
            palette.background.strong.color.scale_alpha(0.18),
        ),
    }
}

pub(super) fn preview_breadcrumb_segments(
    active_path: &Path,
    project_path: Option<&str>,
) -> Vec<String> {
    if let Some(relative) = project_relative_segments(active_path, project_path) {
        return relative;
    }

    vec![active_path.to_string_lossy().to_string()]
}

fn project_relative_segments(
    active_path: &Path,
    project_path: Option<&str>,
) -> Option<Vec<String>> {
    let project_path = Path::new(project_path?);

    relative_segments_from_root(active_path, project_path).or_else(|| {
        let active_canonical = active_path.canonicalize().ok()?;
        let project_canonical = project_path.canonicalize().ok()?;
        relative_segments_from_root(&active_canonical, &project_canonical)
    })
}

fn relative_segments_from_root(active_path: &Path, project_root: &Path) -> Option<Vec<String>> {
    let relative = active_path.strip_prefix(project_root).ok()?;
    let segments = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();

    if segments.is_empty() { None } else { Some(segments) }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn active_preview_lsp_badge_state(
    lsp_server_key: Option<&'static str>,
    has_progress: bool,
    has_language: bool,
) -> (&'static str, BadgeTone) {
    if lsp_server_key.is_some() {
        if has_progress { ("LSP", BadgeTone::Working) } else { ("LSP", BadgeTone::Ready) }
    } else if has_language {
        ("LSP", BadgeTone::Error)
    } else {
        ("Plain Text", BadgeTone::Neutral)
    }
}


#[cfg(test)] mod tests;
#[cfg(test)] mod view_tests;
#[cfg(test)] mod mod_tests;
