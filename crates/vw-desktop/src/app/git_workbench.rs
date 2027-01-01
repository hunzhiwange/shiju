use std::collections::{HashMap, VecDeque};

const MAX_PROJECT_WORKSPACES: usize = 6;

use crate::app::message::git::{self, GitMessage, Source};
use crate::app::{App, Message, Screen};
use desktop_git_ui::state::State as GitState;
use iced::Task;
use iced::widget::pane_grid;
use vw_api_types::cli_workbench::CliWorkbenchProject;
use vw_gateway_client::{GatewayClient, GatewayEndpoint};

mod files;
mod find;
pub(crate) mod history;
mod tabs;
#[cfg(test)]
mod project_switch_tests;
mod view;
pub(crate) use files::{
    add_to_chat,
    clipboard_shortcut, focus_context_changed, preview_diff_file, preview_snapshot, save_active,
    visible_editor, window_unfocused,
};
pub(crate) use view::{inline_header_leading, view, with_overlays};

pub(crate) use desktop_i18n::apps::GitWorkbenchTab as Tab;
use tabs::open_tab;

#[derive(Clone)]
pub(crate) enum Event {
    Open(Tab),
    RefreshProjects,
    ProjectsReady(u64, Result<Vec<Project>, String>),
    ProjectPickerChanged(bool),
    SelectProject(String),
    Resize(pane_grid::ResizeEvent),
    RefreshCheckout,
    RepositoryReady(u64, Option<String>),
    SwitchBranch(String),
    BranchesReady(u64, Result<Vec<String>, String>),
    BranchSwitched(u64, Result<(), String>),
    RefreshInlineCheckout,
    InlineBranchesReady(String, Result<(Option<String>, Vec<String>), String>),
    SwitchInlineBranch(String),
    InlineBranchSwitched(String, Result<(), String>),
    SelectInlineWorktree(desktop_git_ui::git_panel::types::GitWorktreeOption),
    ToggleBottomTerminal(Option<String>),
    ToggleSummary,
    ToggleFilePanel,
    Git(u64, Box<GitMessage>),
    Files(u64, files::Event),
    AutoSaveDelayElapsed(u64, u64),
    FileSaved(u64, String, Result<(), String>),
}

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Git workbench event")
    }
}

#[derive(Clone)]
pub(crate) struct Project {
    id: String,
    name: String,
    directory: String,
}

impl From<CliWorkbenchProject> for Project {
    fn from(project: CliWorkbenchProject) -> Self {
        Self { id: project.id, name: project.name, directory: project.directory }
    }
}

pub(crate) struct Workbench {
    endpoint: Option<GatewayEndpoint>,
    projects: Vec<Project>,
    projects_request: u64,
    projects_loading: bool,
    projects_dirty: bool,
    projects_error: Option<String>,
    selected: Option<String>,
    project_picker_open: bool,
    layout: pane_grid::State<bool>,
    tab: Tab,
    inactive_layouts: HashMap<Tab, tabs::Layout>,
    panel_hidden: bool,
    show_editor: bool,
    files: files::State,
    project_workspaces: HashMap<String, ProjectWorkspace>,
    project_workspace_order: VecDeque<String>,
    preview_request: u64,
    pub(crate) git: GitState,
    epoch: u64,
    repo: Option<String>,
    repo_loading: bool,
    switching_branch: bool,
}

struct ProjectWorkspace {
    files: files::State,
    worktree: Option<String>,
    expanded_diffs: Vec<String>,
}

impl Default for Workbench {
    fn default() -> Self {
        let (mut layout, sidebar) = pane_grid::State::new(false);
        let (_, divider) =
            layout.split(pane_grid::Axis::Vertical, sidebar, true).expect("project sidebar exists");
        layout.resize(divider, 0.11);
        Self {
            endpoint: None,
            projects: Vec::new(),
            projects_request: 0,
            projects_loading: false,
            projects_dirty: false,
            projects_error: None,
            selected: None,
            project_picker_open: false,
            layout,
            tab: Tab::Combined,
            inactive_layouts: HashMap::new(),
            panel_hidden: false,
            show_editor: false,
            files: Default::default(),
            project_workspaces: HashMap::new(),
            project_workspace_order: VecDeque::new(),
            preview_request: 0,
            git: GitState::new(true, true),
            epoch: 0,
            repo: None,
            repo_loading: false,
            switching_branch: false,
        }
    }
}

impl Workbench {
    pub(super) fn project_names(&self) -> impl Iterator<Item = (&str, &str)> {
        self.projects.iter().map(|project| (project.directory.as_str(), project.name.as_str()))
    }

    pub(crate) fn project_picker_open(&self) -> bool {
        self.project_picker_open && !self.busy() && self.project().is_some()
    }

    pub(crate) fn set_project_picker_open(&mut self, open: bool) {
        self.project_picker_open = open;
    }

