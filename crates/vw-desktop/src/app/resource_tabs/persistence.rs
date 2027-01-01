use super::apps::Page;
#[cfg(not(target_arch = "wasm32"))]
use crate::app::git_workbench::Tab as GitTab;
use super::{App, Kind, Message, Tab, absolute_file_path, active, find_mut, work_browser};
use gateway_desktop_settings::{
    PROJECT_RESOURCE_TABS_PREF_KEY as KEY, ProjectResourceTab as Target,
};
use iced::Task;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::Path;

const MEMO_INSERT_COUNT_KEY: &str = "memo_sheet_insert_count";

pub(crate) fn mark_changed(app: &mut App, id: u64) {
    let state = &mut app.resource_tabs;
    let Some(tab) = state.tabs.iter().find(|tab| tab.id == id) else { return };
    if tab.promoted {
        app.main_tabs.content_changed = true;
    } else if let Some(project) = &tab.project {
        state.dirty_projects.insert(project.clone());
    }
}

fn target(tab: &Tab) -> Option<Target> {
    let target = match &tab.kind {
        Kind::New(_) => Target::New,
        #[cfg(not(target_arch = "wasm32"))]
        Kind::App(Page::Standalone(entry)) => Target::Page { page: entry.key },
        Kind::App(Page::TaskBoard) => Target::TaskBoard { project: tab.board_project.clone() },
        Kind::App(Page::Knowledge) => Target::Knowledge,
        Kind::App(Page::Workflow) => Target::WorkflowTool,
        Kind::App(Page::Agents) => Target::ThirdPartyAgents,
        #[cfg(not(target_arch = "wasm32"))]
        Kind::App(Page::Workbench) => Target::CliWorkbench,
        #[cfg(not(target_arch = "wasm32"))]
        Kind::App(Page::Git(GitTab::Combined)) => Target::GitWorkbench,
        #[cfg(not(target_arch = "wasm32"))]
        Kind::App(Page::Git(GitTab::Changes)) => Target::GitChanges,
        #[cfg(not(target_arch = "wasm32"))]
        Kind::App(Page::Git(GitTab::Files)) => Target::FileTree,
        Kind::Chat(_) => Target::Chat,
        Kind::Terminal(_) => Target::Terminal,
        Kind::Usage => Target::Usage,
        Kind::Memos => Target::Memos,
        Kind::Stickies => Target::Stickies,
        Kind::DeferredBrowser(url) => Target::Browser { url: url.clone() },
        Kind::Browser(browser) => {
            Target::Browser { url: reqwest::Url::parse(browser.state.navigation_url()?).ok()? }
        }
        Kind::File(path) => {
            let root = absolute_file_path(None, tab.project.as_deref()?);
            let relative = Path::new(path).strip_prefix(root).ok()?;
            Target::File { path: relative.to_str()?.to_owned() }
        }
    };
    target.sanitized()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn promoted_target(app: &App, id: u64) -> Option<Target> {
    target(super::find(app, id).filter(|tab| tab.promoted)?)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn restore_promoted(app: &mut App, project: Option<String>, entry: Target) {
    let mut board_project = None;
    let kind = match entry {
        Target::New => Kind::New(String::new()),
        Target::Page { page } => {
            let Some(entry) = super::pages::saved(page) else { return };
            Kind::App(Page::Standalone(entry))
        }
        Target::TaskBoard { project: selected } if project.is_some() || selected.is_some() => {
            board_project = selected;
            Kind::App(Page::TaskBoard)
        }
        Target::TaskBoard { .. } => return,
        Target::Knowledge => Kind::App(Page::Knowledge),
        Target::WorkflowTool => Kind::App(Page::Workflow),
        Target::ThirdPartyAgents => Kind::App(Page::Agents),
        Target::CliWorkbench => Kind::App(Page::Workbench),
        Target::GitWorkbench => Kind::App(Page::Git(GitTab::Combined)),
        Target::GitChanges => Kind::App(Page::Git(GitTab::Changes)),
        Target::FileTree => Kind::App(Page::Git(GitTab::Files)),
        Target::Chat if project.is_some() => Kind::Chat(Default::default()),
        Target::Chat => return,
        Target::Terminal => Kind::Terminal(None),
        Target::Usage if super::usage_tab(app, project.as_deref(), true).is_none() => Kind::Usage,
        Target::Usage => return,
        Target::Memos => Kind::Memos,
        Target::Stickies => Kind::Stickies,
        Target::File { path } => {
            let path = absolute_file_path(project.as_deref(), &path);
            if app
                .resource_tabs
                .tabs
                .iter()
                .any(|tab| tab.promoted && matches!(&tab.kind, Kind::File(open) if open == &path))
            {
                return;
            }
            Kind::File(path)
        }
        Target::Browser { url } => Kind::DeferredBrowser(url),
    };
    let id = app.resource_tabs.push(project.clone(), kind);
    if let Some(tab) = find_mut(app, id) {
        tab.promoted = true;
        tab.board_project = board_project;
    }
    let title = super::title(app, id);
    app.navigation_tabs.open_tabs.push(crate::app::AppTab {
        id: super::tabs::work_resource_tab_id(id),
        title,
        screen: crate::app::Screen::Project,
        project_path: project,
    });
}

fn take_changes(app: &mut App) -> Map<String, Value> {
    let state = &mut app.resource_tabs;
    let mut changes = Map::new();
    for project in state.dirty_projects.drain() {
        let tabs: Vec<_> = state
            .tabs
            .iter()
            .filter(|tab| !tab.promoted && tab.project.as_ref() == Some(&project))
            .filter_map(target)
            .collect();
        changes.insert(project, json!(tabs));
    }
    changes
}

pub(crate) fn restore(app: &mut App, cfg: &Value) {
    let state = &mut app.resource_tabs;
    if state.preferences_loaded {
        return;
    }
    state.preferences_loaded = true;
    if let Some(count) = cfg.get(MEMO_INSERT_COUNT_KEY).and_then(Value::as_u64) {
        state.memos.restore_insert_count(count);
    }
    let Some(projects) = cfg.get(KEY).and_then(Value::as_object) else { return };
    let mut files: HashSet<_> = state
        .tabs
        .iter()
        .filter_map(|tab| match &tab.kind {
            Kind::File(path) if !tab.promoted => Some(path.clone()),
            _ => None,
        })
        .collect();
    for (project, entries) in projects {
        let Some(entries) = entries.as_array() else { continue };
        if project.trim().is_empty() || project.contains('\0') {
            continue;
        }
        let mut has_usage = state
            .tabs
            .iter()
            .any(|tab| !tab.promoted && tab.project.as_ref() == Some(project) && matches!(tab.kind, Kind::Usage));
        for entry in entries.iter().filter_map(Target::from_preference) {
            let kind = match entry {
                Target::New => Kind::New(String::new()),
                #[cfg(not(target_arch = "wasm32"))]
                Target::Page { page } => {
                    let Some(entry) = super::pages::saved(page) else { continue };
                    Kind::App(Page::Standalone(entry))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Target::TaskBoard { project: selected } => {
                    state.push(Some(project.clone()), Kind::App(Page::TaskBoard));
                    if let Some(tab) = state.tabs.last_mut() {
                        tab.board_project = selected;
                    }
                    continue;
                }
                Target::Knowledge => Kind::App(Page::Knowledge),
                Target::WorkflowTool => Kind::App(Page::Workflow),
                Target::ThirdPartyAgents => Kind::App(Page::Agents),
                #[cfg(not(target_arch = "wasm32"))]
                Target::CliWorkbench => Kind::App(Page::Workbench),
                #[cfg(not(target_arch = "wasm32"))]
                Target::GitWorkbench => Kind::App(Page::Git(GitTab::Combined)),
                #[cfg(not(target_arch = "wasm32"))]
                Target::GitChanges => Kind::App(Page::Git(GitTab::Changes)),
                #[cfg(not(target_arch = "wasm32"))]
                Target::FileTree => Kind::App(Page::Git(GitTab::Files)),
                Target::Terminal => Kind::Terminal(None),
                Target::Memos => Kind::Memos,
                Target::Stickies => Kind::Stickies,
                Target::Usage if !has_usage => {
                    has_usage = true;
                    Kind::Usage
                }
                Target::File { path } => {
                    let path = absolute_file_path(Some(project), &path);
                    if !files.insert(path.clone()) {
                        continue;
                    }
                    Kind::File(path)
                }
                Target::Browser { url } => Kind::DeferredBrowser(url),
                _ => continue,
            };
            state.push(Some(project.clone()), kind);
        }
    }
}

pub(crate) fn activate_visible_resources(app: &mut App) -> Task<Message> {
    let selected = active(app);
    let documents = if app.navigation_tabs.project_path.is_some() {
        &app.navigation_tabs.standalone_preview_tabs
    } else {
        &app.navigation_tabs.preview_tabs
    };
    let deferred: Vec<_> = super::visible::resources(app)
        .filter(|&id| match super::find(app, id).map(|tab| &tab.kind) {
            Some(Kind::DeferredBrowser(_)) => true,
            Some(Kind::File(path)) if Some(id) != selected => {
                !documents.iter().any(|tab| &tab.path == path)
            }
            _ => false,
        })
        .collect();
    let mut tasks = vec![super::chat::sync(app)];
    for id in deferred {
        let Some(tab) = find_mut(app, id) else { continue };
        match &tab.kind {
            Kind::DeferredBrowser(url) => {
                let address = url.to_string();
                tab.kind = Kind::Browser(Box::default());
                tasks.push(work_browser::open_dynamic(app, id, address));
            }
            Kind::File(path) => {
                let (path, root) = (path.clone(), tab.project.clone());
                tasks.push(super::preview::tab::load_background_resource(app, path, root));
            }
            _ => {}
        }
    }
    Task::batch(tasks)
}

pub(crate) fn sync(app: &mut App, fields: &mut Map<String, Value>) -> Task<Message> {
    super::chat::leave_if_hidden(app);
    if let Some(super::Menu::App(owner, ..) | super::Menu::Projects(owner)) = app.resource_tabs.menu
        && !super::launcher_visible(app, owner)
    {
        app.resource_tabs.menu = None;
    }
    let activate = Task::batch([
        activate_visible_resources(app),
        super::apps::activate(app),
        super::board::runtime::resume(app),
        super::memos::activate(app),
        super::stickies::activate(app),
    ]);
    if app.resource_tabs.preferences_loaded {
        if let Some(count) = app.resource_tabs.memos.take_dirty_insert_count() {
            fields.insert(MEMO_INSERT_COUNT_KEY.into(), json!(count));
        }
        if !app.resource_tabs.dirty_projects.is_empty() {
            fields.insert(KEY.into(), Value::Object(take_changes(app)));
        }
    }
    activate
}

pub(crate) fn clear_for_gateway_change(app: &mut App) -> bool {
    super::board::runtime::leave(app);
    app.resource_tabs.boards = Default::default();
    let mut removed_active = false;
    let standalone_files: HashSet<_> = app
        .resource_tabs
        .tabs
        .iter()
        .filter(|tab| tab.project.is_none() && matches!(tab.kind, Kind::File(_)))
        .map(|tab| tab.id)
        .collect();
    let nav = &mut app.navigation_tabs;
    nav.open_tabs.retain(|tab| {
        let Some(id) = desktop_navigation::panel::tabs::parse_work_resource_tab_id(&tab.id) else {
            return true;
        };
        if standalone_files.contains(&id) {
            return true;
        }
        removed_active |= nav.active_tab_id.as_ref() == Some(&tab.id);
        false
    });
    for tab in std::mem::take(&mut app.resource_tabs.tabs) {
        if standalone_files.contains(&tab.id) {
            app.resource_tabs.tabs.push(tab);
            continue;
        }
        if app.search.file_target == Some(desktop_search::FileTarget::NewTab(tab.id)) {
            app.search.dismiss();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(tab.kind, Kind::Terminal(_)) {
            super::release_terminal_groups(app, tab.id, tab.project.as_deref());
        }
    }
    app.resource_tabs.menu = None;
    app.main_tabs.home_search = None;
    app.resource_tabs.project_query.clear();
    let workspace = &mut app.navigation_workspace;
    for mode in [&mut workspace.work_resource_mode, &mut workspace.code_resource_mode] {
        if matches!(*mode, super::WorkResourceMode::Dynamic(_)) {
            *mode = super::WorkResourceMode::WorkspaceFiles;
        }
    }
    app.resource_tabs.dirty_projects.clear();
    app.resource_tabs.preferences_loaded = false;
    app.resource_tabs.memos.clear_preferences();
    app.resource_tabs.memos.reset();
    app.resource_tabs.stickies.reset();
    removed_active
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "persistence_tests.rs"]
mod tests;
