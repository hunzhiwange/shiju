use crate::git_panel::diff_view::history;
use crate::git_panel::diff_view::history::HistoryAction;
use crate::git_panel::diff_view::history::HistoryEvent;
use crate::message_git::messages::GitMessage;
use crate::page::Message;
use crate::page::ViewContext;
use iced::Element;
use vw_api_git::GitHistoryFileDto;

pub(crate) fn view_history_diff(
    app: &ViewContext,
    index: usize,
    file: &GitHistoryFileDto,
) -> Element<'static, Message> {
    history::view_history_diff(
        app.app_theme,
        app.git.git_repository.selected.as_deref(),
        index,
        file,
        |diff| {
            let key = history::file_key(app.git.git_repository.selected.as_deref(), &file.path);
            let mut context: super::DiffRenderCtx<'_> = diff.context;
            context.selected_diff_lines = app.git.git_diff_selected_lines.iter()
                .filter(|line| line.file == key)
                .map(|line| (line.file.as_str(), line.line, line.is_old))
                .collect();
            let [background, add_line, add_word, del_line, del_word] = diff.colors;
            super::file_view::view_file(
                app,
                &context,
                &file.path,
                file.old_content.as_deref().zip(file.new_content.as_deref()),
                false,
                diff.status,
                file.insertions,
                file.deletions,
                diff.theme,
                background,
                add_line,
                add_word,
                del_line,
                del_word,
                matches!(
                    diff.status,
                    super::super::utils::FileStatus::Modified
                        | super::super::utils::FileStatus::Renamed
                ),
            )
            .map(move |message| match &message {
                Message::Git(
                    GitMessage::DiffDragSelectStart(file, ..)
                    | GitMessage::DiffDragSelectHover(file, ..)
                    | GitMessage::OpenDiffContextMenu { file, .. },
                ) if file == &key => HistoryEvent::Browse(message),
                Message::Git(GitMessage::CopyDiffSelection | GitMessage::AddDiffToNote(_) | GitMessage::CloseDiffContextMenu) => {
                    HistoryEvent::Browse(message)
                }
                _ => project_event(message),
            })
        },
    )
    .map(|action| match action {
        HistoryAction::SelectFile(index) => Message::Git(GitMessage::SelectHistoryFile(index)),
        HistoryAction::OpenMenu(index) => Message::Git(GitMessage::OpenHistoryFileMenu(index)),
        HistoryAction::CloseMenu => Message::Git(GitMessage::CloseHistoryFileMenu),
        HistoryAction::PreviewFile(index) => Message::Git(GitMessage::PreviewHistoryFile(index)),
        HistoryAction::CopyFile(index) => Message::Git(GitMessage::CopyHistoryFile(index)),
        HistoryAction::Browse(message) => message,
        HistoryAction::None => Message::None,
    })
}
fn project_event(message: Message) -> HistoryEvent<Message> {
    match message {
        Message::Git(GitMessage::ToggleExpandFile(_)) => HistoryEvent::ToggleFile,
        Message::Git(GitMessage::OpenDiffFileMenu(_)) => HistoryEvent::OpenMenu,
        Message::Git(GitMessage::CloseDiffFileMenu) => HistoryEvent::CloseMenu,
        Message::Git(GitMessage::PreviewDiffFile(_)) => HistoryEvent::PreviewFile,
        Message::Git(GitMessage::CopyDiffFile { .. }) => HistoryEvent::CopyFile,
        event @ Message::Git(
            GitMessage::RevealDiffFile(_)
            | GitMessage::ExpandContext(..)
            | GitMessage::ToggleExpandHunk(..)
            | GitMessage::DiffHoverEnter(..)
            | GitMessage::DiffHoverExit(..),
        ) => HistoryEvent::Browse(event),
        _ => HistoryEvent::Blocked,
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
pub(crate) mod tests;
