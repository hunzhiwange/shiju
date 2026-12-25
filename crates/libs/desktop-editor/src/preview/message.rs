use iced::widget::text_editor::Action;
use iced_code_editor::Message as EditorMessage;

#[derive(Debug, Clone, Copy)]
pub enum TabFileAction {
    CopyPath,
    CopyRelativePath,
    RevealInFileTree,
    RevealInFinder,
    #[cfg(not(target_arch = "wasm32"))]
    OpenInTerminal,
}

#[derive(Debug, Clone)]
pub enum PreviewMessage {
    Open(String),
    OpenStandalone,
    ToggleMarkdownPreview,
    ToggleMarkdownTask(iced::widget::Id, crate::components::markdown_editor::TaskToggle),
    HoverFile(std::path::PathBuf, usize, usize),
    DocumentLink(String),
    ProjectLink { root: String, url: String },

    OpenSnapshot {
        key: String,
        path: String,
        title: String,
        content: String,
    },

    OpenLoaded {
        path: String,
        content: String,
        truncated: bool,
    },
    OpenFailed {
        path: String,
        error: String,
    },

    Select(String),

    Close(String),

    SearchChanged(String),

    SearchNext,

    SearchPrev,

    GotoLineChanged(String),

    GotoLineSubmit,

    SelectStartLineChanged(String),

    SelectStartColChanged(String),

    SelectEndLineChanged(String),

    SelectEndColChanged(String),

    ToggleSelectMode(bool),

    SelectionEditorAction(Action),

    ReadOnlyEditorAction(Action),

    BlankEditorAction(Action),

    EditorEvent(EditorMessage),

    SearchToggle,

    SearchEditorAction(Action),

    CopySearchMatches,

    ContextMenuOpen(String, usize, usize, f32, f32),

    ContextMenuOpenForActiveEditor(f32, f32),

    ContextMenuCopy,

    ContextMenuCut,

    ContextMenuPaste,

    ContextMenuDelete,

    ContextMenuClose,

    FullscreenOverlayEntered,

    FullscreenOverlayExited,

    #[cfg(not(target_arch = "wasm32"))]
    EditorMouseEntered,

    #[cfg(not(target_arch = "wasm32"))]
    EditorMouseExited,

    #[cfg(not(target_arch = "wasm32"))]
    LspHoverEntered,

    #[cfg(not(target_arch = "wasm32"))]
    LspHoverExited,

    #[cfg(not(target_arch = "wasm32"))]
    LspHoverAction(Action),

    #[cfg(not(target_arch = "wasm32"))]
    LspHoverCopy,

    #[cfg(not(target_arch = "wasm32"))]
    LspHoverCopyExpired(std::time::Instant),

    #[cfg(not(target_arch = "wasm32"))]
    LspHoverMenuHovered(bool),

    #[cfg(not(target_arch = "wasm32"))]
    LspCompletionSelected(usize),

    #[cfg(not(target_arch = "wasm32"))]
    LspCompletionClosed,

    #[cfg(not(target_arch = "wasm32"))]
    LspCompletionNavigateUp,

    #[cfg(not(target_arch = "wasm32"))]
    LspCompletionNavigateDown,

    #[cfg(not(target_arch = "wasm32"))]
    LspCompletionConfirm,

    #[cfg(not(target_arch = "wasm32"))]
    LspToggleDisabled(bool),

    TraceBack,

    TraceForward,

    SaveFile,

    SaveFilePath {
        path: String,
        notify: bool,
    },

    SaveFileFinished {
        path: String,
        content: String,
        notify: bool,
        result: Result<(), String>,
    },

    AutoSaveDelayElapsed {
        tab_id: iced::widget::Id,
        revision: u64,
    },

    WindowUnfocused,

    AutoSaveModeChanged(config_ui::PreviewAutoSaveMode),

    PathSegmentClicked(String, Option<(f32, f32)>),

    CloseNavPopup,

    NavPopupSelect(String, bool),

    TabRightClicked(String, f32, f32),

    TabMenuClose,

    MoveTab { path: String, to: usize },

    TabMenuCloseLeft(String),

    TabMenuCloseRight(String),

    TabMenuCloseAll,

    TabMenuFileAction { path: String, action: TabFileAction },
}
