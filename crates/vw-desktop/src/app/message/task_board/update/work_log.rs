use super::{
    close_task_detail, detail_mutation_pending, next_agent_scheduler_status_generation,
    resolve_task_board_scheduler_scope,
};
use crate::app::message::TaskBoardMessage;
use crate::app::state::ToastKind;
use crate::app::{App, Message, Screen};
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, TimeDelta, TimeZone};
use desktop_task_board::board::task_title;
use desktop_task_board::detail::time_tracking::{Draft, Editor as DetailEditor, Input};
use desktop_task_board::work_log::{
    DURATION_INPUT_ID, Deletion, Editor, Entry, Event, MonthTotal, SEARCH_INPUT_ID, State, Week,
    current_week,
};
use iced::Task;
use iced::widget::operation::focus;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskDetailChange as Change, AgentSchedulerWorkLogsQuery,
    AgentSchedulerWorkLogsResponse,
};
use vw_api_transport::TimestampMs;

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    if matches!(event, Event::Close)
        || matches!(event, Event::Toggle) && app.task_board.work_log.is_some()
    {
        app.task_board.work_log = None;
        return Task::none();
    }
    if matches!(event, Event::Toggle) {
        return open(app);
    }

    let board = &mut app.task_board;
    let Some(state) = board.work_log.as_mut().filter(|state| {
        app.navigation_tabs.project_path.as_deref() == Some(state.project.as_str())
    }) else {
        return Task::none();
    };

    match event {
        Event::ShiftWeek(step) if !state.has_dialog() && matches!(step, -1 | 1) => {
            if let Some(week) = state.week_start.checked_add_signed(TimeDelta::weeks(step.into()))
                && week.year() >= 1
                && week.checked_add_days(Days::new(7)).is_some_and(|end| end.year() <= 9999)
            {
                state.week_start = week;
                state.data = None;
                return load(state);
            }
        }
        Event::ThisWeek if !state.has_dialog() => {
            let week = current_week();
            if state.week_start != week {
                state.week_start = week;
                state.data = None;
                return load(state);
            }
        }
        Event::Reload if !state.has_dialog() => return load(state),
        Event::Loaded { request, result } if request == state.load_request => {
            state.loading = false;
            match result {
                Ok(data) => state.data = Some(data),
                Err(error) => state.error = Some(error),
            }
        }
        Event::Add { date, task_id }
            if !state.has_dialog() && (0..7).contains(&(date - state.week_start).num_days()) =>
        {
            let selected = task_id.and_then(|id| {
                board
                    .task_board_tasks
                    .iter()
                    .find(|task| task.id == id && !task.archived && !task.deleted)
            });
            let id = match ordered_id::ascending(ordered_id::Prefix::Message, None) {
                Ok(id) => id,
                Err(error) => return app.show_error_toast(error.to_string()),
            };
            let now = Local::now();
            let start = if date == now.date_naive() {
                Some(now)
            } else {
                first_local_time(date).filter(|start| start.date_naive() == date)
            };
            let Some(start) = start else {
                return app.show_localized_toast(
                    ToastKind::Error,
                    "此日期在当前时区不可用。",
                    vec![],
                );
            };
            let mut draft = DetailEditor::new_log(id).draft;
            draft.input(Input::Start, start.to_rfc3339());
            state.editor = Some(Editor {
                date,
                task_id: selected.map(|task| task.id.clone()),
                task_title: selected.map(task_title),
                query: String::new(),
                draft,
                editing: false,
                pending: false,
                error: None,
            });
            return focus(if selected.is_some() { DURATION_INPUT_ID } else { SEARCH_INPUT_ID });
        }
        Event::Edit { task_id, log_id } if !state.has_dialog() => {
            if let Some(entry) = state.editable_entry(&task_id, &log_id) {
                state.editor = Some(Editor {
                    date: entry.date,
                    task_id: Some(task_id),
                    task_title: Some(entry.task_title.clone()),
                    query: String::new(),
                    draft: DetailEditor::edit_log(&entry.log).draft,
                    editing: true,
                    pending: false,
                    error: None,
                });
                return focus(DURATION_INPUT_ID);
            }
        }
        Event::RequestDelete { task_id, log_id } if !state.has_dialog() => {
            if let Some(entry) = state.editable_entry(&task_id, &log_id) {
                state.deletion = Some(Deletion {
                    task_id,
                    task_title: entry.task_title.clone(),
                    log_id,
                    revision: entry.log.revision,
                    date: entry.date,
                    seconds: entry.log.spent_seconds(),
                    pending: false,
                    error: None,
                });
            }
        }
        Event::ConfirmDelete => return delete(state),
        Event::CancelDelete => {
            if let Some(deletion) = state.deletion.as_ref().filter(|deletion| !deletion.pending) {
                let refresh = deletion.error.is_some();
                state.deletion = None;
                if refresh {
                    return load(state);
                }
            }
        }
        Event::Deleted { request, result } if state.write_request == Some(request) => {
            state.write_request = None;
            match result {
                Ok(()) => {
                    state.deletion = None;
                    state.data = None;
                    let refresh = load(state);
                    return Task::batch([
                        refresh,
                        app.show_localized_toast(ToastKind::Success, "工时记录已删除", vec![]),
                    ]);
                }
                Err(error) => {
                    if let Some(deletion) = &mut state.deletion {
                        deletion.pending = false;
                        deletion.error = Some(error);
                    }
                }
            }
        }
        Event::Saved { request, result } if state.write_request == Some(request) => {
            state.write_request = None;
            match result {
                Ok(()) => {
                    state.editor = None;
                    let refresh = load(state);
                    return Task::batch([
                        refresh,
                        app.show_localized_toast(ToastKind::Success, "工作日志已保存", vec![]),
                    ]);
                }
                Err(error) => {
                    if let Some(editor) = &mut state.editor {
                        editor.pending = false;
                        editor.error = Some(error);
                    }
                }
            }
        }
        event => {
            let Some(editor) = state.editor.as_mut().filter(|editor| !editor.pending) else {
                return Task::none();
            };
            match event {
                Event::CloseEditor => state.editor = None,
                Event::SearchTask(query) if !editor.editing && editor.task_id.is_none() => {
                    editor.query = query;
                }
                Event::SelectTask(id) if !editor.editing => {
                    if let Some(task) = board
                        .task_board_tasks
                        .iter()
                        .find(|task| task.id == id && !task.archived && !task.deleted)
                    {
                        editor.task_title = Some(task_title(task));
                        editor.task_id = Some(id);
                        editor.error = None;
                        return focus(DURATION_INPUT_ID);
                    }
                }
                Event::ClearTask if !editor.editing => {
                    editor.task_id = None;
                    editor.task_title = None;
                    editor.query.clear();
                    editor.error = None;
                    return focus(SEARCH_INPUT_ID);
                }
                Event::Duration(value) => {
                    editor.draft.input(Input::Spent, value);
                    editor.error = None;
                }
                Event::Description(action) => {
                    let is_edit = action.is_edit();
                    if let Draft::Log(draft) = &mut editor.draft {
                        draft.description.perform(action);
                        if is_edit {
                            editor.error = None;
                        }
                    }
                }
                Event::Save => return save(state),
                _ => {}
            }
        }
    }
    Task::none()
}

