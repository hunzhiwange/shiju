use super::{App, Event, Message, Page, Task, select_page, tasks};
use tasks::{CenterEvent, DetailTab};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HistoryPage {
    account: Option<String>,
    page: Page,
    tasks: Option<TasksPage>,
}

#[derive(Clone, PartialEq, Eq)]
struct TasksPage {
    schedules: bool,
    detail: Option<(String, DetailTab)>,
}

impl HistoryPage {
    pub(crate) fn current(app: &App) -> Self {
        let state = &app.digital_employees;
        Self {
            account: app.account.active_account().map(|account| account.id().to_owned()),
            page: state.page,
            tasks: (state.page == Page::Tasks).then(|| TasksPage {
                schedules: state.tasks.schedules,
                detail: state.tasks.drawer.as_ref().map(|drawer| (drawer.id.clone(), drawer.tab)),
            }),
        }
    }

    pub(crate) fn available(&self, app: &App) -> bool {
        self.account.as_deref() == app.account.active_account().map(|account| account.id())
    }

    pub(crate) fn restore(&self, app: &mut App) -> Task<Message> {
        let page = select_page(app, self.page);
        let Some(target) = &self.tasks else { return page };
        let schedules = if app.digital_employees.tasks.schedules != target.schedules {
            super::update(app, Event::Tasks(CenterEvent::ViewSchedules(target.schedules)))
        } else {
            Task::none()
        };
        let drawer = app.digital_employees.tasks.drawer.as_ref();
        let event = match &target.detail {
            Some((id, tab)) if drawer.is_none_or(|drawer| drawer.id != *id) => {
                Some(CenterEvent::Open(id.clone(), *tab))
            }
            Some((_, tab)) if drawer.is_some_and(|drawer| drawer.tab != *tab) => {
                Some(CenterEvent::DetailTab(*tab))
            }
            None if drawer.is_some() => Some(CenterEvent::Close),
            _ => None,
        };
        let detail = event.map_or_else(Task::none, |event| super::update(app, Event::Tasks(event)));
        Task::batch([page, schedules, detail])
    }
}

pub(crate) fn blocked(app: &App) -> bool {
    let state = &app.digital_employees;
    state.chat_picker.is_some()
        || (state.page == Page::Tasks
            && (state.tasks.draft.is_some()
                || state.tasks.confirmation.is_some()
                || state.tasks.busy))
}
