use super::ViewMessage;
use crate::app::message::{self, ProjectMessage, task_board};
use crate::app::{App, AppTab, FocusArea, Message, Screen, resource_tabs};
use desktop_navigation::panel::tabs as domain;
use iced::Task;

pub(crate) fn work_resource_tab_id(id: u64) -> String {
    format!("{}{id}", domain::WORK_RESOURCE_TAB_PREFIX)
}

pub(crate) fn active_work_resource_tab(app: &App) -> Option<u64> {
    if app.navigation_tabs.screen != Screen::Project {
        return None;
    }
    let id = app.navigation_tabs.active_tab_id.as_deref()?;
    let resource_id = domain::parse_work_resource_tab_id(id)?;
    app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == id).then_some(resource_id)
}

pub(crate) fn show_work_resource_tab(
    app: &mut App,
    id: u64,
    title: String,
    project_path: Option<String>,
) -> Task<Message> {
    let id = work_resource_tab_id(id);
    if !app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == id) {
        app.navigation_tabs.open_tabs.push(AppTab {
            id: id.clone(),
            title,
            screen: Screen::Project,
            project_path,
        });
    }
    app.navigation_panels.show_system_settings = false;
    update(app, ViewMessage::TabSelected(id))
}

fn move_resource_tab_to_panel(app: &mut App, resource_id: u64) -> Task<Message> {
    let id = work_resource_tab_id(resource_id);
    app.navigation_panels.tab_context_menu = None;
    if !resource_tabs::can_demote(app, resource_id) {
        return Task::none();
    }
    let Some(index) = app.navigation_tabs.open_tabs.iter().position(|tab| tab.id == id) else {
        return Task::none();
    };
    let Some(project) = app.navigation_tabs.open_tabs[index].project_path.clone() else {
        return Task::none();
    };
    app.navigation_tabs.open_tabs.remove(index);
    if app.navigation_tabs.hovered_tab_id.as_deref() == Some(id.as_str()) {
        app.navigation_tabs.hovered_tab_id = None;
    }
    let (project_id, title) = desktop_workspace::projects::project_tab(&project);
    if !app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == project_id) {
        app.navigation_tabs.open_tabs.insert(
            index,
            AppTab {
                id: project_id.clone(),
                title,
                screen: Screen::Project,
                project_path: Some(project),
            },
        );
    }
    let select = update(app, ViewMessage::TabSelected(project_id));
    Task::batch([select, resource_tabs::demote(app, resource_id)])
}

pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    let local = match message {
        ViewMessage::GoHome => domain::Message::GoHome,
        ViewMessage::HomeAppsBarScrollChanged(x) => domain::Message::HomeAppsBarScrollChanged(x),
        ViewMessage::HomeAppsBarPrev => domain::Message::HomeAppsBarPrev,
        ViewMessage::HomeAppsBarNext => domain::Message::HomeAppsBarNext,
        ViewMessage::TabSelected(id) if app.navigation_tabs.open_tabs.iter()
            .any(|tab| tab.id == id && !tab.screen.visible()) => domain::Message::GoHome,
        ViewMessage::TabSelected(id) => domain::Message::TabSelected(id),
        ViewMessage::TabClosed(id) => domain::Message::TabClosed(id),
        ViewMessage::CloseTabs(id, scope) => domain::Message::CloseTabs(id, scope),
        ViewMessage::MoveTab(id, target) => domain::Message::MoveTab(id, target),
        ViewMessage::RenameTab(event) => return app.rename_main_tab(event),
        ViewMessage::MoveResourceTabToPanel(id) => return move_resource_tab_to_panel(app, id),
        ViewMessage::TabContextMenu(menu) => domain::Message::TabContextMenu(menu),
        ViewMessage::TabHovered(id) => domain::Message::TabHovered(id),
        _ => return Task::none(),
    };
    let closing_tabs =
        matches!(&local, domain::Message::TabClosed(_) | domain::Message::CloseTabs(..));
    let resource_ids: Vec<_> = if closing_tabs {
        app.navigation_tabs
            .open_tabs
            .iter()
            .filter_map(|tab| domain::parse_work_resource_tab_id(&tab.id))
            .collect()
    } else {
        Vec::new()
    };
    let closes_task_board_directly =
        matches!(&local, domain::Message::TabClosed(id) if id == task_board::TAB_ID);
    let closes_tabs_in_bulk = matches!(&local, domain::Message::CloseTabs(..));
    let had_task_board_tab = closes_tabs_in_bulk
        && app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == task_board::TAB_ID);
    let selects_tab = matches!(&local, domain::Message::TabSelected(_));
    let was_task_board = app.navigation_tabs.screen == Screen::TaskBoard;
    let previous_screen = app.navigation_tabs.screen;
    let previous_tab = app.navigation_tabs.active_tab_id.clone();
    let update = domain::update(
        &mut app.navigation_tabs,
        &mut app.navigation_mode.code_projects_menu_open,
        &mut app.navigation_panels,
        local,
    );
    let mut close_tasks = Vec::new();
    for resource_id in resource_ids {
        if !app.navigation_tabs
            .open_tabs
            .iter()
            .any(|tab| domain::parse_work_resource_tab_id(&tab.id) == Some(resource_id))
        {
            close_tasks.push(resource_tabs::remove(app, resource_id));
        }
    }
    let selects_tab =
        selects_tab || (closing_tabs && app.navigation_tabs.active_tab_id != previous_tab);
    if was_task_board
        && (selects_tab || app.navigation_tabs.screen != previous_screen)
        && crate::app::components::system_settings::task_settings::active_tab(app).is_some()
    {
        close_tasks.push(super::settings::update(app, ViewMessage::ToggleSystemSettings));
    }
    let closes_task_board = closes_task_board_directly
        || (had_task_board_tab
            && !app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == task_board::TAB_ID));
    if app.navigation_tabs.screen != previous_screen || app.navigation_tabs.active_tab_id != previous_tab {
        app.session_state.session_view_cache.navigation_generation += 1;
    }
    let task_board_active = app.navigation_tabs.screen == Screen::TaskBoard;
    if was_task_board || task_board_active || closes_task_board {
        app.task_board.show_task_board = task_board_active;
    }
    if closes_task_board {
        task_board::close_tab(app);
    }
    let task = Task::batch(std::iter::once(update.task.map(|()| Message::None)).chain(close_tasks));
    let project_changed = match &update.effect {
        Some(
            domain::Effect::GoHome { previous_project_path }
            | domain::Effect::TabSelected { previous_project_path, .. }
            | domain::Effect::TabClosed { previous_project_path },
        ) => {
            let changed = previous_project_path != &app.navigation_tabs.project_path;
            if changed
                && let Some(path) = previous_project_path
                && let Some(id) = app.session_state.active_session_id.clone()
            {
                app.session_state
                    .parked_project_tab_sessions
                    .insert(path.clone(), id);
                app.stash_active_session_view();
            }
            if selects_tab
                && let Some(id) = app.navigation_tabs.active_tab_id.as_ref()
                && let Some(path) = app.navigation_tabs.project_path.clone()
                && app.navigation_tabs.deferred_project_tabs.remove(id)
            {
                return Task::batch([
                    task,
                    app.start_restored_project(path, previous_project_path.clone()),
                ]);
            }
            changed
        }
        _ => false,
    };
    let restore_tab_at_generation = (selects_tab
        && app.navigation_tabs.screen == Screen::Project
        && active_work_resource_tab(app).is_none()
        && app.session_state.active_session_id.is_none()
        && app.navigation_tabs.project_path.as_ref().is_some_and(|path| {
            app.session_state.parked_project_tab_sessions.contains_key(path)
        }))
    .then_some(app.session_state.session_view_cache.navigation_generation);
    let reload = if project_changed
        || restore_tab_at_generation.is_some()
        || matches!(&update.effect, Some(domain::Effect::GoHome { .. }))
    {
        app.reload_sessions_for_tab(
            app.navigation_tabs.project_path.clone(),
            restore_tab_at_generation,
        )
    } else {
        Task::none()
    };
    if selects_tab
        && app.navigation_tabs.screen == Screen::Preview
        && let Some(path) = app.navigation_tabs.active_preview_path.clone()
    {
        app.focus_area = FocusArea::Preview;
        #[cfg(not(target_arch = "wasm32"))]
        crate::app::message::preview::lsp::sync_lsp_for_path(app, &path);
        #[cfg(target_arch = "wasm32")]
        let _ = path;
    }
    let effect = match update.effect {
        Some(domain::Effect::GoHome { previous_project_path }) => {
            if project_changed {
                app.reset_task_board_project_state();
            }
            app.switch_project_terminal(previous_project_path, None);
            app.workspace_state.project_id = None;
            Task::batch(vec![
                crate::app::message::terminal::reap_retired_task(app),
                if project_changed {
                    app.reload_project_chat_preferences(true)
                } else {
                    Task::none()
                },
            ])
        }
        Some(domain::Effect::TabSelected { previous_project_path, .. }) => {
            if project_changed {
                app.reset_task_board_project_state();
            }
            app.switch_project_terminal(
                previous_project_path.clone(),
                app.navigation_tabs.project_path.clone(),
            );
            let reap_task = crate::app::message::terminal::reap_retired_task(app);
            if project_changed {
                let preferences = app.reload_project_chat_preferences(true);
                let mut tasks = vec![reap_task, preferences];
                if let Some(path) = app.navigation_tabs.project_path.clone() {
                    tasks.push(Task::done(Message::Git(
                        crate::app::message::GitMessage::RefreshGitPanelData,
                    )));
                    if app.has_file_index(&path) {
                        let needs_refresh = app
                            .workspace_state
                            .file_index_cache
                            .get(&path)
                            .is_some_and(|files| files.is_empty());
                        if needs_refresh {
                            tasks.push(crate::app::message::project::helpers::refresh_file_index(
                                app,
                            ));
                        }
                    } else {
                        let path_clone = path.clone();
                        let index_task = Task::perform(
                            async move {
                                crate::app::message::spawn_blocking_opt(move || {
                                    Some(crate::app::load_file_index(&path_clone))
                                })
                                .await
                                .unwrap_or_default()
                            },
                            move |result| {
                                Message::Project(ProjectMessage::FileIndexLoaded {
                                    project_path: path,
                                    result,
                                })
                            },
                        );
                        tasks.push(index_task);
                    }
                }
                Task::batch(tasks)
            } else {
                reap_task
            }
        }
        Some(domain::Effect::TabClosed { previous_project_path }) => {
            let mut tasks = Vec::new();
            app.switch_project_terminal(
                previous_project_path.clone(),
                app.navigation_tabs.project_path.clone(),
            );
            tasks.push(crate::app::message::terminal::reap_retired_task(app));
            if project_changed {
                app.reset_task_board_project_state();
                tasks.push(app.reload_project_chat_preferences(true));
            }
            Task::batch(tasks)
        }
        _ => Task::none(),
    };
    let effect = Task::batch([reload, effect]);
    let activate = if selects_tab {
        activate_page(app, project_changed)
    } else {
        Task::none()
    };
    Task::batch([task, effect, activate])
}