fn open(app: &mut App) -> Task<Message> {
    let board = &app.task_board;
    let detail_pending = if board.work_detail_inline {
        detail_mutation_pending(app)
    } else {
        board.detail.write_pending()
    };
    let Some(project) = app.navigation_tabs.project_path.clone().filter(|_| {
        app.navigation_tabs.screen == Screen::TaskBoard
            && !board.task_board_create_modal_open
            && !board.task_board_settings_modal_open
            && !detail_pending
    }) else {
        return Task::none();
    };
    let close_detail = close_task_detail(app);
    let board = &mut app.task_board;
    board.work_sidebar_opening_task = None;
    board.work_search = None;
    board.work_toolbar_menu = None;
    board.work_sidebar_menu = None;
    board.task_board_context_menu = None;
    board.task_board_drag_pending = None;
    board.task_board_dragging = None;
    let state = board.work_log.insert(State::new(project));
    Task::batch([close_detail, load(state)])
}

fn save(state: &mut State) -> Task<Message> {
    let Some(editor) = &mut state.editor else {
        return Task::none();
    };
    let Some(task_id) = editor.task_id.clone() else {
        return focus(SEARCH_INPUT_ID);
    };
    let change = match editor.draft.change() {
        Ok(change) => change,
        Err(error) => {
            editor.error = Some(error.to_owned());
            return Task::none();
        }
    };
    let request = next_agent_scheduler_status_generation();
    state.write_request = Some(request);
    editor.pending = true;
    editor.error = None;
    let project = state.project.clone();
    Task::perform(async move { apply_change(&project, &task_id, &change).await }, move |result| {
        message(Event::Saved { request, result })
    })
}