    fn project(&self) -> Option<&Project> {
        let selected = self.selected.as_deref()?;
        self.projects.iter().find(|project| project.id == selected)
    }

    pub(crate) fn project_directory(&self) -> Option<&str> {
        self.project().map(|project| project.directory.as_str())
    }

    pub(super) fn switcher_project_directory(&self) -> Option<&str> {
        self.endpoint.as_ref()
            .filter(|endpoint| same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint()))?;
        self.project_directory()
    }

    fn checkout_directory(&self) -> Option<&str> {
        self.git.selected_git_worktree_directory.as_deref().or_else(|| self.project_directory())
    }

    pub(crate) fn repo_path(&self) -> Option<String> {
        self.repo.clone()
    }

    pub(crate) fn client(&self) -> Result<GatewayClient, String> {
        GatewayClient::new(self.checked_endpoint()?.clone())
    }

    fn checked_endpoint(&self) -> Result<&GatewayEndpoint, String> {
        let endpoint = self.endpoint.as_ref().ok_or_else(|| "网关连接不可用".to_owned())?;
        if !same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint()) {
            return Err("网关已切换，请刷新项目列表".into());
        }
        Ok(endpoint)
    }

    fn local(&self) -> bool {
        self.endpoint.as_ref().is_some_and(GatewayEndpoint::is_loopback)
    }

    fn busy(&self) -> bool {
        self.switching_branch
            || self.files.interaction.file_tree_operation_in_progress
            || git_busy(&self.git)
    }

    pub(crate) fn cancel_file_rename(&mut self) {
        self.files.interaction.cancel_inline_edit();
    }

    pub(crate) fn commit_form_visible(&self) -> bool {
        !self.show_editor
            && self.repo.is_some()
            && !self.switching_branch
            && !self.git.git_repository.history
            && self.git.show_git_diff_summary
            && !self.git.show_git_filter_help_modal
            && !self.git.show_git_custom_diff_modal
            && !self.git.show_git_copy_modal
            && self.git.git_diff_comment_draft.is_none()
            && self.git.file_to_discard.is_none()
    }

    fn source(&self) -> Source {
        Source::Workbench(self.epoch)
    }

    pub(crate) fn editors_mut(
        &mut self,
    ) -> impl Iterator<Item = &mut desktop_editor::components::editor::Editor> {
        self.files
            .previews
            .iter_mut()
            .chain(self.project_workspaces.values_mut().flat_map(|workspace| &mut workspace.files.previews))
            .filter_map(|tab| tab.document().map(|doc| &mut doc.editor))
    }

    fn reset_project(&mut self, previous_directory: Option<String>) {
        self.project_picker_open = false;
        if let Some(directory) = previous_directory {
            self.files.park();
            self.park_tab();
            let workspace = ProjectWorkspace {
                files: std::mem::take(&mut self.files),
                worktree: self.git.selected_git_worktree_directory.take(),
                expanded_diffs: std::mem::take(&mut self.git.expanded_files),
            };
            self.project_workspaces.insert(directory.clone(), workspace);
            if let Some(pos) =
                self.project_workspace_order.iter().position(|existing| existing == &directory)
            {
                self.project_workspace_order.remove(pos);
            }
            self.project_workspace_order.push_back(directory);
            while self.project_workspaces.len() > MAX_PROJECT_WORKSPACES {
                let Some(oldest) = self.project_workspace_order.pop_front() else {
                    break;
                };
                self.project_workspaces.remove(&oldest);
            }
        }
        self.reset_checkout(false);
        if let Some(directory) = self.project_directory().map(str::to_owned)
            && let Some(workspace) = self.project_workspaces.remove(&directory)
        {
            if let Some(pos) =
                self.project_workspace_order.iter().position(|existing| existing == &directory)
            {
                self.project_workspace_order.remove(pos);
            }
            self.files = workspace.files;
            self.git.selected_git_worktree_directory = workspace.worktree;
            self.git.expanded_files_set = workspace.expanded_diffs.iter().cloned().collect();
            self.git.expanded_files = workspace.expanded_diffs;
        }
        self.restore_tab();
    }

    fn reset_checkout(&mut self, keep_worktrees: bool) {
        let fresh = GitState::new(self.git.show_git_diff_summary, self.git.show_git_diff_highlight);
        let old = std::mem::replace(&mut self.git, fresh);
        if keep_worktrees {
            self.git.git_worktree_options = old.git_worktree_options;
            self.git.git_worktree_options_project_path = old.git_worktree_options_project_path;
            self.git.selected_git_worktree_directory = old.selected_git_worktree_directory;
            self.git.selected_branch = old.selected_branch;
        }
        self.git.git_diff_scroll_id = iced::widget::Id::unique();
        self.epoch = self.epoch.wrapping_add(1);
        let show_all_files = self.files.show_all_files;
        self.files = files::State::default();
        if keep_worktrees {
            self.files.show_all_files = show_all_files;
        } else {
            self.show_editor = self.tab == Tab::Files;
            self.files.show_all_files = self.show_editor;
        }
        self.repo = None;
        self.repo_loading = false;
    }
}

