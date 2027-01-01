use super::{
    App, BuiltinWorkView, Message, Screen, TAB_ID, TaskBoardDetailTab, TaskBoardMessage,
    TaskBoardViewMode, ViewMessage, WorkProjectTab, close_task_detail, detail_mutation_pending,
    open_detailed_task, open_work_project, update,
};
use crate::app::resource_tabs::board as resource_board;
use desktop_task_board::{state::State, work_log::Event, work_views::SidebarWorkView};
use iced::Task;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HistoryPage {
    resource: Option<u64>,
    project: String,
    list: ListPage,
    mode: TaskBoardViewMode,
    surface: Surface,
}

#[derive(Clone, PartialEq, Eq)]
enum ListPage {
    Work(SidebarWorkView),
    Project(WorkProjectTab),
}

impl ListPage {
    fn current(board: &State) -> Self {
        if let Some(project) = &board.work_project {
            Self::Project(project.tab)
        } else {
            Self::Work(match &board.selected_work_view {
                Some(id) => SidebarWorkView::Saved(id.clone()),
                None => SidebarWorkView::Builtin(board.work_view),
            })
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Surface {
    List,
    Detail { task_id: String, inline: bool, tab: TaskBoardDetailTab },
    WorkLog,
    PixelOffice,
}

impl Surface {
    fn current(board: &State) -> Self {
        if board.task_board_worktree_pixel_office {
            Self::PixelOffice
        } else if board.work_log.is_some() {
            Self::WorkLog
        } else if let Some(task) = &board.task_board_viewing_logs
            && (!board.work_detail_automatic
                || board.task_board_detail_tab == TaskBoardDetailTab::Logs)
        {
            Self::Detail {
                task_id: task.id.clone(),
                inline: board.work_detail_inline,
                tab: board.task_board_detail_tab,
            }
        } else {
            Self::List
        }
    }
}

impl HistoryPage {
    pub(crate) fn current(app: &App) -> Option<Self> {
        let board = &app.task_board;
        Some(Self {
            resource: resource_board::active_id(app),
            project: app.resource_tabs.boards.project(&app.navigation_tabs).clone()?,
            list: ListPage::current(board),
            mode: board.work_display_mode(),
            surface: Surface::current(board),
        })
    }

    pub(crate) fn can_restore(&self, app: &App) -> bool {
        let tabs = &app.navigation_tabs;
        let tab = tabs.open_tabs.iter().find(|tab| tab.id == TAB_ID && tab.screen == Screen::TaskBoard);
        if let Some(id) = self.resource {
            if resource_board::owner(app, id, &self.project).is_none() {
                return false;
            }
            if resource_board::active_id(app) != Some(id) || app.board_project().as_ref() != Some(&self.project) {
                return true;
            }
        } else if tab.is_none() {
            return false;
        }
        let board = &app.task_board;
        if self.resource.is_some() || (tabs.screen == Screen::TaskBoard
            && tabs.project_path.as_ref() == Some(&self.project))
        {
            if let ListPage::Work(SidebarWorkView::Saved(id)) = &self.list
                && !board.saved_work_views.iter().any(|view| view.id == *id)
            {
                return false;
            }
            return match &self.surface {
                Surface::Detail { task_id, .. } => {
                    board.task_board_loading || task_exists(board, task_id)
                }
                _ => true,
            };
        }
        tab.is_some_and(|tab| tab.project_path.as_ref() == Some(&self.project))
            || std::path::Path::new(&self.project).is_dir()
    }

    pub(crate) fn restore(&self, app: &mut App) -> Task<Message> {
        let tabs = &app.navigation_tabs;
        let activate = if let Some(id) = self.resource {
            let select = resource_board::restore(app, id, &self.project);
            if resource_board::active_id(app) != Some(id) {
                return select;
            }
            select
        } else if tabs.screen == Screen::TaskBoard
            && tabs.project_path.as_ref() == Some(&self.project)
        {
            Task::none()
        } else if tabs
            .open_tabs
            .iter()
            .any(|tab| tab.id == TAB_ID && tab.project_path.as_ref() == Some(&self.project))
        {
            crate::app::message::view::update(app, ViewMessage::TabSelected(TAB_ID.into()))
        } else if resource_board::active_id(app).is_some() {
            super::open_tab(app, self.project.clone())
        } else {
            open_work_project(app, &self.project, None)
        };

        app.task_board.work_sidebar_opening_task = None;
        let close_office = if app.task_board.task_board_worktree_pixel_office
            && self.surface != Surface::PixelOffice
        {
            update(app, TaskBoardMessage::ToggleWorktreePixelOffice(false))
        } else {
            Task::none()
        };
        let close_log = if app.task_board.work_log.is_some() && self.surface != Surface::WorkLog {
            update(app, TaskBoardMessage::WorkLog(Event::Close))
        } else {
            Task::none()
        };
        let list = if self.list == ListPage::current(&app.task_board) {
            Task::none()
        } else {
            match &self.list {
                ListPage::Work(SidebarWorkView::Builtin(view)) => {
                    update(app, TaskBoardMessage::SelectWorkView(*view))
                }
                ListPage::Work(SidebarWorkView::Saved(id)) => {
                    update(app, TaskBoardMessage::OpenSavedWorkView(id.clone()))
                }
                ListPage::Project(tab) if app.task_board.work_project.is_some() => {
                    update(app, TaskBoardMessage::SelectWorkProjectTab(*tab))
                }
                ListPage::Project(tab) => open_work_project(app, &self.project, Some(*tab)),
            }
        };
        if self.list != ListPage::current(&app.task_board) {
            return Task::batch([activate, close_office, close_log, list]);
        }
        let mode = if self.mode != app.task_board.work_display_mode() {
            update(app, TaskBoardMessage::SelectWorkDisplayMode(self.mode))
        } else {
            Task::none()
        };
        let surface = match &self.surface {
            Surface::Detail { .. } => self.restore_detail(app),
            Surface::List
                if matches!(Surface::current(&app.task_board), Surface::Detail { .. }) =>
            {
                update(app, TaskBoardMessage::CloseTaskLogs)
            }
            Surface::WorkLog if app.task_board.work_log.is_none() => {
                let close = close_task_detail(app);
                Task::batch([close, update(app, TaskBoardMessage::WorkLog(Event::Toggle))])
            }
            Surface::PixelOffice if !app.task_board.task_board_worktree_pixel_office => {
                update(app, TaskBoardMessage::ToggleWorktreePixelOffice(true))
            }
            _ => Task::none(),
        };
        Task::batch([activate, close_office, close_log, list, mode, surface])
    }

    pub(crate) fn same_project(&self, other: &Self) -> bool {
        self.resource == other.resource && self.project == other.project
    }

    pub(crate) fn detail_list_visible(&self, current: &Self) -> bool {
        matches!(self.surface, Surface::Detail { .. })
            && current.surface == Surface::List
            && self.same_project(current)
            && current.list == self.list
            && current.mode == self.mode
    }

    pub(crate) fn restore_detail(&self, app: &mut App) -> Task<Message> {
        let Surface::Detail { task_id, inline, tab } = &self.surface else {
            return Task::none();
        };
        let board = &app.task_board;
        if self.surface == Surface::current(board) || !task_exists(board, task_id) {
            return Task::none();
        }
        if board.work_detail_inline == *inline
            && (!board.work_detail_automatic || *tab == TaskBoardDetailTab::Logs)
            && board.task_board_viewing_logs.as_ref().is_some_and(|task| task.id == *task_id)
        {
            return update(app, TaskBoardMessage::SelectDetailTab(*tab));
        }
        let open = if *inline {
            open_detailed_task(app, self.project.clone(), task_id.clone(), false)
        } else {
            update(
                app,
                TaskBoardMessage::OpenTaskDetail {
                    project_path: self.project.clone(),
                    task_id: task_id.clone(),
                },
            )
        };
        if app.task_board.task_board_detail_tab != *tab {
            return Task::batch([open, update(app, TaskBoardMessage::SelectDetailTab(*tab))]);
        }
        open
    }
}

fn task_exists(board: &State, task_id: &str) -> bool {
    board.task_board_tasks.iter().any(|task| task.id == task_id && !task.deleted)
}

pub(crate) fn history_navigation_blocked(app: &App) -> bool {
    let board = &app.task_board;
    app.task_board_active()
        && !app.navigation_panels.show_system_settings
        && (board.task_board_create_modal_open
            || board.task_board_settings_modal_open
            || board.work_search.is_some()
            || board.work_log.as_ref().is_some_and(|log| log.has_dialog())
            || (board.task_board_viewing_logs.is_some()
                && (detail_mutation_pending(app)
                    || board.detail.editor.is_some()
                    || board.detail.prompt_draft.is_some()
                    || board.detail.deleting_comment.is_some()
                    || board.detail.issue_link_draft.is_some()
                    || board.detail.has_time_tracking_dialog())))
}