fn delete(state: &mut State) -> Task<Message> {
    let Some(deletion) = state.deletion.as_mut().filter(|deletion| !deletion.pending) else {
        return Task::none();
    };
    let request = next_agent_scheduler_status_generation();
    state.write_request = Some(request);
    deletion.pending = true;
    deletion.error = None;
    let project = state.project.clone();
    let task_id = deletion.task_id.clone();
    let change =
        Change::DeleteWorkLog { id: deletion.log_id.clone(), expected_revision: deletion.revision };
    Task::perform(async move { apply_change(&project, &task_id, &change).await }, move |result| {
        message(Event::Deleted { request, result })
    })
}

async fn apply_change(project: &str, task_id: &str, change: &Change) -> Result<(), String> {
    let scope = resolve_task_board_scheduler_scope(project).await?;
    let client = crate::app::config::gateway_client()?;
    gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_change_task_detail(&scope, task_id, change)
        .await
        .map(|_| ())
}

fn load(state: &mut State) -> Task<Message> {
    let request = next_agent_scheduler_status_generation();
    state.load_request = request;
    state.error = None;
    let Some(range) = WeekRange::new(state.week_start) else {
        state.loading = false;
        state.error = Some("无法读取工时记录".into());
        return Task::none();
    };
    state.loading = true;
    let project = state.project.clone();
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&project).await?;
            let client = crate::app::config::gateway_client()?;
            let response =
                gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                    .agent_scheduler_work_logs(&scope, &range.query)
                    .await?;
            Ok(range.week(response))
        },
        move |result| message(Event::Loaded { request, result }),
    )
}

struct WeekRange {
    query: AgentSchedulerWorkLogsQuery,
    first_month: NaiveDate,
    second_month: Option<NaiveDate>,
}

impl WeekRange {
    fn new(start: NaiveDate) -> Option<Self> {
        let sunday = start.checked_add_days(Days::new(6))?;
        let first_month = start.with_day(1)?;
        let last_month = sunday.with_day(1)?;
        let second_month = (last_month != first_month).then_some(last_month);
        let summary_end = last_month.checked_add_months(Months::new(1))?;
        Some(Self {
            query: AgentSchedulerWorkLogsQuery {
                start_ms: local_day_start(start)?,
                end_ms: local_day_start(sunday.succ_opt()?)?,
                summary_start_ms: local_day_start(first_month)?,
                summary_end_ms: local_day_start(summary_end)?,
                summary_split_ms: match second_month {
                    Some(month) => Some(local_day_start(month)?),
                    None => None,
                },
            },
            first_month,
            second_month,
        })
    }

    fn week(self, response: AgentSchedulerWorkLogsResponse) -> Week {
        let entries = response
            .entries
            .into_iter()
            .filter_map(|entry| {
                let date = DateTime::from_timestamp_millis(entry.log.started_at_ms.0)?
                    .with_timezone(&Local)
                    .date_naive();
                Some(Entry {
                    task_id: entry.task_id,
                    task_title: entry.task_title,
                    archived: entry.archived,
                    date,
                    log: entry.log,
                })
            })
            .collect();
        let mut months =
            vec![MonthTotal { month: self.first_month, seconds: response.summary_seconds }];
        if let Some(month) = self.second_month {
            months.push(MonthTotal { month, seconds: response.summary_after_split_seconds });
        }
        Week { entries, months }
    }
}

fn local_day_start(date: NaiveDate) -> Option<TimestampMs> {
    first_local_time(date).map(|time| TimestampMs(time.timestamp_millis()))
}

fn first_local_time(date: NaiveDate) -> Option<DateTime<Local>> {
    let midnight = date.and_hms_opt(0, 0, 0)?;
    // Some time zones skip midnight during an offset change.
    (0..=1440).find_map(|minutes| {
        let time = midnight.checked_add_signed(TimeDelta::minutes(minutes))?;
        Local.from_local_datetime(&time).earliest()
    })
}

fn message(event: Event) -> Message {
    TaskBoardMessage::WorkLog(event).into()
}