fn activate_page(app: &mut App, project_changed: bool) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    use crate::app::{cli_workbench, digital_employees, webview_runtime::download_tab};

    let first_selection = app.main_tabs.take_deferred(app.navigation_tabs.active_tab_id.as_deref());
    match app.navigation_tabs.screen {
        Screen::TaskBoard => task_board::activate_tab(app, project_changed),
        Screen::Knowledge => message::knowledge_tool::ensure_loaded(app),
        Screen::WorkflowTool => crate::apps::workflow::ensure_initialized(app),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::GitWorkbench => crate::app::git_workbench::activate(app),
        Screen::Projects => Task::batch([
            message::project_worktrees::activate(app),
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::workbench_projects::refresh_catalog(app, false),
        ]),
        _ if !first_selection => Task::none(),
        Screen::ThirdPartyAgents => super::apps::refresh_third_party_agents(app),
        Screen::Cron => message::settings::refresh_cron_page(app),
        Screen::AgentManagement(page) => message::settings::refresh_agent_management(app, page),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::CliWorkbench => cli_workbench::update(
            app,
            cli_workbench::Event::Open { backend: None, native_app: None },
        ),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::DigitalEmployees => digital_employees::update(app, digital_employees::Event::Open),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ExpertHub => message::skill_hub::update(app, message::SkillHubMessage::Open),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ShijuSkills => {
            message::skill_hub::update(app, message::SkillHubMessage::OpenShijuSkills)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ShijuApps => message::shiju_apps::update(app, message::ShijuAppsMessage::Open),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::WebviewDownloads => download_tab::update(app, download_tab::Event::Refresh),
        _ => Task::none(),
    }
}
#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tabs_tests;