pub(super) fn git_busy(git: &GitState) -> bool {
    git.switching_branch || git.git_commit_in_progress || git.git_repository.remote_busy
}

fn same_endpoint(left: &GatewayEndpoint, right: &GatewayEndpoint) -> bool {
    left.normalized_host() == right.normalized_host()
        && left.port == right.port
        && left.tenant_scope() == right.tenant_scope()
        && left.user_id() == right.user_id()
        && left.auth.as_ref().and_then(|auth| auth.skey.as_ref())
            == right.auth.as_ref().and_then(|auth| auth.skey.as_ref())
}

fn message(event: Event) -> Message {
    Message::GitWorkbench(Box::new(event))
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Open(tab) => {
            open_tab(app, tab);
            if tab == Tab::Combined || app.git_workbench.projects.is_empty() {
                load_projects(app)
            } else {
                activate(app)
            }
        }
        Event::RefreshProjects => load_projects(app),
        Event::ProjectsReady(request, result) => apply_projects(app, request, result),
        Event::ProjectPickerChanged(open) => {
            if !open || app.git_workbench.busy() || app.git_workbench.project().is_none() {
                close_project_picker(app);
                return Task::none();
            }
            let endpoint = crate::app::config::gateway_client_endpoint();
            app.git_workbench.project_picker_open = true;
            super::project_order::ensure_loaded(app, endpoint)
        }
        Event::SelectProject(id) => {
            close_project_picker(app);
            let state = &app.git_workbench;
            if !state.endpoint.as_ref().is_some_and(|endpoint| {
                same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint())
            }) {
                return Task::none();
            }
            let Some(project) = state.projects.iter().find(|project| project.id == id) else {
                return Task::none();
            };
            let directory = project.directory.clone();
            if let Some(rejection) = super::workbench_projects::project_switch_rejection(app, &directory)
            {
                return rejection;
            }
            super::workbench_projects::link_project(app, &directory)
        }
        Event::Resize(event) => {
            app.git_workbench.layout.resize(event.split, event.ratio.clamp(0.08, 0.44));
            Task::none()
        }
        Event::RefreshCheckout => {
            close_project_picker(app);
            if needs_project_reload(app) {
                load_projects(app)
            } else {
                refresh_checkout(&mut app.git_workbench)
            }
        }
        Event::RepositoryReady(epoch, repo) if epoch == app.git_workbench.epoch => {
            let state = &mut app.git_workbench;
            state.repo_loading = false;
            state.repo = repo;
            let refresh = Task::done(state.source().message(GitMessage::RefreshGitPanelData));
            let Some(directory) = state.repo.clone() else {
                state.git.branches.clear();
                return refresh;
            };
            let branches = Task::perform(
                crate::app::message::spawn_blocking_opt(move || {
                    Some(
                        desktop_git_ui::git_panel::ops::list_branches(&directory)
                            .map_err(|error| error.to_string()),
                    )
                }),
                move |result| {
                    message(Event::BranchesReady(
                        epoch,
                        result.unwrap_or_else(|| Err("无法读取本地分支".into())),
                    ))
                },
            );
            Task::batch([refresh, branches])
        }
        Event::SwitchBranch(branch) => {
            close_project_picker(app);
            switch_branch(app, branch)
        }
        Event::BranchesReady(epoch, result) if epoch == app.git_workbench.epoch => {
            match result {
                Ok(branches) => app.git_workbench.git.branches = branches,
                Err(error) => {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "读取 Git 分支失败：%s",
                        vec![error.into()],
                    );
                }
            }
            Task::none()
        }
        Event::BranchSwitched(epoch, result) if epoch == app.git_workbench.epoch => {
            let state = &mut app.git_workbench;
            state.switching_branch = false;
            state.git.switching_branch = false;
            match result {
                Ok(()) => {
                    state.reset_checkout(true);
                    refresh_checkout(state)
                }
                Err(error) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "切换 Git 分支失败：%s",
                    vec![error.into()],
                ),
            }
        }
        Event::RefreshInlineCheckout => refresh_inline_checkout(app),
        Event::InlineBranchesReady(repo_path, result) => {
            if crate::app::components::git_panel::git_repo_path_for_app(app).as_deref()
                != Some(repo_path.as_str())
            {
                return Task::none();
            }
            match result {
                Ok((selected_branch, branches)) => {
                    app.git.selected_branch = selected_branch;
                    app.git.branches = branches;
                    Task::none()
                }
                Err(error) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "读取 Git 分支失败：%s",
                    vec![error.into()],
                ),
            }
        }
        Event::SwitchInlineBranch(branch) => switch_inline_branch(app, branch),
        Event::InlineBranchSwitched(repo_path, result) => {
            app.git.switching_branch = false;
            if crate::app::components::git_panel::git_repo_path_for_app(app).as_deref()
                != Some(repo_path.as_str())
            {
                return Task::none();
            }
            match result {
                Ok(()) => {
                    reset_inline_checkout(&mut app.git);
                    Task::batch([
                        load_inline_branches(app),
                        Task::done(Message::Git(Box::new(GitMessage::RefreshGitPanelData))),
                        crate::app::message::project::helpers::refresh_file_index(app),
                    ])
                }
                Err(error) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "切换 Git 分支失败：%s",
                    vec![error.into()],
                ),
            }
        }
        Event::SelectInlineWorktree(option) => select_inline_worktree(app, option),
        Event::ToggleBottomTerminal(directory) => toggle_bottom_terminal(app, directory),
        Event::ToggleSummary => {
            let git = &mut app.git_workbench.git;
            git.show_git_diff_summary = !git.show_git_diff_summary;
            Task::none()
        }
        Event::ToggleFilePanel => {
            let state = &mut app.git_workbench;
            if state.tab != Tab::Combined {
                state.panel_hidden = !state.panel_hidden;
                if state.panel_hidden {
                    state.files.dismiss_menus();
                }
            }
            Task::none()
        }
        Event::Git(epoch, event) if epoch == app.git_workbench.epoch => update_git(app, *event),
        Event::Files(_, event @ files::Event::Opened(..)) => files::update(app, event),
        Event::Files(epoch, event) if epoch == app.git_workbench.epoch => files::update(app, event),
        Event::AutoSaveDelayElapsed(id, revision) => files::auto_save_elapsed(app, id, revision),
        Event::FileSaved(id, content, result) => files::finish_save(app, id, content, result),
        Event::Git(..)
        | Event::Files(..)
        | Event::RepositoryReady(..)
        | Event::BranchesReady(..)
        | Event::BranchSwitched(..) => Task::none(),
    }
}

