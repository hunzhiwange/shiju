use iced::widget::text_editor;
use vw_api_file::file::FileNodeKind;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTreeAction {
    Create(FileNodeKind),
    Open,
    RevealInFinder,
    OpenInTerminal,
    AddToChat,
    FindInFolder,
    Cut,
    Copy,
    Duplicate,
    Paste,
    CopyPath,
    CopyRelativePath,
    Rename,
    Delete,
}

impl FileTreeAction {
    pub fn available_in(&self, source: &str) -> bool {
        match self {
            Self::Create(_) => matches!(source, "tree-root" | "tree-dir" | "tree-file"),
            _ if source == "tree-root" => matches!(
                self,
                Self::RevealInFinder
                    | Self::OpenInTerminal
                    | Self::FindInFolder
                    | Self::Paste
                    | Self::CopyPath
                    | Self::CopyRelativePath
            ),
            _ => true,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ProjectMessage {
FileTreeDragCancel,
FileTreeDropTargetChanged(Option<String>),
FileTreeDropTargetReleased { project_path: String, target_directory: String },
FileTreeExternalDropRequested { project_path: String, target_directory: String, source_path: String },
FileTreeInternalDragStart { project_path: String, source_path: String },
FileTreeSelected { project_path: String, path: String, directory: bool, modifiers: iced::keyboard::Modifiers },
OpenChangedFile(String),
ToggleTreeDir(String),
FileManagerShowChanges(bool),
FileManagerFilterChanged(String),
FileManagerRefreshChanges,
FileManagerRefreshFileTree,

FileTreeRightClicked(String, String, f32, f32),
FileTreeMenuClose,
FileTreeAction(FileTreeAction),
FileTreeCreateChanged(String),
FileTreeCreateSave,
FileTreeRenameChanged(String),
FileTreeRenameSave,
FileTreeFindScopeChanged(String, String),
FileTreeFindQueryEditorAction(String, text_editor::Action),
FileTreeFindReplaceEditorAction(String, text_editor::Action),
FileTreeFindCaseSensitiveToggled(String, bool),
FileTreeFindWholeWordToggled(String, bool),
FileTreeFindRegexToggled(String, bool),
FileTreeFindQueryChanged(String, String),
FileTreeFindReplacementChanged(String, String),
FileTreeFindToggleReplace(String),
FileTreeFindToggleMultiline(String),
FileTreeFindResultsPageChanged(String, usize),
FileTreeFindRun(String),
FileTreeFindCancel(String),
FileTreeFindReplace(String, crate::state::ReplaceAction),
FileTreeFindInProject,
FileTreeFindMatchSelected {
        path: String,
        line: usize,
        column: usize,
    },
FileTreeFindTabSelected(String),
FileTreeFindTabClosed(String),
FileTreeFindTabRightClicked(String, f32, f32),
FileTreeFindTabMenuClose,
FileTreeFindTabMenuCloseLeft(String),
FileTreeFindTabMenuCloseRight(String),
FileTreeFindTabMenuCloseAll,
FileTreeDragStart(String, Option<(usize, usize)>),
FileTreeDragEnd,
}
#[derive(Debug, Clone)]
pub enum Message { None, Project(ProjectMessage) }
