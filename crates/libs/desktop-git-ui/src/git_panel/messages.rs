use iced::widget::text_editor;
use super::types::*;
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
    ShowHistory(bool),
    ToggleFilterOptions(bool),
    ToggleFullscreen,
    ToggleGitWorktreeMenu(bool),
    ToggleHalfFullscreen,
    OpenTerminal,
    ToggleSummary,
    External(External),
}
