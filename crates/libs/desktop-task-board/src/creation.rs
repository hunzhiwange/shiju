use chrono::NaiveDate;
use desktop_task_model::{Task, TaskBoardSettings, TaskStatus};
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerCreateTaskRequest, AgentSchedulerTaskBoardStatusResponse,
    AgentSchedulerTaskLabelDto, AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyKind,
    AgentSchedulerTaskPropertyValue,
};

pub const INPUT_ID: &str = "task-create-property";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Status,
    Priority,
    Assignee,
    Labels,
    Project,
    More,
    StartDate,
    DueDate,
    Parent,
    Children,
    Properties,
    Custom,
    PropertyDefinition,
    Schedule,
}

#[derive(Default)]
pub struct ScheduleDraft {
    pub date: Option<String>,
    pub time: String,
}

#[derive(Default)]
pub struct State {
    pub editor: Option<Field>,
    pub input: String,
    pub calendar_month: Option<NaiveDate>,
    pub project_path: Option<String>,
    pub settings: Option<TaskBoardSettings>,
    pub status: Option<TaskStatus>,
    pub parent_id: Option<String>,
    pub child_ids: Vec<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub property_id: Option<String>,
    pub property_text: text_editor::Content,
    pub schedule: Option<ScheduleDraft>,
    pub candidate_tasks: Vec<Task>,
    pub candidates_loading: bool,
    pub candidates_error: Option<String>,
    pub labels: Vec<AgentSchedulerTaskLabelDto>,
    pub properties: Vec<AgentSchedulerTaskPropertyDto>,
    pub submitting: bool,
    pub error: Option<String>,
    pub project_request: u64,
    pub submit_request: u64,
    pub label_request: Option<u64>,
    pub retry_request: Option<AgentSchedulerCreateTaskRequest>,
}

#[derive(Debug, Clone)]
pub enum Event {
    EditField(Option<Field>),
    Input(String),
    ShiftCalendar(i32),
    PickProject(String),
    PickStatus(TaskStatus),
    PickPriority(u32),
    PickAssignee(String),
    ToggleLabel(String),
    CreateLabel,
    ManageLabels,
    SetDate(Field, Option<NaiveDate>),
    SetParent(Option<String>),
    ToggleChild(String),
    EditProperty(String),
    EditPropertyText(text_editor::Action),
    SetProperty(String, Option<AgentSchedulerTaskPropertyValue>),
    CreateProperty(AgentSchedulerTaskPropertyKind),
    ManageProperties,
    ToggleSchedule(bool),
    SetScheduleTime(String),
    ProjectLoaded {
        generation: u64,
        result: Result<Box<AgentSchedulerTaskBoardStatusResponse>, String>,
    },
    LabelCreated {
        generation: u64,
        name: String,
        result: Result<Vec<AgentSchedulerTaskLabelDto>, String>,
    },
    Submitted {
        generation: u64,
        result: Result<(), String>,
    },
}
