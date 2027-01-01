use crate::{DiffTheme, git_panel::types::{ConventionalCommitType, GitWorktreeOption}};
use iced::widget::text_editor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandDirection {
    Up,
    Down,
    All,
}

#[derive(Debug, Clone)]
pub enum GitMessage {
    RemoteAnimationTick,
    ShowHistory(bool),
    ResizeHistory(iced::widget::pane_grid::ResizeEvent),
    RefreshRepository,
    LoadMoreHistory,
    RepositoryReady {
        path: String,
        generation: u64,
        result:
            Result<crate::git_panel::repository_ops::RepositorySnapshot, desktop_i18n::workflow::Feedback>,
    },
    SelectHistoryCommit(String),
    History(super::repository::history::Message),
    HistoryDetailReady {
        path: String,
        generation: u64,
        sha: String,
        result: Result<crate::git_panel::repository_ops::HistoryDetail, desktop_i18n::workflow::Feedback>,
    },
    SelectHistoryFile(usize),
    OpenHistoryFileMenu(usize),
    CloseHistoryFileMenu,
    PreviewHistoryFile(usize),
    CopyHistoryFile(usize),
    RunRemote(crate::git_panel::repository_ops::RemoteAction),
    RemoteFinished {
        path: String,
        action: crate::git_panel::repository_ops::RemoteAction,
        result: Result<Option<vw_api_git::GitTrackingStatus>, desktop_i18n::workflow::Feedback>,
    },
    RefreshGitPanelData,

    RefreshWorktreeOptions,

    WorktreeOptionsReady {
        project_path: String,
        result: Result<Vec<GitWorktreeOption>, String>,
    },

    SelectGitWorktree(GitWorktreeOption),

    ToggleGitWorktreeMenu(bool),

    RefreshChangedFiles,

    ChangedFilesReady {
        repo_path: Option<String>,
        files: Vec<String>,
    },

    RefreshDiffFileMetas,

    DiffFileMetasReady {
        repo_path: Option<String>,
        metas: Vec<crate::git_panel::ops::DiffFileMeta>,
    },

    LoadDiffContent(String),

    DiffContentReady {
        repo_path: Option<String>,
        file: String,
        old_content: String,
        new_content: String,
    },

    ToggleDiffHighlight(bool),

    ToggleFullscreen,

    ToggleHalfFullscreen,

    ToggleDiffLineSelection(String, usize, bool, String),

    DiffDragSelectStart(String, usize, bool, String),

    DiffDragSelectHover(String, usize, bool),

    DiffDragSelectEnd,

    OpenDiffContextMenu {
        file: String,
        line: usize,
        is_old: bool,
        text: String,
        x: f32,
        y: f32,
    },

    CloseDiffContextMenu,

    OpenDiffFileMenu(String),
    OpenChatFileMenu(String),
    DiffFileAction(desktop_chat_tools::card_input::FileMenuAction),

    CloseDiffFileMenu,

    PreviewDiffFile(String),
    RevealDiffFile(String),

    CopyDiffFile {
        file: String,
        deleted_content: Option<String>,
    },

    RevertDiffFile(String),

    OpenDiffCommentDraft,

    SelectDiffContextStageLines,

    ClearDiffContextStageLines,

    DiscardDiffSelection,

    InsertDiffSelectionToChat,

    DiffHoverEnter(String, usize, bool),

    DiffHoverExit(String, usize, bool),

    DiffCommentEditorAction(text_editor::Action),

    DiffCommentCancel,

    DiffCommentSubmit,

    CopyDiffSelection,
    AddDiffToNote(desktop_ui_controls::text_editor_context_menu::NoteTarget),

    OpenDiffCopyMode(String),

    OpenCopyModalWithText(String),

    OpenCopyModalFromPath(String),

    CloseCopyModal,

    ToggleCopyModalColored(bool),

    CopyModalEditorAction(text_editor::Action),

    CopyModalCodeEditorEvent(iced_code_editor::Message),

    CopyModalCopyCurrent,

    InsertCopyModalToChatCurrent,

    InsertCopyModalToChat(String),

    OpenCustomDiffModal,

    CloseCustomDiffModal,

    CustomDiffTitleChanged(String),

    CustomDiffBeforeEditorAction(text_editor::Action),

    CustomDiffAfterEditorAction(text_editor::Action),

    CustomDiffSwap,

    OpenCustomDiffResult {
        title: String,
        before: String,
        after: String,
    },

    OpenChatTextDiff {
        title: String,
        file: String,
        before: String,
        after: String,
    },

    CloseChatTextDiff,

    InsertDiffSelectionComment,

    ConfirmDiscardFile(String),

    CancelDiscardFile,

    DiscardFile(String),

    DiscardHunk(String, usize),

    RevertLineDelete(String, usize),

    RevertLineRestore(String, usize, usize),

    ToggleExpandHunk(String, usize),

    ToggleExpandFile(String),
    ToggleTextDiff(crate::state::TextDiffPreview),

    FocusFile(String),

    DiffScrollChanged {
        offset_y: f32,
        viewport_h: f32,
    },

    DiffThemeSelected(DiffTheme),

    ExpandContext(String, usize, ExpandDirection),

    CommitMessageChanged(String),

    CommitTypeSelected(ConventionalCommitType),

    CommitScopeChanged(String),

    CommitDescriptionChanged(String),

    CommitDescriptionEditorAction(text_editor::Action),

    ToggleCommitDescription,

    FilterHelpOpen,

    FilterHelpClose,

    ToggleFilterOptions(bool),

    FilterQueryChanged(String),

    FilterToggleIncluded(bool),

    FilterToggleExcluded(bool),

    FilterToggleNew(bool),

    FilterToggleModified(bool),

    FilterToggleDeleted(bool),

    ClearFilters,

    ToggleStageFile(String, bool),

    ToggleStageHunk(String, usize, bool),

    ToggleStageLine(String, usize, bool),

    ToggleStageOldLine(String, usize, bool),

    SelectAllFileLines(String),

    SelectAllVisibleFileLines(Vec<String>),

    InvertVisibleFileLines(Vec<String>),

    SetVisibleFilesSelected { files: Vec<String>, selected: bool },

    ClearAllFileLines(String),

    HoverFileHeaderEnter(String),

    HoverFileHeaderExit(String),

    HoverGitPanelHeaderEnter,

    HoverGitPanelHeaderExit,

    CommitSelected,

    StageAll,

    StageAllFinished(Result<(), String>),

    CommitAll,

    CommitSelectedFinished(Result<(), String>),
}
