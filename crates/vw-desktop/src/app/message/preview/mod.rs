use crate::app::{App, Message};
use iced::Task;

pub mod editor;
#[cfg(not(target_arch = "wasm32"))]
pub mod lsp;
mod links;
pub mod search;
pub(crate) mod snapshot;
pub mod tab;

pub use desktop_editor::preview::message::PreviewMessage;

pub(crate) fn dismiss_preview_popup_menus(app: &mut App) {
    desktop_editor::preview::tab::dismiss_preview_popup_menus(&mut tab::state(app));
}

pub fn update(app: &mut App, message: PreviewMessage) -> Task<Message> {
    match message {
        PreviewMessage::BlankEditorAction(action) => {
            if app.navigation_tabs.screen == crate::app::Screen::Preview
                && app.navigation_tabs.preview_tabs.is_empty()
            {
                app.preview_state.blank_editor.perform(action);
            }
            Task::none()
        }
        PreviewMessage::OpenStandalone => tab::open_active_in_standalone(app),
        PreviewMessage::ToggleMarkdownPreview => editor::toggle_markdown_preview(app),
        PreviewMessage::HoverFile(path, line, column) => links::open_hover_file(app, path, line, column),
        PreviewMessage::DocumentLink(url) => links::open(app, url, None),
        PreviewMessage::ProjectLink { root, url } => links::open(app, url, Some(root)),
        PreviewMessage::TabMenuFileAction { path, action } => tab::file_action(app, &path, action),
        #[cfg(not(target_arch = "wasm32"))]
        PreviewMessage::SaveFile
            if app.navigation_tabs.screen == crate::app::Screen::GitWorkbench =>
        {
            crate::app::git_workbench::save_active(app)
        }
        PreviewMessage::OpenSnapshot { key, path, title, content } => {
            snapshot::open(app, key, path, title, content)
        }
        PreviewMessage::Open(_)
        | PreviewMessage::OpenLoaded { .. }
        | PreviewMessage::OpenFailed { .. }
        | PreviewMessage::Select(_)
        | PreviewMessage::Close(_)
        | PreviewMessage::TraceBack
        | PreviewMessage::TraceForward
        | PreviewMessage::SaveFile
        | PreviewMessage::SaveFilePath { .. }
        | PreviewMessage::SaveFileFinished { .. }
        | PreviewMessage::AutoSaveDelayElapsed { .. }
        | PreviewMessage::WindowUnfocused
        | PreviewMessage::AutoSaveModeChanged(_)
        | PreviewMessage::CloseNavPopup
        | PreviewMessage::NavPopupSelect(_, _)
        | PreviewMessage::PathSegmentClicked(_, _)
        | PreviewMessage::TabRightClicked(_, _, _)
        | PreviewMessage::TabMenuClose
        | PreviewMessage::TabMenuCloseLeft(_)
        | PreviewMessage::TabMenuCloseRight(_)
        | PreviewMessage::TabMenuCloseAll => tab::update(app, message),

        PreviewMessage::SearchChanged(_)
        | PreviewMessage::SearchNext
        | PreviewMessage::SearchPrev
        | PreviewMessage::GotoLineChanged(_)
        | PreviewMessage::GotoLineSubmit
        | PreviewMessage::SearchToggle
        | PreviewMessage::SearchEditorAction(_)
        | PreviewMessage::CopySearchMatches => search::update(app, message),

        PreviewMessage::SelectStartLineChanged(_)
        | PreviewMessage::SelectStartColChanged(_)
        | PreviewMessage::SelectEndLineChanged(_)
        | PreviewMessage::SelectEndColChanged(_)
        | PreviewMessage::ToggleSelectMode(_)
        | PreviewMessage::SelectionEditorAction(_)
        | PreviewMessage::ReadOnlyEditorAction(_)
        | PreviewMessage::ToggleMarkdownTask(..)
        | PreviewMessage::EditorEvent(_)
        | PreviewMessage::ContextMenuOpen(_, _, _, _, _)
        | PreviewMessage::ContextMenuOpenForActiveEditor(_, _)
        | PreviewMessage::ContextMenuCopy
        | PreviewMessage::ContextMenuCut
        | PreviewMessage::ContextMenuPaste
        | PreviewMessage::ContextMenuDelete
        | PreviewMessage::ContextMenuClose
        | PreviewMessage::FullscreenOverlayEntered
        | PreviewMessage::FullscreenOverlayExited => editor::update(app, message),

        #[cfg(not(target_arch = "wasm32"))]
        PreviewMessage::EditorMouseEntered | PreviewMessage::EditorMouseExited => {
            editor::update(app, message)
        }

        #[cfg(not(target_arch = "wasm32"))]
        PreviewMessage::LspHoverEntered
        | PreviewMessage::LspHoverExited
        | PreviewMessage::LspHoverAction(_)
        | PreviewMessage::LspHoverCopy
        | PreviewMessage::LspHoverCopyExpired(_)
        | PreviewMessage::LspHoverMenuHovered(_)
        | PreviewMessage::LspCompletionSelected(_)
        | PreviewMessage::LspCompletionClosed
        | PreviewMessage::LspCompletionNavigateUp
        | PreviewMessage::LspCompletionNavigateDown
        | PreviewMessage::LspCompletionConfirm
        | PreviewMessage::LspToggleDisabled(_) => editor::update(app, message),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn tick_lsp(app: &mut App) -> Task<Message> {
    lsp::tick(app)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "lsp_tests.rs"]
mod lsp_tests;

#[cfg(test)]
#[path = "search_tests.rs"]
mod search_tests;
