use crate::app::cli_workbench::{Event, Surface};
use crate::app::{App, Message, Screen, TerminalState, project_dirs};
use desktop_terminal::workspace::{read_json, workspace_has_tabs, write_json};
use iced::Task;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StartupSurface {
    Home,
    Terminal(String),
    AppTerminal,
    Workbench,
}

fn storage_dir() -> Option<PathBuf> {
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

pub(crate) fn remember_project(project: Option<&str>) {
    let Some(storage) = storage_dir() else { return };
    let path = storage.join("active-project.json");
    let result = match project {
        Some(project) => write_json(&path, &project),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        },
    };
    if let Err(error) = result {
        tracing::warn!(kind = ?error.kind(), "failed to save active terminal project");
    }
}

pub(crate) fn checkpoint(app: &mut App) {
    if let Some(project) = app.terminal_project_override.as_deref().or(app.navigation_tabs.project_path.as_deref()) {
        save(project, &mut app.terminal);
    }
}

pub(crate) fn flush(app: &mut App) {
    checkpoint(app);
    for (project, terminal) in &mut app.terminals_by_project {
        save(project, terminal);
    }
    app.cli_workbench.checkpoint_layout();
    app.app_terminal.checkpoint_layout();
    app.terminal_ssh.checkpoint_layout();
    let endpoint = crate::app::config::gateway_client_endpoint();
    // The default startup screen should not replace a saved surface before the catalog loads.
    if (app.navigation_tabs.screen != Screen::Home || app.workbench_projects.catalog().is_some())
        && let Some(storage) = crate::app::cli_workbench::workspace::storage_dir(&endpoint)
    {
        let surface = match app.navigation_tabs.screen {
            Screen::Project if app.terminal.needs_workspace_checkpoint() && endpoint.is_loopback() => {
                app.terminal_project_path().map_or(StartupSurface::Home, |path| StartupSurface::Terminal(path.into()))
            }
            Screen::AppTerminal => StartupSurface::AppTerminal,
            Screen::CliWorkbench => StartupSurface::Workbench,
            _ => StartupSurface::Home,
        };
        if let Err(error) = write_json(&storage.join("active-terminal.json"), &surface) {
            tracing::warn!(kind = ?error.kind(), "failed to save active terminal surface");
        }
    }
}

pub(crate) fn reopen(app: &mut App) -> Task<Message> {
    if app.shutdown_requested
        || app.navigation_tabs.screen != Screen::Home
        || app.navigation_panels.show_system_settings
        || app.navigation_tabs.project_path.is_some()
        || app.session_state.active_session_id.is_some()
    {
        return Task::none();
    }
    let endpoint = crate::app::config::gateway_client_endpoint();
    let surface = crate::app::cli_workbench::workspace::storage_dir(&endpoint)
        .and_then(|storage| match read_json::<StartupSurface>(&storage.join("active-terminal.json")) {
            Ok(surface) => surface,
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "failed to read active terminal surface");
                None
            }
        });
    let workbench = match &surface {
        Some(StartupSurface::Workbench) => Some(Surface::Workbench),
        Some(StartupSurface::AppTerminal) => Some(Surface::AppTerminal),
        _ => None,
    };
    if let Some(surface) = workbench {
        return crate::app::cli_workbench::update(
            app,
            surface.event(Event::Open { backend: None, native_app: None }),
        );
    }
    if !endpoint.is_loopback() || matches!(surface, Some(StartupSurface::Home)) {
        return Task::none();
    }
    let Some(storage) = storage_dir() else { return Task::none() };
    let project = if let Some(StartupSurface::Terminal(project)) = surface {
        project
    } else {
        match read_json::<String>(&storage.join("active-project.json")) {
            Ok(Some(project)) => project,
            Ok(None) => return Task::none(),
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "failed to read active terminal project");
                return Task::none();
            }
        }
    };
    if !app.workbench_projects.catalog().is_some_and(|projects| projects.contains_key(&project)) {
        return Task::none();
    }
    let directory = Path::new(&project);
    if !directory.is_absolute() || !directory.is_dir() {
        return Task::none();
    }
    match workspace_has_tabs(&project_file(&storage, &project)) {
        Ok(true) => app.open_project_and_index(project),
        Ok(false) => Task::none(),
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "failed to read local terminal workspace");
            Task::none()
        }
    }
}
