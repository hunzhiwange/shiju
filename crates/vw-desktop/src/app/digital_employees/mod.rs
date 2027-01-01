mod api;
mod assistants;
mod assistants_view;
mod board;
mod board_api;
mod board_view;
pub(crate) mod chat;
pub(crate) mod chat_picker;
pub(crate) mod cron_schedules;
mod departments;
pub(crate) mod history;
mod portraits;
mod shared;
mod shared_api;
mod shared_view;
mod task_api;
mod task_schedule;
mod task_schedule_view;
mod tasks;
mod tasks_view;
mod trend;
mod view;
mod workflows;
mod workflows_view;

use crate::app::{App, AppTab, Message, Screen};
use iced::{Subscription, Task};

pub(crate) fn subscription(app: &App) -> Subscription<Message> {
    Subscription::batch([board::subscription(app), tasks::subscription(app)])
}
pub(crate) use view::{page_content, standalone, view};

pub(crate) fn is_fullscreen(app: &App) -> bool {
    app.digital_employees.board.fullscreen && board_window(app).is_some()
}

fn board_window(app: &App) -> Option<iced::window::Id> {
    if crate::app::resource_tabs::apps::content_screen(app) == Screen::DigitalEmployees
        && app.digital_employees.page == Page::Board
        && app.account.active_account().is_some()
    {
        app.main_window_id
    } else {
        None
    }
}

pub(crate) fn exit_fullscreen(app: &mut App) -> Task<Message> {
    if std::mem::take(&mut app.digital_employees.board.fullscreen)
        && let Some(id) = app.main_window_id
    {
        return iced::window::set_mode(id, iced::window::Mode::Windowed);
    }
    Task::none()
}

const TAB_ID: &str = "shiju-digital-employees";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Workbench,
    Board,
    Tasks,
    Assistants,
    Shared,
    Workflows,
}

#[derive(Default)]
pub(crate) struct State {
    generation: u64,
    chat_scope_request: u64,
    chat_request_floor: u64,
    chat_scope: Option<chat::Scope>,
    chat_picker: Option<chat_picker::Picker>,
    cron_schedules: cron_schedules::State,
    history_label_request: Option<chat::HistoryLabelRequest>,
    pub(crate) page: Page,
    assistants: assistants::List,
    board: board::Board,
    tasks: tasks::Center,
    shared: shared::Shared,
    workflows: workflows::List,
    summary: Option<Box<api::Summary>>,
    loading: bool,
    error: Option<desktop_i18n::workflow::Feedback>,
    trend_values: [bool; 2],
}

#[derive(Clone)]
pub(crate) enum Event {
    Open,
    ChatScopeChecked(u64, Result<chat::Scope, desktop_i18n::workflow::Feedback>, Option<chat::ChatIntent>),
    ChatPicker(chat_picker::Event),
    CronSchedules(cron_schedules::Event),
    HistoryLabelLoaded(chat::HistoryLabelRequest, Option<chat::EmployeeAppearance>),
    SelectPage(Page),
    Assistants(assistants::ListEvent),
    Board(board::BoardEvent),
    Tasks(tasks::CenterEvent),
    TaskRoute(tasks::Phase, Option<String>),
    NewTask(String),
    Shared(shared::ListEvent),
    Workflows(workflows::ListEvent),
    Refresh,
    Loaded(u64, Result<Box<api::Summary>, desktop_i18n::workflow::Feedback>),
    ToggleValues(trend::Metric),
}

impl std::fmt::Debug for Event {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Open => "Open",
            Self::ChatScopeChecked(..) => "ChatScopeChecked",
            Self::ChatPicker(_) => "ChatPicker",
            Self::CronSchedules(_) => "CronSchedules",
            Self::HistoryLabelLoaded(..) => "HistoryLabelLoaded",
            Self::SelectPage(_) => "SelectPage",
            Self::Assistants(_) => "Assistants",
            Self::Board(_) => "Board",
            Self::Tasks(_) => "Tasks",
            Self::TaskRoute(..) => "TaskRoute",
            Self::NewTask(_) => "NewTask",
            Self::Shared(_) => "Shared",
            Self::Workflows(_) => "Workflows",
            Self::Refresh => "Refresh",
            Self::Loaded(..) => "Loaded",
            Self::ToggleValues(_) => "ToggleValues",
        })
    }
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::ChatScopeChecked(request, result, selection) => {
            return chat::scope_checked(app, request, result, selection);
        }
        Event::ChatPicker(event) => return chat_picker::update(app, event),
        Event::CronSchedules(event) => return cron_schedules::update(app, event),
        Event::HistoryLabelLoaded(request, name) => chat::apply_history_label(app, request, name),
        Event::SelectPage(page) => return select_page(app, page),
        Event::Assistants(event) => return assistants::update(app, event),
        Event::Board(event) => return board::update(app, event),
        Event::Tasks(event) => return tasks::update(app, event),
        Event::TaskRoute(phase, id) => return tasks::route(app, phase, id),
        Event::NewTask(employee) => {
            let page = tasks::route(app, tasks::Phase::All, None);
            let draft = tasks::update(app, tasks::CenterEvent::New(tasks::Trigger::Now, employee));
            return Task::batch([page, draft]);
        }
        Event::Shared(event) => return shared::update(app, event),
        Event::Workflows(event) => return workflows::update(app, event),
        Event::Open if !Screen::DigitalEmployees.visible() => return Task::none(),
        Event::Open => {
            if !app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == TAB_ID) {
                app.navigation_tabs.open_tabs.push(AppTab {
                    id: TAB_ID.to_owned(),
                    title: crate::app::i18n::I18n::new(app.general_settings.desktop_locale)
                        .__("数字员工")
                        .to_owned(),
                    screen: Screen::DigitalEmployees,
                    project_path: None,
                });
            }
            app.navigation_tabs.active_tab_id = Some(TAB_ID.to_owned());
            app.navigation_tabs.screen = Screen::DigitalEmployees;
            return refresh_visible(app);
        }
        Event::Refresh => return refresh(app),
        Event::Loaded(generation, result) => {
            let state = &mut app.digital_employees;
            if state.generation == generation && state.loading {
                state.loading = false;
                match result {
                    Ok(summary) => state.summary = Some(summary),
                    Err(error) => {
                        state.summary = None;
                        state.error = Some(error);
                    }
                }
            }
        }
        Event::ToggleValues(metric) => {
            let show = &mut app.digital_employees.trend_values[metric as usize];
            *show = !*show;
        }
    }
    Task::none()
}

