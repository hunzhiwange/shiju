use crate::page::ViewContext;

mod comment_editor;
mod file_view;
#[cfg(test)]
mod header;
mod history;
pub(super) use history::view_history_diff;
mod text_diff;

pub use text_diff::view_custom_text_diff;

pub(crate) use comment_editor::diff_comment_editor;

pub(super) use crate::git_panel::diff_view::DiffRenderCtx;
pub(crate) fn diff_render_ctx<'a>(app: &ViewContext<'a>) -> DiffRenderCtx<'a> {
    DiffRenderCtx {
        read_only: app.git.diff_read_only(),
        history_file: None,
        history_old_path: None,
        history_notice: None,
        selected_new_lines: app
            .git
            .staged_lines_selected
            .iter()
            .map(|(file, line)| (file.as_str(), *line))
            .collect(),
        selected_old_lines: app
            .git
            .staged_old_lines_selected
            .iter()
            .map(|(file, line)| (file.as_str(), *line))
            .collect(),
        selected_diff_lines: app
            .git
            .git_diff_selected_lines
            .iter()
            .map(|line| (line.file.as_str(), line.line, line.is_old))
            .collect(),
        selected_files: app.git.staged_files_selected.iter().map(String::as_str).collect(),
    }
}

pub(crate) fn diff_view_state<'a>(
    app: &ViewContext<'a>,
) -> crate::git_panel::diff_view::DiffViewState<'a> {
    crate::git_panel::diff_view::DiffViewState {
        read_only: app.git.diff_read_only(),
        merge_view: app.git.merge_view,
        desktop_locale: app.desktop_locale,
        expanded_hunks: &app.git.expanded_hunks,
        context_expansions: &app.git.context_expansions,
        active_range: app
            .git
            .git_diff_drag_range
            .as_ref()
            .or(app.git.git_diff_selected_range.as_ref())
            .or_else(|| app.git.git_diff_comment_draft.as_ref().map(|draft| &draft.range)),
        hovered_line: app.git.git_diff_hovered_line.as_ref(),
        context_menu: app.git.git_diff_context_menu.as_ref(),
        scroll_offset_y: app.git.git_diff_scroll_offset_y,
        scroll_viewport_h: app.git.git_diff_scroll_viewport_h,
    }
}

pub(super) fn map_diff_message(
    event: crate::git_panel::diff_view::DiffMessage,
) -> crate::page::Message {
    use crate::git_panel::diff_view::DiffMessage as Local;
    use crate::message_git::messages::GitMessage;
    use crate::page::Message;
    Message::Git(match event {
        Local::PreviewDiffFile(file) => GitMessage::PreviewDiffFile(file),
        Local::RevealDiffFile(file) => GitMessage::RevealDiffFile(file),
        Local::CopyDiffFile { file, deleted_content } => {
            GitMessage::CopyDiffFile { file, deleted_content }
        }
        Local::RevertDiffFile(file) => GitMessage::RevertDiffFile(file),
        Local::OpenDiffFileMenu(file) => GitMessage::OpenDiffFileMenu(file),
        Local::CloseDiffFileMenu => GitMessage::CloseDiffFileMenu,
        Local::ToggleStageFile(file, selected) => GitMessage::ToggleStageFile(file, selected),
        Local::SelectAllFileLines(file) => GitMessage::SelectAllFileLines(file),
        Local::ClearAllFileLines(file) => GitMessage::ClearAllFileLines(file),
        Local::ToggleExpandFile(file) => GitMessage::ToggleExpandFile(file),
        Local::DiffDragSelectStart(file, line, old, text) => {
            GitMessage::DiffDragSelectStart(file, line, old, text)
        }
        Local::DiffDragSelectHover(file, line, old) => {
            GitMessage::DiffDragSelectHover(file, line, old)
        }
        Local::DiffHoverEnter(file, line, old) => GitMessage::DiffHoverEnter(file, line, old),
        Local::DiffHoverExit(file, line, old) => GitMessage::DiffHoverExit(file, line, old),
        Local::ToggleStageLine(file, line, selected) => {
            GitMessage::ToggleStageLine(file, line, selected)
        }
        Local::ToggleStageOldLine(file, line, selected) => {
            GitMessage::ToggleStageOldLine(file, line, selected)
        }
        Local::ExpandContext(file, gap, direction) => GitMessage::ExpandContext(
            file,
            gap,
            match direction {
                crate::git_panel::diff_view::ExpandDirection::Up => {
                    crate::message_git::messages::ExpandDirection::Up
                }
                crate::git_panel::diff_view::ExpandDirection::Down => {
                    crate::message_git::messages::ExpandDirection::Down
                }
                crate::git_panel::diff_view::ExpandDirection::All => {
                    crate::message_git::messages::ExpandDirection::All
                }
            },
        ),
        Local::DiffCommentCancel => GitMessage::DiffCommentCancel,
        Local::DiffCommentSubmit => GitMessage::DiffCommentSubmit,
        Local::OpenDiffCommentDraft => GitMessage::OpenDiffCommentDraft,
        Local::SelectDiffContextStageLines => GitMessage::SelectDiffContextStageLines,
        Local::ClearDiffContextStageLines => GitMessage::ClearDiffContextStageLines,
        Local::DiscardDiffSelection => GitMessage::DiscardDiffSelection,
        Local::CopyDiffSelection => GitMessage::CopyDiffSelection,
        Local::AddDiffToNote(target) => GitMessage::AddDiffToNote(target),
        Local::InsertDiffSelectionToChat => GitMessage::InsertDiffSelectionToChat,
        Local::CloseDiffContextMenu => GitMessage::CloseDiffContextMenu,
        Local::DiffCommentEditorAction(action) => GitMessage::DiffCommentEditorAction(action),
        Local::OpenDiffContextMenu { file, line, is_old, text, x, y } => {
            GitMessage::OpenDiffContextMenu { file, line, is_old, text, x, y }
        }
    })
}

#[cfg(test)]
#[path = "header_tests.rs"]
pub(crate) mod header_tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
pub(crate) mod mod_tests;

#[cfg(test)]
#[path = "tests.rs"]
pub(crate) mod tests;
