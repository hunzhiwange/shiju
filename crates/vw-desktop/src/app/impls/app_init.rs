use std::collections::HashMap;

pub(super) use super::config;
pub(super) use super::state;
pub(super) use super::{
    App, FocusArea, Message,
    TerminalState,
    load_recent_projects_meta,
};
#[cfg(not(target_arch = "wasm32"))]
pub(super) use crate::app::lsp::LspServiceManager;

mod external_apps;
mod new;
mod settings_builders;
pub(in crate::app) mod startup;

pub(super) use desktop_settings_agents::acp::sort_acp_agents;
pub(super) use desktop_apps_ui::bookmark::load_web_bookmarks;

mod preferences;
#[cfg(not(target_arch = "wasm32"))]
mod startup_snapshot;
mod system_settings;
pub(in crate::app) mod dispatch;
