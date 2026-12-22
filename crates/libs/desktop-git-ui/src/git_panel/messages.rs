use super::types::*;
use crate::message_git::repository::history;
use iced::widget::text_editor;

#[derive(Debug, Clone)]
pub enum UiMessage<External> {
    CommitDescriptionEditorAction(text_editor::Action),
    ToggleCommitDescription,
    CommitMessageChanged(String),
    CommitScopeChanged(String),
    CommitSelected,
    CommitTypeSelected(ConventionalCommitType),
    HoverGitPanelHeaderEnter,
    HoverGitPanelHeaderExit,
    LoadMoreHistory,
    RefreshRepository,
    RunRemote(super::repository_ops::RemoteAction),
    SetVisibleFilesSelected { files: Vec<String>, selected: bool },
    SelectGitWorktree(GitWorktreeOption),
    SelectHistoryCommit(String),
    History(history::Message),
    ShowHistory(bool),
    ResizeHistory(iced::widget::pane_grid::ResizeEvent),
    ToggleFilterOptions(bool),
    ToggleFullscreen,
    ToggleGitWorktreeMenu(bool),
    ToggleHalfFullscreen,
    OpenTerminal,
    ToggleSummary,
    External(External),
}
