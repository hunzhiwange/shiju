use std::collections::{BTreeSet, HashMap, HashSet};

use desktop_task_model::Task;
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerSubtaskBatchResponse, AgentSchedulerSubtaskChange,
    AgentSchedulerTaskPropertyValue,
};

use crate::work_views::TaskFlag;

pub const DISPLAY_PREFS_KEY: &str = "task_detail_subtask_display";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Menu {
    Display,
    TaskType,
    Status,
    Priority,
    Assignee,
    RowAssignee(String),
    Flag(TaskFlag),
    Labels,
    Versions(desktop_task_model::TaskVersionField),
    Modules,
    DueDate,
    More,
    StartDate,
    StartCalendar,
    Parent,
    Properties,
    Property(String),
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    TaskType,
    Priority,
    Resolution,
    Archive,
    Labels,
    AffectedVersions,
    Releases,
    Modules,
    ChildProgress,
    DueDate,
    Assignee,
    Identifier,
    Custom(String),
}

impl Column {
    pub const BUILTIN: [(Self, &'static str); 12] = [
        (Self::TaskType, "任务类型"),
        (Self::Priority, "优先级"),
        (Self::Resolution, "解决结果"),
        (Self::Archive, "是否归档"),
        (Self::Labels, "标签"),
        (Self::AffectedVersions, "影响版本"),
        (Self::Releases, "发布"),
        (Self::Modules, "模块"),
        (Self::ChildProgress, "子任务进度"),
        (Self::DueDate, "截止日期"),
        (Self::Assignee, "负责人"),
        (Self::Identifier, "任务 ID"),
    ];
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DisplayPreferences {
    visible: BTreeSet<Column>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    task_type_hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    releases_hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    affected_versions_hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    resolution_hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    archive_hidden: bool,
    modules_hidden: bool,
}

impl Default for DisplayPreferences {
    fn default() -> Self {
        Self {
            visible: Column::BUILTIN
                .into_iter()
                .map(|(field, _)| field)
                .filter(|field| {
                    !matches!(
                        field,
                        Column::TaskType
                            | Column::Modules
                            | Column::AffectedVersions
                            | Column::Releases
                            | Column::Resolution
                            | Column::Archive
                    )
                })
                .collect(),
            task_type_hidden: false,
            releases_hidden: false,
            affected_versions_hidden: false,
            resolution_hidden: false,
            archive_hidden: false,
            modules_hidden: false,
        }
    }
}

impl DisplayPreferences {
    pub fn visible(&self, field: &Column) -> bool {
        match field {
            Column::TaskType => !self.task_type_hidden,
            Column::Resolution => !self.resolution_hidden,
            Column::Archive => !self.archive_hidden,
            Column::AffectedVersions => !self.affected_versions_hidden,
            Column::Releases => !self.releases_hidden,
            Column::Modules => !self.modules_hidden,
            _ => self.visible.contains(field),
        }
    }

    pub fn set_visible(&mut self, field: Column, visible: bool) -> bool {
        let hidden = match field {
            Column::TaskType => &mut self.task_type_hidden,
            Column::Resolution => &mut self.resolution_hidden,
            Column::Archive => &mut self.archive_hidden,
            Column::AffectedVersions => &mut self.affected_versions_hidden,
            Column::Releases => &mut self.releases_hidden,
            Column::Modules => &mut self.modules_hidden,
            _ if visible => return self.visible.insert(field),
            _ => return self.visible.remove(&field),
        };
        std::mem::replace(hidden, !visible) == visible
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    HoverSection(bool),
    HoverRow(String, bool),
    ToggleCollapsed,
    Toggle(String),
    ToggleAll,
    Clear,
    Show(Option<Menu>),
    PickReleaseStatus(vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus),
    Display(Column, bool),
    Input(String),
    ShiftCalendar(i32),
    EditText(text_editor::Action),
    PropertyDraft(Option<AgentSchedulerTaskPropertyValue>),
    SubmitProperty,
    AppendPropertyItem(String),
    Apply(AgentSchedulerSubtaskChange),
    Assign {
        task_id: String,
        assignee: String,
    },
    Finished {
        request: u64,
        assignee: Option<String>,
        release_change: Option<(desktop_task_model::TaskVersionField, String, bool)>,
        result: Result<AgentSchedulerSubtaskBatchResponse, String>,
    },
}

#[derive(Default)]
pub struct State {
    pub release_status: vw_api_agent_scheduler::AgentSchedulerTaskReleaseStatus,
    pub collapsed: bool,
    pub hovered: bool,
    pub hovered_row: Option<String>,
    pub selected: HashSet<String>,
    pub menu: Option<Menu>,
    pub property_draft: Option<Option<AgentSchedulerTaskPropertyValue>>,
}

pub fn archived_child_of(task: &Task, parent_id: &str, parents: &HashMap<String, String>) -> bool {
    task.archived
        && !task.deleted
        && parents.get(&task.id).is_some_and(|parent| parent == parent_id)
}

pub fn editable(task: &Task) -> bool {
    !task.archived && !task.deleted
}

pub fn shared<'a, T: PartialEq>(tasks: &[&'a Task], value: impl Fn(&'a Task) -> T) -> Option<T> {
    let (first, rest) = tasks.split_first()?;
    let first = value(first);
    rest.iter().all(|task| value(task) == first).then_some(first)
}
