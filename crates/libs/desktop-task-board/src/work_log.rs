use crate::detail::time_tracking::Draft;
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeDelta};
use iced::widget::text_editor;
use vw_api_agent_scheduler::{AgentSchedulerTaskDetailChange, AgentSchedulerTaskWorkLog};

pub const SEARCH_INPUT_ID: &str = "work-log-task-search";
pub const DURATION_INPUT_ID: &str = "work-log-duration";

#[derive(Debug, Clone)]
pub enum Event {
    Toggle,
    Close,
    ShiftWeek(i32),
    ThisWeek,
    Reload,
    Add { date: NaiveDate, task_id: Option<String> },
    Edit { task_id: String, log_id: String },
    RequestDelete { task_id: String, log_id: String },
    ConfirmDelete,
    CancelDelete,
    SearchTask(String),
    SelectTask(String),
    ClearTask,
    Duration(String),
    Description(text_editor::Action),
    Save,
    CloseEditor,
    Loaded { request: u64, result: Result<Week, String> },
    Saved { request: u64, result: Result<(), String> },
    Deleted { request: u64, result: Result<(), String> },
}

pub struct State {
    pub project: String,
    pub week_start: NaiveDate,
    pub data: Option<Week>,
    pub loading: bool,
    pub error: Option<String>,
    pub editor: Option<Editor>,
    pub deletion: Option<Deletion>,
    pub load_request: u64,
    pub write_request: Option<u64>,
}

impl State {
    pub fn new(project: String) -> Self {
        Self {
            project,
            week_start: current_week(),
            data: None,
            loading: false,
            error: None,
            editor: None,
            deletion: None,
            load_request: 0,
            write_request: None,
        }
    }

    pub fn has_dialog(&self) -> bool {
        self.editor.is_some() || self.deletion.is_some()
    }

    pub fn manageable_entry(&self, task_id: &str, log_id: &str) -> Option<&Entry> {
        if self.loading {
            return None;
        }
        self.data.as_ref()?.entries.iter().find(|entry| {
            entry.task_id == task_id && entry.log.id == log_id && entry.log.can_manage
        })
    }
}

#[derive(Debug, Clone)]
pub struct Week {
    pub entries: Vec<Entry>,
    pub months: Vec<MonthTotal>,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub task_id: String,
    pub task_title: String,
    pub archived: bool,
    pub date: NaiveDate,
    pub log: AgentSchedulerTaskWorkLog,
}

#[derive(Debug, Clone)]
pub struct MonthTotal {
    pub month: NaiveDate,
    pub seconds: u64,
}

pub struct Editor {
    pub date: NaiveDate,
    pub task_id: Option<String>,
    pub task_title: Option<String>,
    pub query: String,
    pub draft: Draft,
    pub editing: bool,
    pub pending: bool,
    pub error: Option<String>,
}

pub struct Deletion {
    pub task_id: String,
    pub task_title: String,
    log_id: String,
    revision: u32,
    pub date: Option<NaiveDate>,
    pub seconds: u64,
    pub pending: bool,
    pub error: Option<String>,
}

impl Deletion {
    pub fn new(task_id: String, task_title: String, log: &AgentSchedulerTaskWorkLog) -> Self {
        Self {
            task_id,
            task_title,
            log_id: log.id.clone(),
            revision: log.revision,
            date: DateTime::from_timestamp_millis(log.started_at_ms.0)
                .map(|date| date.with_timezone(&Local).date_naive()),
            seconds: log.spent_seconds(),
            pending: false,
            error: None,
        }
    }

    pub fn change(&self) -> AgentSchedulerTaskDetailChange {
        AgentSchedulerTaskDetailChange::DeleteWorkLog {
            id: self.log_id.clone(),
            expected_revision: self.revision,
        }
    }
}

pub fn current_week() -> NaiveDate {
    let today = Local::now().date_naive();
    today - TimeDelta::days(today.weekday().num_days_from_monday().into())
}
