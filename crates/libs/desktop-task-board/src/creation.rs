use std::collections::HashMap;

use chrono::NaiveDate;
use desktop_task_model::{Task, TaskBoardSettings, TaskStatus};
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerCreateTaskRequest, AgentSchedulerTaskBoardStatusResponse,
    AgentSchedulerTaskLabelDto, AgentSchedulerTaskModuleDto, AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyKind,
    AgentSchedulerTaskPropertyValue,
};

pub const INPUT_ID: &str = "task-create-property";

pub fn subtask_phase_choices(current: Option<u16>, highest_sibling: u16) -> impl Iterator<Item = u16> {
    1..=current.unwrap_or_default().max(highest_sibling).max(2).saturating_add(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Status,
    Priority,
    Assignee,
    Labels,
    Versions(desktop_task_model::TaskVersionField),
    ReleaseDefinition(desktop_task_model::TaskVersionField),
    Modules,
    Project,
    More,
    StartDate,
    DueDate,
    Parent,
    SubtaskPhase,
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

pub struct CommentSource {
    pub comment_id: String,
    pub parent_title: String,
    pub parent_description: String,
    pub author: String,
    pub body: String,
    pub links: Vec<String>,
    pub file_names: Vec<String>,
    pub expanded: bool,
}

#[derive(Default)]
pub struct State {
    pub editor: Option<Field>,
    pub input: String,
    pub calendar_month: Option<NaiveDate>,
    pub project_path: Option<String>,
    pub settings: Option<TaskBoardSettings>,
    pub status: Option<TaskStatus>,
    pub resolved: bool,
    pub archived: bool,
    pub parent_id: Option<String>,
    pub subtask_phase: Option<u16>,
    pub highest_child_phase: HashMap<String, u16>,
    pub creating_subtask: bool,
    pub comment_source: Option<CommentSource>,
    pub execution_settings_open: bool,
    pub child_ids: Vec<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub property_id: Option<String>,
    pub property_text: text_editor::Content,
    pub schedule: Option<ScheduleDraft>,
    pub candidate_tasks: Vec<Task>,
    pub candidates_loading: bool,
    pub candidates_error: Option<String>,
    pub release_status: vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus,
    pub releases: Vec<vw_api_agent_scheduler::AgentSchedulerTaskReleaseDto>,
    pub labels: Vec<AgentSchedulerTaskLabelDto>,
    pub modules: Vec<AgentSchedulerTaskModuleDto>,
    pub properties: Vec<AgentSchedulerTaskPropertyDto>,
    pub submitting: bool,
    pub error: Option<String>,
    pub project_request: u64,
    pub submit_request: u64,
    pub label_request: Option<u64>,
    pub module_request: Option<u64>,
    pub retry_request: Option<AgentSchedulerCreateTaskRequest>,
}

#[derive(Debug, Clone)]
pub enum Event {
    ToggleExecutionSettings,
    ToggleCommentSource,
    EditField(Option<Field>),
    Input(String),
    ShiftCalendar(i32),
    PickProject(String),
    PickStatus(TaskStatus),
    PickPriority(u32),
    SetTaskFlag(crate::work_views::TaskFlag, bool),
    PickAssignee(String),
    ToggleLabel(String),
    CreateLabel,
    ManageLabels,
    ToggleRelease(desktop_task_model::TaskVersionField, String),
    PickReleaseStatus(vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus),
    CreateRelease,
    ManageReleases,
    ToggleModule(String),
    CreateModule,
    ManageModules,
    SetDate(Field, Option<NaiveDate>),
    SetParent(Option<String>),
    PickSubtaskPhase(Option<u16>),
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
    ModuleCreated {
        generation: u64,
        name: String,
        result: Result<Vec<AgentSchedulerTaskModuleDto>, String>,
    },
    Submitted {
        generation: u64,
        result: Result<(), String>,
    },
}

#[cfg(test)]
#[path = "creation_phase_tests.rs"]
mod phase_tests;
