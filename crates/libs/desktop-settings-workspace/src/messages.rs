use crate::state::*;
use config_worktree::WorktreeSettings;
use vw_api_project::ProjectDto;
use vw_api_worktree::WorktreeDeletionPreflight;
#[derive(Debug, Clone)]
pub enum WorktreeSettingsMessage {
    Managed(ManagedMessage),
    Cleanup(CleanupMessage),
    Refresh,
    Cancel,
    Save,
    TabSelected(ProjectManagementTab),
    ProjectSelected(String),
    RevealFinished(Result<(), String>),
    RootChanged(String),
    CountChanged(String),
    FetchChanged(bool),
    CleanupChanged(bool),
    AskChanged(bool),
    Loaded {
        identity: WorktreeSettingsIdentity,
        generation: u64,
        result: Result<(WorktreeSettings, String), String>,
    },
    Saved {
        identity: WorktreeSettingsIdentity,
        generation: u64,
        result: Result<WorktreeSettings, String>,
    },
}


#[derive(Debug, Clone)]
pub enum ManagedMessage {
    Refresh,
    Retry {
        project: String,
        worktree: String,
    },
    Retried {
        identity: WorktreeSettingsIdentity,
        target: (String, String),
        result: Result<(), String>,
    },
    MenuOpened(String, iced::Point),
    MenuClosed,
    Reveal(String),
    CopyPath(String),
    GitDeleteRequested(String),
    GitDeleteCanceled,
    GitDeleteConfirmed,
    GitDeleted {
        identity: WorktreeSettingsIdentity,
        generation: u64,
        result: Result<(), String>,
    },
    Loaded {
        identity: WorktreeSettingsIdentity,
        generation: u64,
        result: Result<ProjectWorktreeInventory, String>,
    },
    Open {
        project: String,
        worktree: String,
    },
    Prepared {
        identity: WorktreeSettingsIdentity,
        navigation: u64,
        target: (String, String),
        result: Result<(ProjectDto, String), String>,
    },
    Preflight {
        project: String,
        worktree: String,
    },
    PreflightLoaded {
        identity: WorktreeSettingsIdentity,
        generation: u64,
        target: (String, String),
        result: Result<WorktreeDeletionPreflight, String>,
    },
    Used {
        identity: WorktreeSettingsIdentity,
        result: Result<(), String>,
    },
}
#[derive(Debug, Clone)]
pub enum CleanupMessage {
    Refresh,
    Loaded {
        identity: WorktreeSettingsIdentity,
        generation: u64,
        result: Result<WorktreeCleanupProject, String>,
    },
    Cancel,
    Ignored(bool),
    Confirm,
    Deleted {
        identity: WorktreeSettingsIdentity,
        generation: u64,
        target: (String, String),
        result: Result<(), String>,
    },
}
