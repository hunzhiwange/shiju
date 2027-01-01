use super::{App, Event, Kind, Message, Screen, active, find, panel, replace_launcher, update};
use desktop_apps_ui::apps_tiles::Event as Action;
use desktop_assets::assets::Icon;
use iced::Task;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    #[cfg(not(target_arch = "wasm32"))]
    Standalone(&'static super::pages::Entry),
    TaskBoard,
    Knowledge,
    Workflow,
    Agents,
    #[cfg(not(target_arch = "wasm32"))]
    Workbench,
    #[cfg(not(target_arch = "wasm32"))]
    Git(crate::app::git_workbench::Tab),
}

impl Page {
    pub(super) fn label(self) -> (&'static str, Icon) {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Standalone(entry) => (entry.title, entry.icon),
            Self::TaskBoard => ("任务池", Icon::ListTask),
            Self::Knowledge => ("知识库", Icon::Journals),
            Self::Workflow => ("工作流", Icon::GitBranch),
            Self::Agents => ("第三方智能体", Icon::Terminal),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench => ("我的工作台", Icon::Terminal),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Git(tab) => (
                tab.title(),
                match tab {
                    crate::app::git_workbench::Tab::Combined => Icon::GitBranch,
                    crate::app::git_workbench::Tab::Changes => Icon::FileDiff,
                    crate::app::git_workbench::Tab::Files => Icon::FolderClosed,
                },
            ),
        }
    }

    pub(super) fn view(self, app: &App, _id: u64) -> iced::Element<'_, Message> {
        let screen = match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Standalone(entry) => return entry.view(app, _id),
            Self::TaskBoard => {
                if app.resource_tabs.boards.mounted() == Some(_id) {
                    return crate::app::views::task_board::view(app);
                }
                return super::board::preview(app, Some(_id));
            }
            Self::Knowledge => Screen::Knowledge,
            Self::Workflow => Screen::WorkflowTool,
            Self::Agents => return crate::app::components::third_party_settings::view_at(
                app, desktop_ui_controls::settings_navigation::ThirdPartyPage::Agents,
            ),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench => Screen::CliWorkbench,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Git(tab) => return crate::app::git_workbench::view(app, tab),
        };
        app.view_tab_page(screen, None)
    }
}

// Resource tabs keep Screen::Project for layout and workspace routing.
pub(crate) fn content_screen(app: &App) -> Screen {
    if app.navigation_tabs.screen != Screen::Project {
        return app.navigation_tabs.screen;
    }
    #[cfg(not(target_arch = "wasm32"))]
    match active(app).and_then(|id| find(app, id)).map(|tab| &tab.kind) {
        Some(Kind::App(Page::Standalone(entry))) if entry.visible() => return entry.screen(),
        Some(Kind::App(Page::TaskBoard)) if super::board::active_id(app).is_some() => {
            return Screen::TaskBoard;
        }
        Some(Kind::App(Page::Agents)) => return Screen::ThirdPartyAgents,
        _ => {}
    }
    app.navigation_tabs.screen
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn active_git(app: &App) -> Option<crate::app::git_workbench::Tab> {
    match &find(app, active(app)?)?.kind {
        Kind::App(Page::Git(tab)) => Some(*tab),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn workbench_visible(app: &App) -> bool {
    matches!(
        active(app).and_then(|id| find(app, id)).map(|tab| &tab.kind),
        Some(Kind::App(Page::Workbench))
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn switch_git(app: &mut App, tab: crate::app::git_workbench::Tab) -> bool {
    let Some(id) = active(app) else { return false };
    let Some(super::Tab { kind: Kind::App(Page::Git(current)), .. }) = super::find_mut(app, id)
    else {
        return false;
    };
    *current = tab;
    super::mark_changed(app, id);
    true
}

pub(super) fn launch(app: &mut App, id: u64, action: Action) -> Task<Message> {
    let page = match action {
        Action::OpenKnowledge => Page::Knowledge,
        Action::OpenWorkflowTool => Page::Workflow,
        Action::OpenThirdPartyAgents => Page::Agents,
        #[cfg(not(target_arch = "wasm32"))]
        Action::OpenCliWorkbench => Page::Workbench,
        #[cfg(not(target_arch = "wasm32"))]
        Action::OpenGitWorkbench(tab) => Page::Git(tab),
        #[cfg(not(target_arch = "wasm32"))]
        Action::OpenFileEditor => return update(app, Event::OpenFile(id)),
        Action::OpenWebUrlWithTitleAndSize(url, ..) => {
            return super::open_address(app, id, &url);
        }
        Action::ToggleWebLinksMenu
        | Action::WebBookmarkEditStart(_)
        | Action::OpenUrlExternal(_) => {
            return app.dispatch(crate::app::views::apps::tile_message(action));
        }
        _ => return Task::none(),
    };
    replace_launcher(app, id, Kind::App(page));
    activate(app)
}

pub(super) fn activate(app: &mut App) -> Task<Message> {
    super::board::runtime::sync(app);
    let current = active(app).and_then(|id| match &find(app, id)?.kind {
        #[cfg(not(target_arch = "wasm32"))]
        Kind::App(Page::Standalone(entry))
            if !entry.visible() || app.navigation_panels.show_system_settings => None,
        Kind::App(page) => Some((id, *page)),
        _ => None,
    });
    if current == app.resource_tabs.active_app {
        #[cfg(not(target_arch = "wasm32"))]
        match current {
            Some((id, Page::Standalone(entry))) => entry.sync_selection(app, id),
            Some((id, Page::Agents)) => super::pages::sync_agents(app, id),
            _ => {}
        }
        return Task::none();
    }
    app.resource_tabs.active_app = current;
    let Some((_, page)) = current else { return Task::none() };
    match page {
        #[cfg(not(target_arch = "wasm32"))]
        Page::Standalone(entry) => entry.activate(app),
        Page::TaskBoard => {
            let project_changed = app.task_board.work_prefs_project.as_ref() != app.board_project().as_ref();
            let task = crate::app::message::task_board::activate_tab(app, project_changed);
            super::board::runtime::scope(app, task)
        }
        Page::Knowledge => crate::app::message::knowledge_tool::ensure_loaded(app),
        Page::Workflow => crate::apps::workflow::ensure_initialized(app),
        Page::Agents => {
            app.apps_catalog.third_party_page =
                desktop_ui_controls::settings_navigation::ThirdPartyPage::Agents;
            panel::refresh_third_party_agents(app)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Page::Workbench => crate::app::cli_workbench::open_resource(app),
        #[cfg(not(target_arch = "wasm32"))]
        Page::Git(_) => crate::app::git_workbench::activate(app),
    }
}