pub(crate) fn account_changed(app: &mut App) -> Task<Message> {
    let generation = app.digital_employees.generation.wrapping_add(1);
    let chat_scope_request = app.digital_employees.chat_scope_request.wrapping_add(1);
    let chat_request_floor = app.digital_employees.chat_request_floor;
    let page = app.digital_employees.page;
    let board = board::account_reset(&app.digital_employees);
    let assistants = app.digital_employees.assistants.account_reset();
    let shared = app.digital_employees.shared.reset_account();
    let workflows = app.digital_employees.workflows.account_reset();
    let tasks = app.digital_employees.tasks.reset_account();
    let cron_schedules = app.digital_employees.cron_schedules.reset_account();
    app.digital_employees =
        State { generation, chat_scope_request, chat_request_floor, page, board, tasks, assistants, shared, workflows, cron_schedules, ..State::default() };
    let scope = chat::check_scope(app, None);
    let employee_schedules = if crate::app::components::system_settings_cron::visible(app)
        && app.cron_settings.active_tab == desktop_settings_cron::state::CronSettingsTab::Employee
    {
        cron_schedules::refresh(app)
    } else {
        Task::none()
    };
    if crate::app::resource_tabs::apps::content_screen(app) == Screen::DigitalEmployees
        || app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == TAB_ID)
    {
        return Task::batch([scope, employee_schedules, refresh_visible(app)]);
    }
    Task::batch([scope, employee_schedules])
}

fn select_page(app: &mut App, page: Page) -> Task<Message> {
    let state = &mut app.digital_employees;
    if state.page == page {
        return Task::none();
    }
    state.page = page;
    let load = match page {
        Page::Workbench if state.summary.is_none() => refresh(app),
        Page::Board if state.board.snapshot.is_none() => board::refresh(app),
        Page::Tasks => tasks::enter(app),
        Page::Assistants => assistants::refresh(app),
        Page::Shared => Task::batch([
            if state.shared.directory.is_none() { shared::refresh(app) } else { Task::none() },
            tasks::load_departments(app),
        ]),
        Page::Workflows => Task::batch([
            if state.workflows.items.is_none() { workflows::refresh(app) } else { Task::none() },
            tasks::load_departments(app),
        ]),
        _ => Task::none(),
    };
    Task::batch([board::scroll_to_top(), load])
}

pub(crate) fn activate_page(app: &mut App, page: Page) -> Task<Message> {
    app.digital_employees.page = page;
    refresh_visible(app)
}

fn refresh_visible(app: &mut App) -> Task<Message> {
    match app.digital_employees.page {
        Page::Workbench => refresh(app),
        Page::Board => board::refresh(app),
        Page::Tasks => tasks::enter(app),
        Page::Assistants => assistants::refresh(app),
        Page::Shared => Task::batch([shared::refresh(app), tasks::load_departments(app)]),
        Page::Workflows => Task::batch([workflows::refresh(app), tasks::load_departments(app)]),
    }
}

fn refresh(app: &mut App) -> Task<Message> {
    let state = &mut app.digital_employees;
    if state.loading {
        return Task::none();
    }
    let Some(account) = app.account.active_account() else {
        return Task::none();
    };
    let credential = account.skill_hub_credential();
    state.generation = state.generation.wrapping_add(1);
    state.loading = true;
    state.error = None;
    let generation = state.generation;
    Task::perform(
        async move { api::load(credential.expose()).await.map(Box::new) },
        move |result| Message::DigitalEmployees(Box::new(Event::Loaded(generation, result))),
    )
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct LocalizedOption<T> {
    pub value: T,
    label: String,
}

impl<T: std::fmt::Display> LocalizedOption<T> {
    pub fn new(value: T, i18n: desktop_i18n::I18n) -> Self {
        let label = i18n.__(&value.to_string()).to_owned();
        Self { value, label }
    }
}
impl<T: std::fmt::Display> std::fmt::Display for LocalizedOption<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub(crate) fn refresh_titles(app: &mut App) {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    for tab in &mut app.navigation_tabs.open_tabs {
        if tab.id == TAB_ID {
            tab.title = i18n.__("数字员工").to_owned();
        }
    }
}
