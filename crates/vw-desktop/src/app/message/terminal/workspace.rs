use crate::app::cli_workbench::Event;
use crate::app::{App, Message, Screen, TerminalState, project_dirs};
use desktop_terminal::workspace::{SavedLayout, read_json, write_json};
use iced::Task;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

const MAX_CHECKPOINT_CACHE_ENTRIES: usize = 32;

#[derive(Serialize)]
struct AsyncWorkspaceSnapshot {
    visible: bool,
    fullscreen: bool,
    height: f32,
    #[serde(flatten)]
    active: SavedLayout<u64>,
    tabs: Vec<AsyncTabSnapshot>,
    active_group: u64,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    parked_groups: BTreeMap<u64, SavedLayout<u64>>,
    group_order: Vec<u64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    group_names: BTreeMap<u64, String>,
}

#[derive(Serialize)]
struct AsyncTabSnapshot {
    id: u64,
    title: String,
    default_title: bool,
    shell: String,
    directory: Option<OsString>,
}

#[derive(Default)]
struct CheckpointSnapshotCache {
    bytes: HashMap<PathBuf, Vec<u8>>,
    order: VecDeque<PathBuf>,
}

impl CheckpointSnapshotCache {
    fn update_if_changed(&mut self, path: &Path, serialized: Vec<u8>) -> bool {
        if self.bytes.get(path).is_some_and(|previous| *previous == serialized) {
            return false;
        }
        let key = path.to_path_buf();
        self.bytes.insert(key.clone(), serialized);
        if let Some(pos) = self.order.iter().position(|existing| existing == &key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
        while self.bytes.len() > MAX_CHECKPOINT_CACHE_ENTRIES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.bytes.remove(&oldest);
        }
        true
    }
}

static LAST_CHECKPOINT_SNAPSHOTS: LazyLock<Mutex<CheckpointSnapshotCache>> =
    LazyLock::new(|| Mutex::new(CheckpointSnapshotCache::default()));

fn capture_async_snapshot(terminal: &TerminalState) -> Option<AsyncWorkspaceSnapshot> {
    if !terminal.is_visible && !terminal.needs_workspace_checkpoint() {
        return None;
    }
    let active_group = terminal.dock_group.unwrap_or_else(|| terminal.active_group());
    let active = SavedLayout::capture(
        terminal.group_panes(active_group).unwrap_or(&terminal.panes),
        |id| id,
    );
    let default_shell: &'static str = terminal.shell.into();
    let tabs = terminal
        .tabs
        .iter()
        .map(|tab| AsyncTabSnapshot {
            id: tab.id,
            title: tab.title.clone(),
            default_title: tab.default_title,
            shell: default_shell.to_owned(),
            directory: tab.term.working_directory().map(PathBuf::into_os_string),
        })
        .collect();
    let group_order: Vec<u64> = terminal.groups().map(|(id, _)| id).collect();
    let mut group_names = BTreeMap::new();
    let mut parked_groups = BTreeMap::new();
    for &id in &group_order {
        if let Some(name) = terminal.group_name(id) {
            group_names.insert(id, name.to_owned());
        }
        if id != active_group
            && let Some(panes) = terminal.group_panes(id)
        {
            parked_groups.insert(id, SavedLayout::capture(panes, |tab_id| tab_id));
        }
    }
    Some(AsyncWorkspaceSnapshot {
        visible: terminal.is_visible,
        fullscreen: terminal.is_fullscreen,
        height: terminal.height,
        active,
        tabs,
        active_group,
        parked_groups,
        group_order,
        group_names,
    })
}

pub(crate) fn checkpoint_task(app: &mut App) -> Task<Message> {
    let Some(project) = app.terminal_project_path().map(str::to_owned) else {
        return Task::none();
    };
    let Some(storage) = storage_dir() else {
        return Task::none();
    };
    let Some(snapshot) = capture_async_snapshot(&app.terminal) else {
        return Task::none();
    };
    let path = project_file(&storage, &project);
    let Ok(serialized) = serde_json::to_vec(&snapshot) else {
        return Task::none();
    };
    let changed = LAST_CHECKPOINT_SNAPSHOTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .update_if_changed(&path, serialized);
    if !changed {
        return Task::none();
    }
    Task::perform(
        async move {
            let _ = tokio::task::spawn_blocking(move || {
                if let Err(error) = write_json(&path, &snapshot) {
                    tracing::warn!(kind = ?error.kind(), "failed to save local terminal workspace");
                }
            })
            .await;
        },
        |_| Message::None,
    )
}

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

pub(crate) fn save_window(app: &mut App) {
    checkpoint(app);
    for (project, terminal) in &mut app.terminals_by_project {
        save(project, terminal);
    }
}

pub(crate) fn flush(app: &mut App) {
    app.checkpoint_windows();
    for id in app.main_windows.ordered_ids().to_vec() {
        if Some(id) != app.main_windows.active_id() {
            app.with_window_context(id, save_window);
        }
    }
    // The on-disk layout is keyed by project; prefer the foreground window.
    save_window(app);
    app.cli_workbench.checkpoint_layout();
    app.terminal_ssh.checkpoint_layout();
    let endpoint = crate::app::config::gateway_client_endpoint();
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
    if app.main_windows.len() > 1
        || app.main_tabs.has_layout
        || app.shutdown_requested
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
