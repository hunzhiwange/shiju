use crate::app::cli_workbench::Event;
use crate::app::{App, Message, Screen, TerminalState, project_dirs};
use desktop_terminal::workspace::{read_json, write_json};
use iced::Task;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StartupSurface {
    Home,
    Terminal(String),
    ProjectTerminal(Option<String>),
    Workbench,
}

fn storage_dir() -> Option<PathBuf> {
    if !crate::app::config::gateway_client_endpoint().is_loopback() {
        return None;
    }
    project_dirs().map(|dirs| dirs.data_local_dir().join("terminal-workspaces"))
}

fn project_file(storage: &Path, project: &str) -> PathBuf {
    let key = hex::encode(Sha256::digest(project.as_bytes()));
    storage.join(key).with_extension("json")
}

pub(crate) fn save(project: &str, terminal: &mut TerminalState) {
    let Some(storage) = storage_dir() else { return };
    if let Err(error) = terminal.save_workspace(&project_file(&storage, project)) {
        tracing::warn!(kind = ?error.kind(), "failed to save local terminal workspace");
    }
}

pub(crate) fn restore(project: &str, terminal: &mut TerminalState) -> bool {
    let Some(storage) = storage_dir() else { return false };
    match terminal.restore_workspace(&project_file(&storage, project), Path::new(project)) {
        Ok(restored) => restored,
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "failed to restore local terminal workspace");
            false
        }
    }
}

pub(crate) fn remember_project(project: &str) {
    let endpoint = crate::app::config::gateway_client_endpoint();
    let Some(storage) = crate::app::cli_workbench::workspace::storage_dir(&endpoint) else {
        return;
    };
    if let Err(error) = write_json(&storage.join("active-project.json"), &project) {
        tracing::warn!(kind = ?error.kind(), "failed to save last selected project");
    }
}

fn read_project(storage: &Path) -> Option<String> {
    match read_json(&storage.join("active-project.json")) {
        Ok(project) => project,
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "failed to read last selected project");
            None
        }
    }
}

pub(crate) fn checkpoint(app: &mut App) {
    if let Some(project) = app.terminal_project_path().map(str::to_owned) {
        save(&project, &mut app.terminal);
    }
}

pub(crate) fn flush(app: &mut App) {
    checkpoint(app);
    for (project, terminal) in &mut app.terminals_by_project {
        save(project, terminal);
    }
    app.cli_workbench.checkpoint_layout();
    app.terminal_ssh.checkpoint_layout();
    let endpoint = crate::app::config::gateway_client_endpoint();
    // The default startup screen should not replace a saved surface before the catalog loads.
    if (app.navigation_tabs.screen != Screen::Home || app.workbench_projects.catalog().is_some())
        && let Some(storage) = crate::app::cli_workbench::workspace::storage_dir(&endpoint)
    {
        let surface = match app.navigation_tabs.screen {
            Screen::Project if endpoint.is_loopback() => app
                .navigation_tabs
                .project_path
                .clone()
                .map_or(StartupSurface::Home, StartupSurface::Terminal),
            Screen::CliWorkbench => StartupSurface::Workbench,
            _ if app.terminal.is_visible && endpoint.is_loopback() => {
                StartupSurface::ProjectTerminal(app.terminal_project_path().map(str::to_owned))
            }
            _ => StartupSurface::Home,
        };
        if let Err(error) = write_json(&storage.join("active-terminal.json"), &surface) {
            tracing::warn!(kind = ?error.kind(), "failed to save active terminal surface");
        }
    }
}

pub(crate) fn reopen(app: &mut App) -> Task<Message> {
    if app.shutdown_requested
        || !app.startup_configuration.preferences_loaded()
        || app.navigation_tabs.screen != Screen::Home
        || app.navigation_panels.show_system_settings
        || app.navigation_tabs.project_path.is_some()
        || app.session_state.active_session_id.is_some()
    {
        return Task::none();
    }
    let Some(catalog) = app.workbench_projects.catalog() else {
        return Task::none();
    };
    let endpoint = crate::app::config::gateway_client_endpoint();
    let storage = crate::app::cli_workbench::workspace::storage_dir(&endpoint);
    let available = |project: &str| {
        catalog.contains_key(project)
            && (!endpoint.is_loopback() || {
                let directory = Path::new(project);
                directory.is_absolute() && directory.is_dir()
            })
    };
    let remembered = storage.as_deref().and_then(read_project);
    // An empty saved list means all tabs were closed. Never let a stale terminal
    // checkpoint or the first recent project add a tab back to a saved layout.
    if app.desktop_preference_edited(
        &crate::app::config::preferences_scope(&endpoint),
        gateway_desktop_settings::OPEN_PROJECT_TABS_PREF_KEY,
    ) {
        return Task::none();
    }
    if app.startup_configuration.has_saved_project_tabs() {
        if let Some(path) = remembered
            && app.navigation_tabs.open_project_paths().any(|open| open == path)
            && available(&path)
        {
            // Select the restored tab in place. Opening a new project would dismiss "Apps".
            let (id, _) = desktop_workspace::projects::project_tab(&path);
            return crate::app::message::view::panel::tabs::update(
                app,
                crate::app::message::ViewMessage::TabSelected(id),
            );
        }
        return Task::none();
    }
    if let Some(project) = remembered.as_ref().filter(|project| available(project)) {
        return app.open_project_and_index(project.clone());
    }
    let surface = storage.as_deref().and_then(|storage| {
        match read_json::<StartupSurface>(&storage.join("active-terminal.json")) {
            Ok(surface) => surface,
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "failed to read active terminal surface");
                None
            }
        }
    });
    if remembered.is_none() && matches!(&surface, Some(StartupSurface::Workbench)) {
        return crate::app::cli_workbench::update(
            app,
            Event::Open { backend: None, native_app: None },
        );
    }
    // Older clients stored the active project with the local terminal workspace.
    if remembered.is_none() && endpoint.is_loopback() {
        let legacy = match surface {
            Some(StartupSurface::Terminal(project) | StartupSurface::ProjectTerminal(Some(project))) => {
                Some(project)
            }
            Some(StartupSurface::ProjectTerminal(None)) => {
                return crate::app::project_switcher::show_project_terminal_panel(app);
            }
            _ => storage_dir().as_deref().and_then(read_project),
        };
        if let Some(project) = legacy.filter(|project| available(project)) {
            return app.open_project_and_index(project);
        }
    }

    if let Some(project) = app.workspace_state.recent_projects.iter().find(|path| available(path)) {
        return app.open_project_and_index(project.clone());
    }
    Task::none()
}
