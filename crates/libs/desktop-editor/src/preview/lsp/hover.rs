use super::PreviewTab;
use std::time::{Duration, Instant};
pub fn clear_lsp_hover(
    lsp_hover_anchor: &mut Option<(String, iced_code_editor::LspPosition)>,
    lsp_hover_hide_deadline: &mut Option<Instant>,
    lsp_hover_pending: &mut Option<super::LspHoverPending>,
    lsp_overlay: &mut iced_code_editor::LspOverlayState,
    lsp_overlay_path: &mut Option<String>,
) {
    lsp_overlay.clear_hover();

    (*lsp_hover_anchor) = None;

    (*lsp_hover_pending) = None;

    (*lsp_hover_hide_deadline) = None;

    if !lsp_overlay.completion_visible {
        (*lsp_overlay_path) = None;
    }
}

pub fn process_lsp_hover_timers(
    lsp_hover_anchor: &mut Option<(String, iced_code_editor::LspPosition)>,
    lsp_hover_hide_deadline: &mut Option<Instant>,
    lsp_hover_pending: &mut Option<super::LspHoverPending>,
    lsp_overlay: &mut iced_code_editor::LspOverlayState,
    lsp_overlay_path: &mut Option<String>,
    preview_tabs: &mut Vec<PreviewTab>,
) {
    let now = Instant::now();

    if lsp_overlay.hover_visible && lsp_overlay_path.is_none() {
        tracing::debug!("[LSP HOVER] clear_lsp_hover: hover_visible=true but path is None");
        clear_lsp_hover(lsp_hover_anchor, lsp_hover_hide_deadline, lsp_hover_pending, lsp_overlay, lsp_overlay_path);
    }

    if let Some(pending) = lsp_hover_pending.take() {
        tracing::debug!("[LSP HOVER] pending ready_at={:?}, now={:?}", pending.ready_at, now);
        if now >= pending.ready_at {
            let request_sent =
                if let Some(tab) = preview_tabs.iter_mut().find(|t| t.path == pending.path) {
                    tab.editor.lsp_flush_pending_changes();
                    let result = tab.editor.lsp_request_hover_at_position(pending.position);
                    tracing::debug!("[LSP HOVER] request_hover_at_position returned {:?}", result);
                    result
                } else {
                    tracing::debug!("[LSP HOVER] tab not found for path {:?}", pending.path);
                    false
                };

            if request_sent {
                lsp_overlay.set_hover_position(pending.point);
                (*lsp_overlay_path) = Some(pending.path);
                tracing::debug!(
                    "[LSP HOVER] request sent, set_hover_position at {:?}",
                    pending.point
                );
            } else {
                (*lsp_hover_anchor) = None;
                tracing::debug!("[LSP HOVER] request NOT sent, cleared anchor");
            }
        } else {
            (*lsp_hover_pending) = Some(pending);
        }
    }

    if let Some(deadline) = (*lsp_hover_hide_deadline)
        && now >= deadline
        && !lsp_overlay.hover_interactive
    {
        clear_lsp_hover(lsp_hover_anchor, lsp_hover_hide_deadline, lsp_hover_pending, lsp_overlay, lsp_overlay_path);
    }
}

pub fn handle_lsp_hover_from_mouse(
    active_preview_path: &mut Option<String>,
    lsp_hover_anchor: &mut Option<(String, iced_code_editor::LspPosition)>,
    lsp_hover_hide_deadline: &mut Option<Instant>,
    lsp_hover_pending: &mut Option<super::LspHoverPending>,
    lsp_overlay: &mut iced_code_editor::LspOverlayState,
    lsp_overlay_path: &mut Option<String>,
    preview_nav_popup: &mut Option<(String, f32, f32, Vec<(String, bool)>)>,
    preview_tabs: &mut Vec<PreviewTab>,
    show_preview_context_menu: &mut bool,
    point: iced::Point,
) {
    if (*show_preview_context_menu) || preview_nav_popup.is_some() {
        return;
    }

    let Some(path) = active_preview_path.clone() else {
        tracing::debug!("[LSP HOVER] handle_lsp_hover_from_mouse: no active_preview_path");
        return;
    };

    if lsp_overlay.hover_interactive {
        if !lsp_overlay.hover_visible || lsp_overlay_path.as_ref() != Some(&path) {
            lsp_overlay.hover_interactive = false;
            (*lsp_hover_hide_deadline) = None;
            (*lsp_hover_pending) = None;
        } else {
            tracing::debug!("[LSP HOVER] hover_interactive=true, skipping");
            return;
        }
    }

    let anchor =
        if let Some(tab) = preview_tabs.iter().find(|t| t.path.as_str() == path.as_str()) {
            tab.editor.lsp_hover_anchor_at_point(point)
        } else {
            None
        };

    let Some((position, anchor_point)) = anchor else {
        tracing::debug!("[LSP HOVER] no anchor at point {:?}", point);
        if lsp_overlay.hover_visible && lsp_overlay_path.as_ref() == Some(&path) {
            return;
        }
        if lsp_overlay.hover_visible {
            (*lsp_hover_hide_deadline) = Some(Instant::now() + Duration::from_millis(400));
        }
        return;
    };

    tracing::debug!(
        "[LSP HOVER] got anchor: position={:?}, anchor_point={:?}",
        position,
        anchor_point
    );

    if let Some((last_path, last_position)) = lsp_hover_anchor.as_ref()
        && last_path == &path
        && last_position.line == position.line
        && last_position.character == position.character
    {
        return;
    }

    (*lsp_hover_anchor) = Some((path.clone(), position));
    lsp_overlay.hover_interactive = false;

    (*lsp_hover_pending) = Some(super::LspHoverPending {
        path,
        position,
        point: anchor_point,
        ready_at: Instant::now() + Duration::from_millis(400),
    });

    (*lsp_hover_hide_deadline) = None;
}