pub(super) fn open_project(app: &mut App, directory: String) -> Task<Message> {
    if let Some(rejection) = super::workbench_projects::project_switch_rejection(app, &directory) {
        return rejection;
    }
    open_tab(app, Tab::Combined);
    super::workbench_projects::link_project(app, &directory)
}

pub(super) fn project_switch_blocked(app: &App, directory: &str) -> bool {
    let state = &app.git_workbench;
    state.busy()
        && state.endpoint.as_ref().is_some_and(|endpoint| {
            same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint())
        })
        && state.project_directory() != Some(directory)
}

pub(super) fn select_directory(app: &mut App, directory: &str) -> Task<Message> {
    if app.git_workbench.switcher_project_directory() == Some(directory) {
        return activate(app);
    }
    let state = &mut app.git_workbench;
    if state.endpoint.as_ref().is_some_and(|endpoint| {
        same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint())
    }) && !state.projects_dirty
        && let Some(project) = state.projects.iter().find(|project| project.directory == directory)
    {
        let id = project.id.clone();
        return select_project(state, id);
    }
    if state.selected.is_some() {
        let previous_directory = state.project_directory().map(str::to_owned);
        state.selected = None;
        state.reset_project(previous_directory);
    }
    load_projects(app)
}

fn needs_project_reload(app: &App) -> bool {
    let state = &app.git_workbench;
    let awaiting_linked_project = app.workbench_projects.linked_directory()
        .is_some_and(|directory| state.project_directory() != Some(directory));
    state.projects_dirty
        || awaiting_linked_project
        || state.endpoint.as_ref().is_none_or(|endpoint| {
            !same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint())
        })
}

pub(super) fn visible(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::GitWorkbench
        || super::resource_tabs::apps::active_git(app).is_some()
}

pub(crate) fn activate(app: &mut App) -> Task<Message> {
    let visible = visible(app);
    let current = super::resource_tabs::apps::active_git(app)
        .or_else(|| app.navigation_tabs.active_tab_id.as_deref().and_then(Tab::from_id));
    if visible && let Some(tab) = current {
        tabs::select(app, tab);
    }
    if needs_project_reload(app) {
        load_projects(app)
    } else if visible {
        Task::batch([files::ensure_tree(&mut app.git_workbench), refresh_visible_changes(app)])
    } else {
        Task::none()
    }
}

pub(crate) fn refresh_visible_changes(app: &mut App) -> Task<Message> {
    let visible = visible(app);
    let state = &mut app.git_workbench;
    if !visible
        || !state.local()
        || state.checked_endpoint().is_err()
        || state.repo.is_none()
        || state.repo_loading
        || state.busy()
        || state.git.git_repository.history
        || state.git.git_diff_comment_draft.is_some()
        || state.git.git_diff_selected_range.is_some()
        || !state.git.git_diff_selected_lines.is_empty()
    {
        return Task::none();
    }
    files::refresh_changes_after_edit(state)
}

pub(super) fn projects_changed(app: &mut App) -> Task<Message> {
    app.git_workbench.projects_dirty = true;
    if visible(app) {
        load_projects(app)
    } else {
        Task::none()
    }
}

