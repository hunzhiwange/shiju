use crate::{Shell, TerminalTheme};
#[cfg(not(target_arch = "wasm32"))]
use iced::widget::{Id, pane_grid::{Direction, Pane, ResizeEvent, Target}};
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentAction {
    OpenLink,
    RevealInFinder,
    OpenWithDefaultApp,
    CopyLink,
    NewTerminal,
    Split(Direction),
    Copy,
    Paste,
    PasteText,
    SelectAll,
    Clear,
    AskInChat,
    InsertInChat,
    CloseTab,
}

#[derive(Debug, Clone, Copy)]
pub enum TabCloseScope {
    Left,
    Right,
    All,
}

impl TabCloseScope {
    pub fn targets(self, tabs: &[u64], anchor: u64) -> &[u64] {
        let Some(index) = tabs.iter().position(|&id| id == anchor) else {
            return &[];
        };
        match self {
            Self::Left => &tabs[..index],
            Self::Right => &tabs[index + 1..],
            Self::All => tabs,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TerminalMessage {
    ThemeSelected(TerminalTheme),
    FontSelected(String),
    FontSizeChanged(f32),
    FontSizePreview(f32),
    FontSizePreviewCommit,
    FontSizePreviewCommitDue(u64),
    ShellSelected(Shell),
    ConfigSaveDue(u64),
    ConfigSaved(Result<(), String>),
    Add,
    #[cfg(not(target_arch = "wasm32"))]
    OpenDroppedPaths(Id, Pane, Vec<std::path::PathBuf>),
    #[cfg(not(target_arch = "wasm32"))]
    PasteDroppedPaths(u64, Vec<std::path::PathBuf>),
    Duplicate(u64),
    #[cfg(not(target_arch = "wasm32"))]
    AddToPane(Pane),
    #[cfg(not(target_arch = "wasm32"))]
    ToggleSplitMenu(Pane),
    #[cfg(not(target_arch = "wasm32"))]
    CloseSplitMenu,
    #[cfg(not(target_arch = "wasm32"))]
    Split(Id, Pane, Direction),
    #[cfg(not(target_arch = "wasm32"))]
    ResizePane(Id, ResizeEvent),
    #[cfg(not(target_arch = "wasm32"))]
    DockTab(Id, Pane, u64, Target),
    #[cfg(not(target_arch = "wasm32"))]
    SwapTabs(Id, u64, u64),
    #[cfg(not(target_arch = "wasm32"))]
    TogglePaneMaximized(Id, Pane),
    Select(u64),
    Close(u64),
    CloseTabs(u64, TabCloseScope),
    ReapRetired,
    #[cfg(not(target_arch = "wasm32"))]
    CheckpointWorkspace,
    #[cfg(not(target_arch = "wasm32"))]
    SelectProject(String),
    #[cfg(not(target_arch = "wasm32"))]
    ToggleProjects,
    #[cfg(not(target_arch = "wasm32"))]
    NewGroup,
    #[cfg(not(target_arch = "wasm32"))]
    DuplicateGroup(u64),
    #[cfg(not(target_arch = "wasm32"))]
    SelectGroup(u64),
    #[cfg(not(target_arch = "wasm32"))]
    MoveGroup(u64, u64),
    #[cfg(not(target_arch = "wasm32"))]
    CloseGroup(u64),
    #[cfg(not(target_arch = "wasm32"))]
    CloseGroups(u64, TabCloseScope),
    #[cfg(not(target_arch = "wasm32"))]
    GroupMenuOpen(u64, iced::Point),
    #[cfg(not(target_arch = "wasm32"))]
    GroupMenuClose,
    #[cfg(not(target_arch = "wasm32"))]
    RenameGroupStart(u64, String),
    #[cfg(not(target_arch = "wasm32"))]
    RenameGroupChanged(String),
    #[cfg(not(target_arch = "wasm32"))]
    RenameGroupSave,
    #[cfg(not(target_arch = "wasm32"))]
    RenameGroupCancel,
    #[cfg(not(target_arch = "wasm32"))]
    PtyEvent(Id, iced_term::Event),
    #[cfg(not(target_arch = "wasm32"))]
    Event(iced_term::Event),
    #[cfg(target_arch = "wasm32")]
    Event(()),
    RenameStart(u64),
    RenameChanged(u64, String),
    RenameSave(u64),
    RenameCancel(u64),
    TabContextOpen(u64, f32, f32),
    TabContextClose,
    #[cfg(not(target_arch = "wasm32"))]
    ContentMenuOpen(u64, iced::Point),
    #[cfg(not(target_arch = "wasm32"))]
    ContentMenuClose,
    #[cfg(not(target_arch = "wasm32"))]
    ContentMenuAction(u64, ContentAction),
    #[cfg(not(target_arch = "wasm32"))]
    ClipboardShortcut(Id, ContentAction),
    #[cfg(not(target_arch = "wasm32"))]
    PasteResolved(iced::widget::Id, Option<String>),
    DragStarted,
    #[cfg(not(target_arch = "wasm32"))]
    ToggleFullscreen,
}

#[derive(Debug, Clone)]
pub enum Message {
    Terminal(TerminalMessage),
    Batch(Vec<Message>),
    Hide,
}
