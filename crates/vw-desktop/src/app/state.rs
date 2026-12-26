use iced::widget::Id;
use iced::Point;
use std::collections::HashMap;

#[cfg(not(target_arch = "wasm32"))]
use crate::app::lsp::LspEvent;
#[cfg(not(target_arch = "wasm32"))]
use crate::app::lsp::LspServiceManager;
use crate::app::terminal::TerminalState;
use crate::app::FocusArea;

mod account;
mod agent;
mod app_state;
mod knowledge;
mod pet;
mod presentation;
mod project_worktrees;
mod runtime_tools;
mod settings;
pub(crate) mod window_state;
#[cfg(test)]
mod window_state_tests;
mod workspace;


pub(crate) use account::AccountState;
pub(crate) use agent::*;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use app_state::NativeStartupState;
pub use app_state::{
    App, ChatPanelMode, CookieConfig, QuickMessageGitCommitAction, RecentProjectMeta,
    TaskBoardViewMode, TrajectoryDetailsTab, WebBookmark,
};
pub(crate) use app_state::{
    QuickMessageHandoffState, ToastKind, WorkBrowserState,
    default_recent_project_session_auto_refresh,
    default_recent_project_session_refresh_interval_seconds,
};
pub(crate) use knowledge::*;
pub(crate) use pet::*;
pub use presentation::AppTab;
pub(crate) use presentation::{
    CustomSectionItemKind, CustomSectionMenuKey, CustomSectionModalMode, CustomSectionSortMode,
    CustomSectionTarget, ExternalOpenApp, LayoutMode, LayoutPreference, MobileLayoutState,
    ModelPopoverHover, NewSessionPlacement, RuntimePlatform, SIDEBAR_CUSTOM_SECTIONS_PREF_KEY,
    TaskStatusGroup, TopBarGatewayTab, WORK_SIDEBAR_RAIL_WIDTH, WorkResourceMode,
    WorkSidebarFilterScope, WorkSidebarFilterStatus, WorkSidebarFilterTime, WorkSidebarTab,
    WorkspaceMode,
};
#[cfg(test)]
pub(crate) use presentation::TaskGroupKey;
pub(crate) use project_worktrees::*;
pub(crate) use runtime_tools::*;
pub(crate) use settings::*;
pub(crate) use workspace::*;

mod plugin_install;
pub use plugin_install::{PluginInstallForm, PluginInstallPhase};

pub use desktop_provider_apps::AgentAppsContext;

pub(crate) use desktop_apps_ui::catalog_state::AppsCatalogState;

pub(crate) mod app_providers;


#[cfg(test)]
pub(crate) use account::AccountOperation;
#[cfg(test)]
pub(crate) use account::AccountPasswordEditorState;
#[cfg(test)]
pub(crate) use account::AccountProfileEditorState;
#[cfg(test)]
pub(crate) use account::MonthlyQuotaState;
#[cfg(test)]
pub(crate) use app_state::Notification;
#[cfg(test)]
pub(crate) use app_state::Toast;