pub(super) fn remove_project(app: &mut App, directory: &str) {
    let state = &mut app.git_workbench;
    if state.endpoint.as_ref().is_none_or(|endpoint| {
        !same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint())
    }) {
        return;
    }
    let was_selected = state.project_directory() == Some(directory);
    state.projects.retain(|project| project.directory != directory);
    if was_selected && !state.busy() {
        state.selected = None;
        state.reset_project(Some(directory.to_owned()));
    }
}

fn load_projects(app: &mut App) -> Task<Message> {
    let state = &mut app.git_workbench;
    let endpoint = crate::app::config::gateway_client_endpoint();
    if state.endpoint.as_ref().is_none_or(|previous| !same_endpoint(previous, &endpoint)) {
        state.selected = None;
        state.project_picker_open = false;
        state.projects.clear();
        state.projects_loading = false;
        state.switching_branch = false;
        state.git.switching_branch = false;
        state.project_workspaces.clear();
        state.project_workspace_order.clear();
        state.reset_checkout(false);
        state.endpoint = Some(endpoint.clone());
    }
    if state.busy() || state.projects_loading {
        return Task::none();
    }
    state.projects_request = state.projects_request.wrapping_add(1);
    state.projects_loading = true;
    state.projects_dirty = false;
    state.projects_error = None;
    let request = state.projects_request;
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint)?;
            Ok(client.cli_workbench_project_catalog().await?.into_iter().map(Project::from).collect())
        },
        move |result| message(Event::ProjectsReady(request, result)),
    )
}

fn apply_projects(app: &mut App, request: u64, result: Result<Vec<Project>, String>) -> Task<Message> {
    let state = &mut app.git_workbench;
    if request != state.projects_request {
        return Task::none();
    }
    state.projects_loading = false;
    if state.endpoint.as_ref().is_some_and(|endpoint| {
        !same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint())
    }) {
        return load_projects(app);
    }
    if state.projects_dirty && !state.busy() {
        return load_projects(app);
    }
    let mut projects = match result {
        Ok(projects) => projects,
        Err(error) => {
            state.projects_error = Some(error);
            return Task::none();
        }
    };
    if state.busy() {
        return Task::none();
    }
    if let Some(removed) = state.endpoint.as_ref().and_then(|endpoint| app.workbench_projects.removed(endpoint)) {
        projects.retain(|project| !removed.contains(&project.directory));
    }
    let previous_dir = state.project_directory().map(str::to_owned);
    state.projects = projects;
    if let Some(directory) = app.workbench_projects.linked_directory() {
        if let Some(project) = state.projects.iter().find(|project| project.directory == directory) {
            if state.selected.as_ref() != Some(&project.id)
                || previous_dir.as_deref() != Some(directory)
            {
                state.selected = Some(project.id.clone());
                state.reset_project(previous_dir);
            }
            return refresh_checkout(state);
        }
        if state.selected.take().is_some() {
            state.reset_project(previous_dir);
        }
        return if app.navigation_tabs.screen == Screen::GitWorkbench {
            app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "目标项目不在工作台项目列表中",
                vec![],
            )
        } else {
            Task::none()
        };
    }
    if state.project().is_some() {
        if previous_dir.as_deref() != state.project_directory() {
            state.reset_project(previous_dir);
        }
        return refresh_checkout(state);
    }
    state.selected = state
        .projects
        .iter()
        .find(|project| {
            Some(project.directory.as_str()) == app.navigation_tabs.project_path.as_deref()
        })
        .or_else(|| state.projects.first())
        .map(|project| project.id.clone());
    state.reset_project(previous_dir);
    refresh_checkout(state)
}

fn select_project(state: &mut Workbench, id: String) -> Task<Message> {
    if state.busy()
        || state.selected.as_deref() == Some(&id)
        || !state.projects.iter().any(|project| project.id == id)
    {
        return Task::none();
    }
    let previous_directory = state.project_directory().map(str::to_owned);
    state.selected = Some(id);
    state.reset_project(previous_directory);
    refresh_checkout(state)
}

pub(super) fn select_inline_project(app: &mut App, path: String) -> Task<Message> {
    if app.navigation_tabs.screen != Screen::Project
        || git_busy(&app.git)
        || app.navigation_tabs.project_path.as_deref() == Some(&path)
        || !app.workspace_state.recent_projects.contains(&path)
    {
        return Task::none();
    }
    let mut git = GitState::new(app.git.show_git_diff_summary, app.git.show_git_diff_highlight);
    git.diff_theme = app.git.diff_theme;
    git.merge_view = app.git.merge_view;
    git.git_diff_fullscreen = app.git.git_diff_fullscreen;
    git.git_diff_half_fullscreen = app.git.git_diff_half_fullscreen;
    git.git_repository.generation = app.git.git_repository.generation.wrapping_add(1);
    app.git = git;
    let task = app.open_project_and_index(path);
    app.navigation_tabs.active_preview_path = None;
    task
}

