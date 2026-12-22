use crate::git_panel::messages::UiMessage;
use crate::message_git::messages as message;
use crate::page::Message;
pub(super) fn map(value: UiMessage<Message>) -> Message {
    map_into(value, std::convert::identity)
}

pub(super) fn map_into<E>(value: UiMessage<E>, map: impl Fn(Message) -> E) -> E {
    let message = match value {
        UiMessage::CommitDescriptionEditorAction(value) => {
            Message::Git(message::GitMessage::CommitDescriptionEditorAction(value))
        }
        UiMessage::ToggleCommitDescription => {
            Message::Git(message::GitMessage::ToggleCommitDescription)
        }
        UiMessage::CommitMessageChanged(value) => {
            Message::Git(message::GitMessage::CommitMessageChanged(value))
        }
        UiMessage::CommitScopeChanged(value) => {
            Message::Git(message::GitMessage::CommitScopeChanged(value))
        }
        UiMessage::CommitSelected => Message::Git(message::GitMessage::CommitSelected),
        UiMessage::CommitTypeSelected(value) => {
            Message::Git(message::GitMessage::CommitTypeSelected(value))
        }
        UiMessage::HoverGitPanelHeaderEnter => {
            Message::Git(message::GitMessage::HoverGitPanelHeaderEnter)
        }
        UiMessage::HoverGitPanelHeaderExit => {
            Message::Git(message::GitMessage::HoverGitPanelHeaderExit)
        }
        UiMessage::LoadMoreHistory => Message::Git(message::GitMessage::LoadMoreHistory),
        UiMessage::RefreshRepository => Message::Git(message::GitMessage::RefreshRepository),
        UiMessage::RunRemote(value) => Message::Git(message::GitMessage::RunRemote(value)),
        UiMessage::SetVisibleFilesSelected { files, selected } => {
            Message::Git(message::GitMessage::SetVisibleFilesSelected { files, selected })
        }
        UiMessage::SelectGitWorktree(value) => {
            Message::Git(message::GitMessage::SelectGitWorktree(value))
        }
        UiMessage::SelectHistoryCommit(value) => {
            Message::Git(message::GitMessage::SelectHistoryCommit(value))
        }
        UiMessage::History(value) => Message::Git(message::GitMessage::History(value)),
        UiMessage::ShowHistory(value) => Message::Git(message::GitMessage::ShowHistory(value)),
        UiMessage::ResizeHistory(event) => Message::Git(message::GitMessage::ResizeHistory(event)),
        UiMessage::ToggleFilterOptions(value) => {
            Message::Git(message::GitMessage::ToggleFilterOptions(value))
        }
        UiMessage::ToggleFullscreen => Message::Git(message::GitMessage::ToggleFullscreen),
        UiMessage::ToggleGitWorktreeMenu(value) => {
            Message::Git(message::GitMessage::ToggleGitWorktreeMenu(value))
        }
        UiMessage::ToggleHalfFullscreen => Message::Git(message::GitMessage::ToggleHalfFullscreen),
        UiMessage::OpenTerminal => Message::OpenTerminal,
        UiMessage::ToggleSummary => Message::ToggleSummary,
        UiMessage::External(value) => return value,
    };
    map(message)
}
