//! Project management worktree events and gateway effects.
pub(crate) mod environment;
mod managed;
mod recovery;

use crate::app::components::system_settings_projects::project_paths;
use crate::app::state::{ManagedWorktreesState, ProjectManagementTab, ToastKind};
use crate::app::{App, Message, Screen};
pub use desktop_settings_workspace::messages::{ManagedMessage, WorktreeSettingsMessage};
use iced::Task;

pub(crate) fn activate(app: &mut App) -> Task<Message> {
    match app.worktree_settings.active_tab {
        ProjectManagementTab::Projects => Task::none(),
        ProjectManagementTab::Worktrees => {
            let paths = project_paths(app);
            let selected = app
                .worktree_settings
                .selected_project
                .as_ref()
                .filter(|path| paths.contains(path))
                .cloned()
                .or_else(|| paths.into_iter().next());
            select(app, selected)
        }
        ProjectManagementTab::Configuration => {
            let policy = update(app, WorktreeSettingsMessage::Refresh);
            let environment = environment::update(app, environment::EnvironmentMessage::Refresh);
            Task::batch([policy, environment])
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn catalog_changed(app: &mut App) -> Task<Message> {
    if app.navigation_tabs.screen == Screen::Projects
        && app.worktree_settings.active_tab == ProjectManagementTab::Worktrees
        && app
            .worktree_settings
            .selected_project
            .as_ref()
            .is_none_or(|path| !project_paths(app).contains(path))
    {
        return activate(app);
    }
    Task::none()
}

fn busy(app: &App) -> bool {
    app.worktree_settings.recovery.pending.is_some() || app.worktree_settings.managed.git_deleting
}

fn select(app: &mut App, path: Option<String>) -> Task<Message> {
    if busy(app) {
        return Task::none();
    }
    let state = &mut app.worktree_settings;
    state.selected_project = path;
    reset_inventory(state);
    managed::update(app, ManagedMessage::Refresh)
}

fn reset_inventory(state: &mut crate::app::state::WorktreeSettingsState) {
    desktop_settings_workspace::recovery::invalidate(state);
    state.managed =
        ManagedWorktreesState { generation: state.managed.generation, ..Default::default() };
}

pub(crate) fn deactivate(app: &mut App) {
    if app.worktree_settings.active_tab == ProjectManagementTab::Worktrees && !busy(app) {
        reset_inventory(&mut app.worktree_settings);
    }
}

pub(crate) fn update(app: &mut App, event: WorktreeSettingsMessage) -> Task<Message> {
    use WorktreeSettingsMessage::*;
    match event {
        TabSelected(tab) => {
            if tab == app.worktree_settings.active_tab || busy(app) {
                return Task::none();
            }
            if app.worktree_settings.active_tab == ProjectManagementTab::Worktrees {
                reset_inventory(&mut app.worktree_settings);
            }
            app.worktree_settings.active_tab = tab;
            return activate(app);
        }
        ProjectSelected(path) => {
            if app.worktree_settings.active_tab == ProjectManagementTab::Worktrees
                && app.worktree_settings.selected_project.as_ref() != Some(&path)
                && project_paths(app).contains(&path)
            {
                return select(app, Some(path));
            }
            return Task::none();
        }
        Recovery(event) => return recovery::update(app, event),
        Environment(event) => return environment::update(app, event),
        Managed(event) => return managed::update(app, event),
        RevealFinished(Err(error)) => {
            return app.show_error_toast(error);
        }
        RevealFinished(Ok(())) => return Task::none(),
        _ => {}
    }

    use desktop_settings_workspace::worktrees::{UpdatePlan, prepare};
    let current = crate::app::state::worktree_policy_identity();
    let (policy, refresh, failed, saved) =
        match prepare(&mut app.worktree_settings, event, current.clone()) {
            UpdatePlan::Ignore => return Task::none(),
            UpdatePlan::Refresh => return update(app, Refresh),
            UpdatePlan::Apply { policy, refresh, failed, saved } => {
                (policy, refresh, failed, saved)
            }
        };
    let generation = app.worktree_settings.generation;
    let client = crate::app::config::gateway_client();
    if let Some(policy) = policy {
        return Task::perform(
            async move { desktop_settings_workspace::worktrees::save_policy(&client?, policy).await },
            move |result| {
                Message::ProjectWorktrees(Saved { identity: current.clone(), generation, result })
            },
        );
    }
    if refresh {
        return Task::perform(
            async move { desktop_settings_workspace::worktrees::load_policy(&client?).await },
            move |result| {
                Message::ProjectWorktrees(Loaded { identity: current.clone(), generation, result })
            },
        );
    }
    if failed {
        return app.show_localized_toast(
            ToastKind::Error,
            "工作树设置请求失败，未提交的编辑已保留。",
            vec![],
        );
    }
    if saved {
        return app.show_localized_toast(ToastKind::Success, "工作树设置已保存。", vec![]);
    }
    Task::none()
}

pub(crate) fn gateway_changed(app: &mut App) -> Task<Message> {
    desktop_settings_workspace::worktrees::gateway_changed(&mut app.worktree_settings);
    if app.navigation_tabs.screen == Screen::Projects { activate(app) } else { Task::none() }
}