fn refresh_checkout(state: &mut Workbench) -> Task<Message> {
    if state.busy() || state.project().is_none() {
        return Task::none();
    }
    state.files.root = state.checkout_directory().map(str::to_owned);
    let mut tasks = Vec::new();
    if state.local() {
        if !state.repo_loading {
            state.repo_loading = true;
            let epoch = state.epoch;
            let worktree = state.git.selected_git_worktree_directory.clone();
            let project = state.project_directory().map(str::to_owned);
            tasks.push(Task::perform(
                crate::app::message::spawn_blocking_opt(move || {
                    desktop_git_ui::git_panel::ops::git_repo_path(
                        worktree.as_deref(),
                        None,
                        project.as_deref(),
                    )
                }),
                move |repo| message(Event::RepositoryReady(epoch, repo)),
            ));
        }
    } else {
        tasks.push(files::refresh_remote_changes(state));
    }
    if state.files.show_all_files {
        tasks.push(files::refresh_tree(state));
    }
    Task::batch(tasks)
}

pub(super) fn finish_diff_drag(app: &mut App) -> Task<Message> {
    if app.git_workbench.git.git_diff_dragging {
        update_git(app, GitMessage::DiffDragSelectEnd)
    } else {
        Task::none()
    }
}

fn update_git(app: &mut App, event: GitMessage) -> Task<Message> {
    let state = &mut app.git_workbench;
    match event {
        GitMessage::SelectGitWorktree(option) => {
            if state.busy()
                || state.checkout_directory() == Some(option.directory.as_str())
                || !state
                    .git
                    .git_worktree_options
                    .iter()
                    .any(|item| item.directory == option.directory)
            {
                return Task::none();
            }
            if state.files.has_unsaved() {
                return unsaved_toast(app);
            }
            state.git.selected_git_worktree_directory = Some(option.directory);
            state.git.selected_branch = option.branch;
            state.reset_checkout(true);
            return refresh_checkout(state);
        }
        GitMessage::RefreshWorktreeOptions if !state.local() => {
            let Some(path) = state.project_directory().map(str::to_owned) else {
                return Task::none();
            };
            if state.git.git_worktree_options_loading {
                return Task::none();
            }
            let source = state.source();
            state.git.git_worktree_options_loading = true;
            state.git.git_worktree_options_project_path = Some(path.clone());
            let client = state.client();
            return Task::perform(
                async move {
                    let result = async {
                        let client = client?;
                        desktop_git_ui::message_git::shared::load_git_worktree_options(
                            &client,
                            client.endpoint().tenant_scope(),
                            path.clone(),
                        )
                        .await
                    }
                    .await;
                    (path, result)
                },
                move |(project_path, result)| {
                    source.message(GitMessage::WorktreeOptionsReady { project_path, result })
                },
            );
        }
        GitMessage::WorktreeOptionsReady { project_path, result } => {
            if state.project_directory() != Some(project_path.as_str()) {
                return Task::none();
            }
            state.git.git_worktree_options_loading = false;
            let options = match result {
                Ok(options) => options,
                Err(error) => {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "读取 Git worktree 失败: %s",
                        vec![error.into()],
                    );
                }
            };
            let missing =
                state.git.selected_git_worktree_directory.as_ref().is_some_and(|directory| {
                    !options.iter().any(|option| &option.directory == directory)
                });
            state.git.git_worktree_options = options;
            if missing && !state.busy() && !state.files.has_unsaved() {
                state.git.selected_git_worktree_directory = None;
                state.git.selected_branch = None;
                state.reset_checkout(true);
                return refresh_checkout(state);
            }
            return Task::none();
        }
        GitMessage::StageAll
        | GitMessage::CommitAll
        | GitMessage::CommitSelected
        | GitMessage::RunRemote(_)
        | GitMessage::DiscardFile(_)
        | GitMessage::DiscardHunk(..)
        | GitMessage::DiscardDiffSelection
        | GitMessage::RevertLineDelete(..)
        | GitMessage::RevertLineRestore(..) => {
            if state.busy() {
                return Task::none();
            }
            if let Err(error) = state.checked_endpoint() {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "Git 操作失败：%s",
                    vec![error.into()],
                );
            }
        }
        _ => {}
    }
    let source = state.source();
    let changes_ready = matches!(&event, GitMessage::ChangedFilesReady { repo_path, .. } if repo_path == &state.repo);
    let diff_ready = matches!(&event, GitMessage::DiffFileMetasReady { repo_path, .. } if repo_path == &state.repo);
    let scroll =
        matches!(&event, GitMessage::FocusFile(_)).then(|| state.git.git_diff_scroll_id.clone());
    let task = git::update_from(app, source, event);
    if changes_ready {
        let state = &mut app.git_workbench;
        state.files.refresh_change_dirs(&state.git.git_changed_files);
        let refresh = if !state.git.git_changed_files_loading
            && std::mem::take(&mut state.files.changes_refresh_pending)
        {
            Task::done(source.message(GitMessage::RefreshChangedFiles))
        } else {
            Task::none()
        };
        let feedback = if std::mem::take(&mut state.files.changes_refreshing) {
            app.show_localized_toast(
                crate::app::state::ToastKind::Success,
                "Git 更改已刷新",
                vec![],
            )
        } else {
            Task::none()
        };
        return Task::batch([task, refresh, feedback]);
    }
    if diff_ready
        && !app.git_workbench.git.git_diff_file_metas_loading
        && std::mem::take(&mut app.git_workbench.files.diff_refresh_pending)
    {
        return Task::batch([task, Task::done(source.message(GitMessage::RefreshDiffFileMetas))]);
    }
    if let Some(id) = scroll {
        Task::batch([
            task,
            iced::widget::operation::snap_to(id, iced::widget::scrollable::RelativeOffset::START),
        ])
    } else {
        task
    }
}

