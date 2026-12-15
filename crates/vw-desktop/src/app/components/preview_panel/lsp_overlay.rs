#[cfg(not(target_arch = "wasm32"))]
use crate::app::{App, Message, message::PreviewMessage};

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn map_lsp_overlay_message(msg: iced_code_editor::LspOverlayMessage) -> Message {
    use iced_code_editor::LspOverlayMessage;

    match msg {
        LspOverlayMessage::HoverFile(path, line, column) => {
            Message::Preview(PreviewMessage::HoverFile(path, line, column))
        }
        LspOverlayMessage::HoverEntered => Message::Preview(PreviewMessage::LspHoverEntered),
        LspOverlayMessage::HoverExited => Message::Preview(PreviewMessage::LspHoverExited),
        LspOverlayMessage::HoverAction(action) => {
            Message::Preview(PreviewMessage::LspHoverAction(action))
        }
        LspOverlayMessage::HoverCopy => Message::Preview(PreviewMessage::LspHoverCopy),
        LspOverlayMessage::HoverCopyExpired(started) => {
            Message::Preview(PreviewMessage::LspHoverCopyExpired(started))
        }
        LspOverlayMessage::HoverMenuHovered(hovered) => {
            Message::Preview(PreviewMessage::LspHoverMenuHovered(hovered))
        }
        LspOverlayMessage::CompletionSelected(index) => {
            Message::Preview(PreviewMessage::LspCompletionSelected(index))
        }
        LspOverlayMessage::CompletionClosed => {
            Message::Preview(PreviewMessage::LspCompletionClosed)
        }
        LspOverlayMessage::CompletionNavigateUp => {
            Message::Preview(PreviewMessage::LspCompletionNavigateUp)
        }
        LspOverlayMessage::CompletionNavigateDown => {
            Message::Preview(PreviewMessage::LspCompletionNavigateDown)
        }
        LspOverlayMessage::CompletionConfirm => {
            Message::Preview(PreviewMessage::LspCompletionConfirm)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn lsp_overlay(app: &App) -> iced::Element<'_, Message> {
    let (tabs, active_path) = crate::app::message::preview::tab::documents(app);
    let editor = active_path.and_then(|path| {
        tabs.iter().find(|tab| tab.path == path).map(|tab| &tab.editor.inner)
    });
    desktop_editor::components::preview_panel::lsp_overlay::lsp_overlay(
        active_path, app.preview_state.lsp_overlay_path.as_deref(), editor,
        &app.preview_state.lsp_overlay, app.effective_editor_theme_ref(), app.preview_state.current_font_size, app.preview_state.current_line_height,
    ).map(map_lsp_overlay_message)
}
