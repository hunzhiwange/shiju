use std::path::Path;

use super::preview_breadcrumb_segments;
#[cfg(not(target_arch = "wasm32"))]
use super::BadgeTone;
use iced::Theme;

#[cfg(not(target_arch = "wasm32"))]
use super::{
    active_preview_lsp_badge_colors, active_preview_lsp_badge_dot_color,
    active_preview_lsp_badge_state,
};

#[test]
fn preview_breadcrumb_segments_use_relative_path_inside_project() {
    let segments =
        preview_breadcrumb_segments(Path::new("/tmp/demo/src/main.rs"), Some("/tmp/demo"));

    assert_eq!(segments, vec!["src".to_string(), "main.rs".to_string()]);
}

#[test]
fn preview_breadcrumb_segments_fall_back_to_absolute_path_outside_project() {
    let segments =
        preview_breadcrumb_segments(Path::new("/tmp/other/notes/todo.md"), Some("/tmp/demo"));

    assert_eq!(segments, vec!["/tmp/other/notes/todo.md".to_string()]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_state_keeps_label_short_for_ready_server() {
    let (label, tone) = active_preview_lsp_badge_state(Some("rust-analyzer"), false, true);

    assert_eq!(label, "LSP");
    assert_eq!(tone, BadgeTone::Ready);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_state_marks_syncing_servers_with_working_tone() {
    let (label, tone) = active_preview_lsp_badge_state(Some("rust-analyzer"), true, true);

    assert_eq!(label, "LSP");
    assert_eq!(tone, BadgeTone::Working);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_state_uses_lsp_label_for_unavailable_language_service() {
    let (label, tone) = active_preview_lsp_badge_state(None, false, true);

    assert_eq!(label, "LSP");
    assert_eq!(tone, BadgeTone::Error);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_state_marks_plain_text_without_language_service() {
    let (label, tone) = active_preview_lsp_badge_state(None, false, false);

    assert_eq!(label, "Plain Text");
    assert_eq!(tone, BadgeTone::Neutral);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_uses_editor_theme_palette() {
    let theme = Theme::Dark;
    let palette = theme.extended_palette();
    let (background, text_color, border_color) =
        active_preview_lsp_badge_colors(&theme, BadgeTone::Ready);

    assert_eq!(background, palette.success.base.color.scale_alpha(0.12));
    assert_eq!(text_color, palette.success.base.color);
    assert_eq!(border_color, palette.success.base.color.scale_alpha(0.32));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_dot_uses_editor_theme_palette() {
    let theme = Theme::Dark;
    let palette = theme.extended_palette();

    assert_eq!(
        active_preview_lsp_badge_dot_color(&theme, BadgeTone::Neutral),
        palette.background.strong.color
    );
}