fn switch_branch(app: &mut App, branch: String) -> Task<Message> {
    let state = &mut app.git_workbench;
    if state.busy()
        || state.git.selected_branch.as_deref() == Some(&branch)
        || !state.git.branches.contains(&branch)
    {
        return Task::none();
    }
    let Some(directory) = state.repo_path() else {
        return Task::none();
    };
    if state.files.has_unsaved() {
        return unsaved_toast(app);
    }
    let client = state.client();
    state.switching_branch = true;
    state.git.switching_branch = true;
    let epoch = state.epoch;
    Task::perform(
        async move {
            let response = client?
                .git_command(&vw_api_git::GitCommandRequest {
                    directory,
                    args: vec![
                        "switch".into(),
                        "--no-guess".into(),
                        "--no-overwrite-ignore".into(),
                        "--".into(),
                        branch,
                    ],
                    timeout_secs: None,
                })
                .await?;
            if response.success { Ok(()) } else { Err(response.stderr.trim().to_owned()) }
        },
        move |result| message(Event::BranchSwitched(epoch, result)),
    )
}

fn unsaved_toast(app: &mut App) -> Task<Message> {
    app.show_localized_toast(crate::app::state::ToastKind::Error, "有未保存的修改", vec![])
}

fn close_project_picker(app: &mut App) {
    app.git_workbench.project_picker_open = false;
    super::workbench_projects::close_list_controls(
        app,
        crate::app::project_order::ProjectList::GitWorkbenchPicker,
    );
}

fn inline_has_unsaved(app: &App) -> bool {
    app.navigation_tabs.preview_tabs.iter().any(|tab| tab.is_dirty)
}

fn reset_inline_checkout(git: &mut GitState) {
    let mut fresh = GitState::new(git.show_git_diff_summary, git.show_git_diff_highlight);
    fresh.diff_theme = git.diff_theme;
    fresh.merge_view = git.merge_view;
    fresh.git_diff_fullscreen = git.git_diff_fullscreen;
    fresh.git_diff_half_fullscreen = git.git_diff_half_fullscreen;
    fresh.git_worktree_options = std::mem::take(&mut git.git_worktree_options);
    fresh.git_worktree_options_project_path = git.git_worktree_options_project_path.take();
    fresh.selected_git_worktree_directory = git.selected_git_worktree_directory.take();
    fresh.selected_branch = git.selected_branch.take();
    fresh.branches = std::mem::take(&mut git.branches);
    fresh.git_repository.history = git.git_repository.history;
    fresh.git_repository.generation = git.git_repository.generation.wrapping_add(1);
    fresh.git_diff_scroll_id = iced::widget::Id::unique();
    *git = fresh;
}

fn load_inline_branches(app: &App) -> Task<Message> {
    let Some(repo_path) = crate::app::components::git_panel::git_repo_path_for_app(app) else {
        return Task::none();
    };
    let target = repo_path.clone();
    Task::perform(
        crate::app::message::spawn_blocking_opt(move || {
            let selected = desktop_git_ui::git_panel::ops::current_branch(&target);
            Some(
                desktop_git_ui::git_panel::ops::list_branches(&target)
                    .map(|branches| (selected, branches))
                    .map_err(|error| error.to_string()),
            )
        }),
        move |result| {
            message(Event::InlineBranchesReady(
                repo_path,
                result.unwrap_or_else(|| Err("无法读取本地分支".into())),
            ))
        },
    )
}

fn refresh_inline_checkout(app: &mut App) -> Task<Message> {
    if git_busy(&app.git) {
        return Task::none();
    }
    let mut tasks = vec![
        load_inline_branches(app),
        Task::done(Message::Git(Box::new(GitMessage::RefreshGitPanelData))),
    ];
    if !app.file_manager.file_manager_show_changes {
        tasks.push(crate::app::message::project::helpers::refresh_file_index(app));
    }
    Task::batch(tasks)
}

fn switch_inline_branch(app: &mut App, branch: String) -> Task<Message> {
    if git_busy(&app.git)
        || app.git.selected_branch.as_deref() == Some(&branch)
        || !app.git.branches.contains(&branch)
    {
        return Task::none();
    }
    let Some(directory) = crate::app::components::git_panel::git_repo_path_for_app(app) else {
        return Task::none();
    };
    if inline_has_unsaved(app) {
        return unsaved_toast(app);
    }
    let client = crate::app::gateway_client();
    app.git.switching_branch = true;
    super::workbench_projects::close_hidden_pickers(app);
    let repo_path = directory.clone();
    Task::perform(
        async move {
            let response = client?
                .git_command(&vw_api_git::GitCommandRequest {
                    directory,
                    args: vec![
                        "switch".into(),
                        "--no-guess".into(),
                        "--no-overwrite-ignore".into(),
                        "--".into(),
                        branch,
                    ],
                    timeout_secs: None,
                })
                .await?;
            if response.success { Ok(()) } else { Err(response.stderr.trim().to_owned()) }
        },
        move |result| message(Event::InlineBranchSwitched(repo_path, result)),
    )
}

fn select_inline_worktree(
    app: &mut App,
    option: desktop_git_ui::git_panel::types::GitWorktreeOption,
) -> Task<Message> {
    if git_busy(&app.git)
        || crate::app::components::git_panel::git_repo_path_for_app(app).as_deref()
            == Some(option.directory.as_str())
        || !app.git.git_worktree_options.iter().any(|item| item.directory == option.directory)
    {
        return Task::none();
    }
    if inline_has_unsaved(app) {
        return unsaved_toast(app);
    }
    let switch = git::update(app, GitMessage::SelectGitWorktree(option));
    Task::batch([switch, load_inline_branches(app)])
}

pub(crate) fn bottom_terminal_visible_for(app: &App, directory: Option<&str>) -> bool {
    if !super::cli_workbench::terminal_dock_visible(app) || app.terminal.is_fullscreen {
        return false;
    }
    if app.navigation_tabs.screen == Screen::Project {
        let obscured = match app.navigation_mode.workspace_mode {
            crate::app::state::WorkspaceMode::Work => {
                app.navigation_workspace.work_chat_fullscreen
                    || app.navigation_workspace.work_resource_fullscreen
            }
            crate::app::state::WorkspaceMode::Code => {
                app.chat_interaction.chat_panel_fullscreen || app.git.git_diff_fullscreen
            }
        };
        if obscured {
            return false;
        }
    }
    directory.is_none_or(|dir| app.terminal_project_path() == Some(dir))
}

fn toggle_bottom_terminal(app: &mut App, directory: Option<String>) -> Task<Message> {
    if !super::project_switcher::surface_idle(app) {
        return Task::none();
    }
    let directory = directory.or_else(|| match app.navigation_tabs.screen {
        Screen::GitWorkbench => app.git_workbench.project_directory().map(str::to_owned),
        _ => app.navigation_tabs.project_path.clone(),
    });
    if bottom_terminal_visible_for(app, directory.as_deref()) {
        return crate::app::message::view::update(
            app,
            crate::app::message::ViewMessage::ToggleTerminalPanel,
        );
    }
    if app.terminal.is_fullscreen {
        app.terminal.set_fullscreen(false);
    }
    if app.navigation_tabs.screen == Screen::Project {
        match app.navigation_mode.workspace_mode {
            crate::app::state::WorkspaceMode::Work => {
                app.navigation_workspace.work_chat_fullscreen = false;
                app.navigation_workspace.work_resource_fullscreen = false;
            }
            crate::app::state::WorkspaceMode::Code => {
                app.chat_interaction.chat_panel_fullscreen = false;
                app.git.git_diff_fullscreen = false;
            }
        }
    }
    if let Some(dir) = directory {
        if crate::app::config::gateway_client_endpoint().is_loopback()
            && !super::project_switcher::terminal_directory_available(app, &dir)
        {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "项目目录不存在或不可访问",
                vec![],
            );
        }
        app.select_terminal_project(dir.clone());
        if app.terminal.is_visible && crate::app::config::gateway_client_endpoint().is_loopback() {
            app.terminal.ensure_default_terminal(Some(std::path::PathBuf::from(&dir)));
            app.terminal.apply_app_theme(&app.appearance.app_theme);
        }
    }
    let show = super::project_switcher::show_project_terminal_panel(app);
    #[cfg(not(target_arch = "wasm32"))]
    let sync = if app.navigation_tabs.screen == Screen::Project
        && app.navigation_mode.workspace_mode == crate::app::state::WorkspaceMode::Work
    {
        crate::app::message::view::panel::sync_work_browser(app)
    } else {
        Task::none()
    };
    #[cfg(target_arch = "wasm32")]
    let sync = Task::none();
    Task::batch([show, sync])
}
