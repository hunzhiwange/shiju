//! 从当前项目任务快照派生的只读工作视图，不参与存储和调度。
use chrono::{DateTime, Datelike, Days, Local, NaiveDate};
use desktop_task_model::{
    StatusRole, TASK_AGENT_MAIN, Task, TaskResolution, TaskStatus, TaskType, TaskVersionField, TaskWorkflow,
    normalize_task_acp_agent_input,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use vw_api_agent_scheduler::{
    AgentSchedulerProjectActivityCursor, AgentSchedulerProjectActivityEntry,
    AgentSchedulerProjectProgress, AgentSchedulerProjectProgressHistory,
};
use vw_api_project::{ProjectAccessResponse, ProjectVisibility, WorkProjectProperties};
use vw_api_transport::{ProjectScope, UserId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskBoardViewMode {
    #[default]
    Detailed,
    Kanban,
    List,
    Table,
    Swimlane,
    Gantt,
}

impl TaskBoardViewMode {
    pub fn supports_bulk_editing(self) -> bool {
        matches!(self, Self::Kanban | Self::List | Self::Table)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkProjectTab {
    #[default]
    Overview,
    Tasks,
    Activity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WorkProjectSidebarSection {
    Properties,
    Progress,
    Breakdown,
    Activity,
}

#[derive(Default)]
pub struct WorkProjectView {
    pub tab: WorkProjectTab,
    pub sidebar_open: bool,
    pub collapsed_sidebar_sections: BTreeSet<WorkProjectSidebarSection>,
    pub breakdown_by_label: bool,
    pub properties: WorkProjectPropertiesState,
    pub progress: WorkProjectProgressState,
    pub activity: WorkProjectActivityState,
}

#[derive(Default)]
pub struct WorkProjectActivityState {
    pub entries: Vec<AgentSchedulerProjectActivityEntry>,
    pub next_cursor: Option<AgentSchedulerProjectActivityCursor>,
    pub pending: Option<(u64, usize)>,
    pub retry_append: Option<bool>,
}

pub const WORK_PROJECT_ACTIVITY_PREVIEW_SIZE: usize = 5;

#[derive(Default)]
pub struct WorkProjectProgressState {
    pub revision: Option<u64>,
    pub pending: Option<u64>,
    pub history: Option<Result<AgentSchedulerProjectProgressHistory, ()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkProjectProperty {
    Status,
    Priority,
    Lead,
    StartDate,
    DueDate,
}

#[derive(Debug, Clone)]
pub struct WorkProjectPropertiesSnapshot {
    pub project_path: String,
    pub gateway_url: String,
    pub scope: ProjectScope,
    pub value: WorkProjectProperties,
    pub access: Option<ProjectAccessResponse>,
}

#[derive(Debug, Clone)]
pub struct WorkProjectMember {
    pub id: String,
    pub name: String,
}

#[derive(Default)]
pub struct WorkProjectPropertiesState {
    pub snapshot: Option<WorkProjectPropertiesSnapshot>,
    pub request: Option<u64>,
    pub member: Option<WorkProjectMember>,
    pub member_request: Option<u64>,
    pub editor: Option<WorkProjectProperty>,
    pub search: String,
    pub calendar_month: Option<NaiveDate>,
    pub access_editor: Option<WorkProjectAccessEditor>,
}

#[derive(Default)]
pub struct WorkProjectAccessEditor {
    pub visibility: ProjectVisibility,
    pub members: Vec<UserId>,
    pub input: String,
    pub request: Option<u64>,
    pub saving: bool,
    pub error: Option<&'static str>,
}

pub const WORK_PROJECT_ACCESS_MEMBER_INPUT_ID: &str = "work-project-access-member";

pub const WORK_PROJECT_LEAD_INPUT_ID: &str = "work-project-lead";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkToolbarMenu {
    Display,
    Actions,
    SidebarViews,
    CompactViews,
    ViewActions,
    Filter,
    AdvancedFilter,
    Projects,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkFilterField {
    TaskType,
    Status,
    AgentRunning,
    ReadState,
    Agent,
    Priority,
    Date,
    Scope(WorkScopeField),
    Label,
    AffectedVersion,
    Release,
    Module,
    Property(String),
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkFilterJoin {
    #[default]
    All,
    Any,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkFilterGroup {
    pub join: WorkFilterJoin,
    pub children: Vec<WorkFilterNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkFilterNode {
    Condition(WorkFilterCondition),
    Group(WorkFilterGroup),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkFilterCondition {
    pub field: WorkFilterField,
    pub excluded: bool,
    pub rule: WorkViewFilter,
}

impl WorkFilterGroup {
    fn has_status_filter(&self) -> bool {
        self.children.iter().any(|node| match node {
            WorkFilterNode::Condition(condition) => condition.rule.has_status_filter(),
            WorkFilterNode::Group(group) => group.has_status_filter(),
        })
    }

    pub fn condition_count(&self) -> usize {
        self.children.iter().map(|node| match node {
            WorkFilterNode::Condition(condition) => (condition.rule != WorkViewFilter::default()) as usize,
            WorkFilterNode::Group(group) => group.condition_count(),
        }).sum()
    }

    pub fn trim_empty(&mut self) {
        self.children.retain_mut(|node| match node {
            WorkFilterNode::Condition(condition) => condition.rule != WorkViewFilter::default(),
            WorkFilterNode::Group(group) => {
                group.trim_empty();
                !group.children.is_empty()
            }
        });
    }

    fn matches(&self, task: &Task, workflow: &TaskWorkflow, context: WorkFilterContext<'_>) -> Option<bool> {
        let mut result = None;
        for node in &self.children {
            let matched = match node {
                WorkFilterNode::Condition(condition) if condition.rule != WorkViewFilter::default() => {
                    Some(condition.rule.matches_fields(task, workflow, context) != condition.excluded)
                }
                WorkFilterNode::Condition(_) => None,
                WorkFilterNode::Group(group) => group.matches(task, workflow, context),
            };
            if let Some(matched) = matched {
                result = Some(matched);
                if matched == (self.join == WorkFilterJoin::Any) {
                    break;
                }
            }
        }
        result
    }
}

#[derive(Debug, Clone)]
pub struct WorkAdvancedFilterDraft {
    pub simple: WorkViewFilter,
    pub group: WorkFilterGroup,
    pub editing: Option<Vec<usize>>,
    pub menu: Option<Vec<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkScopeField {
    Resolution,
    Archive,
    Assignee,
    Creator,
    Relation,
    Project,
    ProjectStatus,
    DueDate,
}

impl WorkScopeField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Assignee => "负责人",
            Self::Creator => "创建者",
            Self::Relation => "与我的关系",
            Self::Project => "项目",
            Self::ProjectStatus => "项目状态",
            Self::DueDate => "截止日期",
            Self::Resolution => "解决结果",
            Self::Archive => "是否归档",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskFlag {
    Resolution,
    Archive,
}

impl TaskFlag {
    pub const ALL: [Self; 2] = [Self::Resolution, Self::Archive];

    pub fn scope(self) -> WorkScopeField {
        match self {
            Self::Resolution => WorkScopeField::Resolution,
            Self::Archive => WorkScopeField::Archive,
        }
    }

    pub fn value(self, task: &Task) -> TaskFlagValue {
        match self {
            Self::Resolution => TaskFlagValue::Resolution(task.resolution()),
            Self::Archive => TaskFlagValue::Archive(task.archived),
        }
    }

    pub fn options(self) -> &'static [TaskFlagValue] {
        use TaskFlagValue::{Archive, Resolution};
        match self {
            Self::Resolution => &[
                Resolution(TaskResolution::Resolved),
                Resolution(TaskResolution::Unresolved),
                Resolution(TaskResolution::ConvertedToRequirement),
                Resolution(TaskResolution::Duplicate),
                Resolution(TaskResolution::CannotReproduce),
                Resolution(TaskResolution::WontFix),
                Resolution(TaskResolution::NeedsDiscussion),
                Resolution(TaskResolution::DifficultToResolve),
                Resolution(TaskResolution::CannotResolve),
                Resolution(TaskResolution::PendingObservation),
                Resolution(TaskResolution::UnderObservation),
            ],
            Self::Archive => &[Archive(true), Archive(false)],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskFlagValue {
    Resolution(TaskResolution),
    Archive(bool),
}

impl TaskFlagValue {
    pub fn field(self) -> TaskFlag {
        match self {
            Self::Resolution(_) => TaskFlag::Resolution,
            Self::Archive(_) => TaskFlag::Archive,
        }
    }

    pub fn filter_key(self) -> &'static str {
        use TaskResolution::*;
        match self {
            Self::Resolution(Resolved) => "resolved",
            Self::Resolution(Unresolved) => "unresolved",
            Self::Resolution(ConvertedToRequirement) => "converted_to_requirement",
            Self::Resolution(Duplicate) => "duplicate",
            Self::Resolution(CannotReproduce) => "cannot_reproduce",
            Self::Resolution(WontFix) => "wont_fix",
            Self::Resolution(NeedsDiscussion) => "needs_discussion",
            Self::Resolution(DifficultToResolve) => "difficult_to_resolve",
            Self::Resolution(CannotResolve) => "cannot_resolve",
            Self::Resolution(PendingObservation) => "pending_observation",
            Self::Resolution(UnderObservation) => "under_observation",
            Self::Archive(true) => "archived",
            Self::Archive(false) => "unarchived",
        }
    }

    pub fn label(self) -> &'static str {
        use TaskResolution::*;
        match self {
            Self::Resolution(Resolved) => "已解决",
            Self::Resolution(Unresolved) => "未解决",
            Self::Resolution(ConvertedToRequirement) => "转为需求",
            Self::Resolution(Duplicate) => "重复提交",
            Self::Resolution(CannotReproduce) => "无法复现",
            Self::Resolution(WontFix) => "无需修复",
            Self::Resolution(NeedsDiscussion) => "需要讨论",
            Self::Resolution(DifficultToResolve) => "难以解决",
            Self::Resolution(CannotResolve) => "无法解决",
            Self::Resolution(PendingObservation) => "待观察",
            Self::Resolution(UnderObservation) => "观察中",
            Self::Archive(true) => "已归档",
            Self::Archive(false) => "未归档",
        }
    }
}

impl std::fmt::Display for TaskFlagValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

pub const WORK_RELATIONS: [(&str, &str); 4] = [
    ("assigned_to_me", "分配给我的"),
    ("created_by_me", "我创建的"),
    ("my_agent_running", "我的智能体在做"),
    ("subscribed", "我订阅的"),
];

pub const WORK_DUE_DATES: [(&str, &str); 5] = [
    ("overdue", "已逾期"),
    ("today", "今天截止"),
    ("this_week", "本周截止"),
    ("next_7_days", "7 天内截止"),
    ("none", "无截止日期"),
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkScopeSelection {
    pub values: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub excluded: bool,
}

#[derive(Clone, Copy, Default)]
pub struct WorkFilterContext<'a> {
    pub unread: bool,
    pub viewed_at_ms: Option<u64>,
    pub project_id: Option<&'a str>,
    pub project_progress: Option<AgentSchedulerProjectProgress>,
    pub viewer_id: Option<&'a str>,
    pub configured_agent: bool,
    pub subscribed: bool,
}

impl WorkFilterContext<'_> {
    fn assigned_to_me(self, task: &Task) -> bool {
        self.viewer_id.is_some_and(|viewer| viewer == task.assignee.trim())
    }

    fn created_by_me(self, task: &Task) -> bool {
        self.viewer_id.is_some_and(|viewer| Some(viewer) == task.created_by.as_deref())
    }
}

impl WorkScopeSelection {
    fn matches(
        &self,
        field: WorkScopeField,
        task: &Task,
        workflow: &TaskWorkflow,
        context: WorkFilterContext<'_>,
    ) -> bool {
        if self.values.is_empty() {
            return true;
        }
        let matched = match field {
            WorkScopeField::Resolution => self.values.contains(TaskFlag::Resolution.value(task).filter_key()),
            WorkScopeField::Archive => self.values.contains(TaskFlag::Archive.value(task).filter_key()),
            WorkScopeField::Assignee => self.values.contains(task.assignee.trim()),
            WorkScopeField::Creator => {
                task.created_by.as_deref().is_some_and(|creator| self.values.contains(creator))
            }
            WorkScopeField::Project => self.values.contains(context.project_id.unwrap_or("")),
            WorkScopeField::ProjectStatus => context.project_progress
                .is_some_and(|progress| self.values.contains(progress.key())),
            WorkScopeField::DueDate => self.matches_due_date(task, Local::now().date_naive()),
            WorkScopeField::Relation => self.values.iter().any(|relation| match relation.as_str() {
                "assigned_to_me" => context.assigned_to_me(task),
                "created_by_me" => context.created_by_me(task),
                "my_agent_running" => {
                    context.configured_agent
                        && workflow.status_role(task.status) == Some(StatusRole::Executing)
                }
                "subscribed" => context.subscribed,
                _ => false,
            }),
        };
        matched != self.excluded
    }

    fn matches_due_date(&self, task: &Task, today: NaiveDate) -> bool {
        let Some(due) = task.due_date.as_deref().and_then(|date| date.parse::<NaiveDate>().ok()) else {
            return self.values.contains("none");
        };
        let offset = due.signed_duration_since(today).num_days();
        let weekday = i64::from(today.weekday().num_days_from_monday());
        self.values.iter().any(|bucket| match bucket.as_str() {
            "overdue" => offset < 0,
            "today" => offset == 0,
            "this_week" => (-weekday..7 - weekday).contains(&offset),
            "next_7_days" => (0..7).contains(&offset),
            _ => false,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkPriorityLevel {
    None,
    Urgent,
    High,
    Medium,
    Low,
}

impl WorkPriorityLevel {
    pub const ALL: [Self; 5] = [Self::None, Self::Urgent, Self::High, Self::Medium, Self::Low];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "无优先级",
            Self::Urgent => "紧急",
            Self::High => "高",
            Self::Medium => "中",
            Self::Low => "低",
        }
    }

    pub fn for_priority(priority: u32) -> Self {
        match priority {
            // 999 是默认任务优先级，0 也表示无优先级。
            0 | 999 => Self::None,
            1..=100 => Self::Urgent,
            101..=250 => Self::High,
            251..=500 => Self::Medium,
            _ => Self::Low,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkDateField {
    #[default]
    Created,
    Updated,
}

impl WorkDateField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Created => "创建时间",
            Self::Updated => "更新时间",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkDateRange {
    Today,
    LastThreeDays,
    LastSevenDays,
    Custom { start: NaiveDate, end: NaiveDate },
}

impl WorkDateRange {
    pub const PRESETS: [Self; 3] = [Self::Today, Self::LastThreeDays, Self::LastSevenDays];

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "今天",
            Self::LastThreeDays => "最近 3 天",
            Self::LastSevenDays => "最近 7 天",
            Self::Custom { .. } => "自定义日期或范围",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkDateFilter {
    pub field: WorkDateField,
    pub range: WorkDateRange,
}

impl WorkDateFilter {
    fn matches(self, task: &Task) -> bool {
        let timestamp = match self.field {
            WorkDateField::Created => task.created_at_ms,
            WorkDateField::Updated => task.updated_at_ms,
        };
        self.range.contains_timestamp(timestamp)
    }
}

impl WorkDateRange {
    fn contains_timestamp(self, timestamp: u64) -> bool {
        let date = i64::try_from(timestamp)
            .ok()
            .and_then(DateTime::from_timestamp_millis)
            .map(|value| value.with_timezone(&Local).date_naive());
        let (start, end) = match self {
            WorkDateRange::Custom { start, end } => (start, end),
            range => {
                let today = Local::now().date_naive();
                let days_back = match range {
                    WorkDateRange::LastThreeDays => 2,
                    WorkDateRange::LastSevenDays => 6,
                    _ => 0,
                };
                (today - Days::new(days_back), today)
            }
        };
        date.is_some_and(|date| (start..=end).contains(&date))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WorkDateCalendar {
    pub month: NaiveDate,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
}

impl WorkFilterField {
    pub fn version_field(&self) -> Option<TaskVersionField> {
        match self {
            Self::AffectedVersion => Some(TaskVersionField::Affected),
            Self::Release => Some(TaskVersionField::Release),
            _ => None,
        }
    }

    pub fn has_search(&self) -> bool {
        matches!(
            self,
            Self::TaskType
                | Self::Status
                | Self::Agent
                | Self::Label
                | Self::AffectedVersion
                | Self::Release
                | Self::Module
                | Self::Scope(WorkScopeField::Assignee | WorkScopeField::Creator | WorkScopeField::Project)
        )
    }
}

pub const SIDEBAR_TASK_PAGE_SIZE: usize = 5;

pub struct SidebarProject {
    pub limit: usize,
    pub preview: Option<SidebarProjectPreview>,
}

impl Default for SidebarProject {
    fn default() -> Self {
        Self { limit: SIDEBAR_TASK_PAGE_SIZE, preview: None }
    }
}

pub enum SidebarProjectPreview {
    Loading(u64),
    Ready(Vec<SidebarProjectTask>),
    Failed,
}

#[derive(Debug, Clone)]
pub struct SidebarProjectTask {
    pub id: String,
    pub title: String,
    pub summary: Option<String>,
    pub task_type: TaskType,
    pub stage: SidebarTaskStage,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub unread: bool,
}

impl SidebarProjectTask {
    pub fn from_task(task: &Task, unread: bool, workflow: Option<&TaskWorkflow>) -> Self {
        let title = crate::board::task_title(task);
        let content = if task.prompt.trim().is_empty() { &task.description } else { &task.prompt };
        let summary = display_format::truncate(content.trim(), 180)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let summary = (!summary.is_empty() && summary != title).then_some(summary);
        Self {
            id: task.id.clone(),
            title,
            summary,
            task_type: task.task_type,
            stage: SidebarTaskStage::new(task.status, workflow),
            created_at_ms: task.created_at_ms,
            updated_at_ms: task.updated_at_ms,
            unread,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SidebarTaskStage {
    pub role: StatusRole,
    status: TaskStatus,
    label: String,
}

impl SidebarTaskStage {
    pub fn new(status: TaskStatus, workflow: Option<&TaskWorkflow>) -> Self {
        let definition = workflow.and_then(|workflow| workflow.status_definition(status));
        let role = definition.map(|definition| definition.role).unwrap_or_else(|| {
            desktop_task_model::default_task_workflow()
                .status_role(status)
                .unwrap_or(StatusRole::Custom)
        });
        let label = definition
            .map_or_else(|| status.label().to_owned(), |definition| definition.label.clone());
        Self { role, status, label }
    }

    pub fn label(&self, i18n: desktop_i18n::I18n) -> String {
        desktop_i18n::tasks::status_label(
            i18n,
            &self.label,
            matches!(self.status, TaskStatus::Custom(_)),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarWorkView {
    Builtin(BuiltinWorkView),
    Saved(String),
}

#[derive(Debug, Clone)]
pub struct WorkSidebarMenu {
    pub view: SidebarWorkView,
    pub task_id: Option<String>,
    pub position: iced::Point,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkSort {
    #[default]
    Created,
    Updated,
    Viewed,
    Resolved,
    Priority,
    Manual,
    TaskType,
    Status,
    StartDate,
    DueDate,
    Title,
    Property(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KanbanGrouping {
    #[default]
    Status,
    Assignee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KanbanCardField {
    Priority,
    Description,
    Assignee,
    StartDate,
    DueDate,
    Labels,
    Project,
    SubtaskProgress,
    PullRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneGrouping {
    Assignee,
    Agent,
    ParentTask,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableGrouping {
    #[default]
    None,
    Status,
    Assignee,
    Project,
    Property(String),
}

fn deserialize_table_grouping<'de, D>(deserializer: D) -> Result<TableGrouping, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StoredGrouping {
        Current(TableGrouping),
        Legacy(bool),
    }

    Ok(match StoredGrouping::deserialize(deserializer)? {
        StoredGrouping::Current(grouping) => grouping,
        StoredGrouping::Legacy(true) => TableGrouping::Status,
        StoredGrouping::Legacy(false) => TableGrouping::None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableColumn {
    Number,
    TaskType,
    Status,
    Priority,
    Assignee,
    Labels,
    Project,
    StartDate,
    DueDate,
    Resolution,
    Archive,
    Created,
    Updated,
    SubtaskProgress,
    PullRequest,
    Creator,
}

impl TableColumn {
    pub const ALL: [Self; 16] = [
        Self::Number,
        Self::TaskType,
        Self::Status,
        Self::Priority,
        Self::Assignee,
        Self::Labels,
        Self::Project,
        Self::StartDate,
        Self::DueDate,
        Self::Resolution,
        Self::Archive,
        Self::Created,
        Self::Updated,
        Self::SubtaskProgress,
        Self::PullRequest,
        Self::Creator,
    ];

    pub fn is_required(self) -> bool {
        self == Self::TaskType
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Number => "编号",
            Self::TaskType => "任务类型",
            Self::Status => "状态",
            Self::Priority => "优先级",
            Self::Assignee => WorkScopeField::Assignee.label(),
            Self::Labels => "标签",
            Self::Project => WorkScopeField::Project.label(),
            Self::StartDate => "开始日期",
            Self::DueDate => WorkScopeField::DueDate.label(),
            Self::Resolution => WorkScopeField::Resolution.label(),
            Self::Archive => WorkScopeField::Archive.label(),
            Self::Created => "创建时间",
            Self::Updated => "更新时间",
            Self::SubtaskProgress => "子任务进度",
            Self::PullRequest => "拉取请求",
            Self::Creator => "创建者",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkTableColumnsAnchor {
    Options,
    Header(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WorkDisplayGroup {
    Status(desktop_task_model::TaskStatus),
    Lane(LaneGrouping, String),
    Table(TableGrouping, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GanttZoom {
    Day,
    #[default]
    Week,
    Month,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkDisplay {
    pub sort: WorkSort,
    pub ascending: bool,
    #[serde(alias = "table_group_status", deserialize_with = "deserialize_table_grouping")]
    pub table_grouping: TableGrouping,
    pub table_hierarchy: bool,
    pub table_columns: Vec<TableColumn>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub table_property_ids: Vec<String>,
    pub lane_grouping: LaneGrouping,
    pub hide_empty_statuses: bool,
    pub kanban_grouping: KanbanGrouping,
    pub hidden_statuses: Vec<TaskStatus>,
    pub show_subtasks: bool,
    pub card_fields: Vec<KanbanCardField>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_property_ids: Vec<String>,
    pub gantt_zoom: GanttZoom,
    pub gantt_show_completed: bool,
}

impl WorkDisplay {
    pub fn shows_table_column(&self, column: TableColumn) -> bool {
        column.is_required() || self.table_columns.contains(&column)
    }

    pub fn has_status_columns(&self, mode: TaskBoardViewMode) -> bool {
        match mode {
            TaskBoardViewMode::Kanban => self.kanban_grouping == KanbanGrouping::Status,
            TaskBoardViewMode::List | TaskBoardViewMode::Swimlane => true,
            TaskBoardViewMode::Detailed | TaskBoardViewMode::Table | TaskBoardViewMode::Gantt => {
                false
            }
        }
    }
}

impl Default for WorkDisplay {
    fn default() -> Self {
        Self {
            sort: WorkSort::Created,
            ascending: false,
            table_grouping: TableGrouping::None,
            table_hierarchy: true,
            table_columns: vec![
                TableColumn::Number,
                TableColumn::Status,
                TableColumn::Priority,
                TableColumn::Assignee,
                TableColumn::DueDate,
                TableColumn::Labels,
                TableColumn::Resolution,
                TableColumn::Archive,
                TableColumn::Updated,
            ],
            table_property_ids: Vec::new(),
            lane_grouping: LaneGrouping::Assignee,
            hide_empty_statuses: false,
            kanban_grouping: KanbanGrouping::Status,
            hidden_statuses: Vec::new(),
            show_subtasks: true,
            card_fields: vec![
                KanbanCardField::Priority,
                KanbanCardField::Description,
                KanbanCardField::Labels,
            ],
            card_property_ids: Vec::new(),
            gantt_zoom: GanttZoom::Week,
            gantt_show_completed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "WorkDisplayProfilesWire")]
pub struct WorkDisplayProfiles {
    detailed: WorkDisplay,
    kanban: WorkDisplay,
    list: WorkDisplay,
    table: WorkDisplay,
    swimlane: WorkDisplay,
    gantt: WorkDisplay,
}

impl Default for WorkDisplayProfiles {
    fn default() -> Self {
        Self {
            detailed: WorkDisplay::default(),
            kanban: WorkDisplay::default(),
            list: WorkDisplay {
                card_fields: vec![
                    KanbanCardField::Priority,
                    KanbanCardField::Assignee,
                    KanbanCardField::DueDate,
                    KanbanCardField::Labels,
                ],
                ..WorkDisplay::default()
            },
            table: WorkDisplay::default(),
            swimlane: WorkDisplay::default(),
            gantt: WorkDisplay { sort: WorkSort::Updated, ..WorkDisplay::default() },
        }
    }
}

impl WorkDisplayProfiles {
    pub fn get(&self, mode: TaskBoardViewMode) -> &WorkDisplay {
        match mode {
            TaskBoardViewMode::Detailed => &self.detailed,
            TaskBoardViewMode::Kanban => &self.kanban,
            TaskBoardViewMode::List => &self.list,
            TaskBoardViewMode::Table => &self.table,
            TaskBoardViewMode::Swimlane => &self.swimlane,
            TaskBoardViewMode::Gantt => &self.gantt,
        }
    }

    pub fn get_mut(&mut self, mode: TaskBoardViewMode) -> &mut WorkDisplay {
        match mode {
            TaskBoardViewMode::Detailed => &mut self.detailed,
            TaskBoardViewMode::Kanban => &mut self.kanban,
            TaskBoardViewMode::List => &mut self.list,
            TaskBoardViewMode::Table => &mut self.table,
            TaskBoardViewMode::Swimlane => &mut self.swimlane,
            TaskBoardViewMode::Gantt => &mut self.gantt,
        }
    }

    pub fn from_shared(mut options: WorkDisplay) -> Self {
        let mut profiles = Self::default();
        // 保留旧的通用设置，只把特定布局的配置迁入对应布局。
        profiles.detailed.sort.clone_from(&options.sort);
        profiles.detailed.ascending = options.ascending;
        profiles.detailed.show_subtasks = options.show_subtasks;
        for profile in [&mut profiles.list, &mut profiles.table, &mut profiles.swimlane] {
            profile.sort.clone_from(&options.sort);
            profile.ascending = options.ascending;
            profile.hide_empty_statuses = options.hide_empty_statuses;
            profile.show_subtasks = options.show_subtasks;
        }
        std::mem::swap(&mut profiles.table.table_grouping, &mut options.table_grouping);
        std::mem::swap(&mut profiles.table.table_hierarchy, &mut options.table_hierarchy);
        std::mem::swap(&mut profiles.table.table_columns, &mut options.table_columns);
        std::mem::swap(&mut profiles.table.table_property_ids, &mut options.table_property_ids);
        profiles.swimlane.lane_grouping = options.lane_grouping;
        profiles.swimlane.card_fields.clone_from(&options.card_fields);
        profiles.swimlane.card_property_ids.clone_from(&options.card_property_ids);
        profiles.kanban = WorkDisplay {
            lane_grouping: LaneGrouping::Assignee,
            ..options
        };
        profiles
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct WorkDisplayProfilesWire {
    detailed: Option<WorkDisplay>,
    kanban: Option<WorkDisplay>,
    list: Option<WorkDisplay>,
    table: Option<WorkDisplay>,
    swimlane: Option<WorkDisplay>,
    gantt: Option<WorkDisplay>,
    // Older records flatten one WorkDisplay into the options object.
    #[serde(flatten)]
    shared: WorkDisplay,
}

impl From<WorkDisplayProfilesWire> for WorkDisplayProfiles {
    fn from(wire: WorkDisplayProfilesWire) -> Self {
        let mut profiles = Self::from_shared(wire.shared);
        for (mode, display) in [
            (TaskBoardViewMode::Detailed, wire.detailed),
            (TaskBoardViewMode::Kanban, wire.kanban),
            (TaskBoardViewMode::List, wire.list),
            (TaskBoardViewMode::Table, wire.table),
            (TaskBoardViewMode::Swimlane, wire.swimlane),
            (TaskBoardViewMode::Gantt, wire.gantt),
        ] {
            if let Some(display) = display {
                *profiles.get_mut(mode) = display;
            }
        }
        profiles
    }
}

pub fn task_matches_search(task: &Task, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let query = query.to_lowercase();
    [&task.id, &task.description, &task.prompt]
        .into_iter()
        .any(|value| value.to_lowercase().contains(&query))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinWorkView {
    MyTasks,
    AgentExecuting,
    Subscribed,
    AllTasks,
    MyOpenTasks,
    CreatedByMe,
    OpenTasks,
    DoneTasks,
    RecentlyViewed,
    RecentlyCreated,
    RecentlyResolved,
    RecentlyUpdated,
}

impl BuiltinWorkView {
    pub fn label(self) -> &'static str {
        match self {
            Self::MyTasks => "我的工作",
            Self::AgentExecuting => "运行中",
            Self::Subscribed => "已订阅",
            Self::AllTasks => "全部任务",
            Self::MyOpenTasks => "我的未完成任务",
            Self::CreatedByMe => "我创建的",
            Self::OpenTasks => "未完成任务",
            Self::DoneTasks => "已完成任务",
            Self::RecentlyViewed => "最近查看",
            Self::RecentlyCreated => "最近创建",
            Self::RecentlyResolved => "最近解决",
            Self::RecentlyUpdated => "最近更新",
        }
    }

    pub fn has_status_filter(self) -> bool {
        matches!(self, Self::MyOpenTasks | Self::OpenTasks | Self::DoneTasks)
    }

    pub fn default_sort(self) -> Option<WorkSort> {
        match self {
            Self::MyOpenTasks | Self::OpenTasks | Self::DoneTasks => Some(WorkSort::Updated),
            Self::CreatedByMe => Some(WorkSort::Created),
            view => view.recent_sort(),
        }
    }

    pub fn recent_sort(self) -> Option<WorkSort> {
        match self {
            Self::RecentlyViewed => Some(WorkSort::Viewed),
            Self::RecentlyCreated => Some(WorkSort::Created),
            Self::RecentlyResolved => Some(WorkSort::Resolved),
            Self::RecentlyUpdated => Some(WorkSort::Updated),
            _ => None,
        }
    }

    pub fn matches(
        self,
        task: &Task,
        workflow: &TaskWorkflow,
        personal_task_ids: &[String],
        context: WorkFilterContext<'_>,
    ) -> bool {
        !task.archived && self.matches_scope(task, workflow, personal_task_ids, context)
    }

    pub(crate) fn matches_scope(
        self,
        task: &Task,
        workflow: &TaskWorkflow,
        personal_task_ids: &[String],
        context: WorkFilterContext<'_>,
    ) -> bool {
        if task.deleted {
            return false;
        }
        let role = || workflow.status_role(task.status)
            .or_else(|| desktop_task_model::default_task_workflow().status_role(task.status));
        let open = || !matches!(role(), Some(StatusRole::Done | StatusRole::Archived));
        match self {
            Self::MyTasks => personal_task_ids.contains(&task.id),
            Self::AgentExecuting => {
                workflow.status_role(task.status) == Some(StatusRole::Executing)
            }
            Self::Subscribed => context.subscribed,
            Self::AllTasks => true,
            Self::MyOpenTasks => open() && context.assigned_to_me(task),
            Self::CreatedByMe => context.created_by_me(task),
            Self::OpenTasks => open(),
            Self::DoneTasks => role() == Some(StatusRole::Done),
            Self::RecentlyViewed | Self::RecentlyCreated | Self::RecentlyResolved
            | Self::RecentlyUpdated => self.recent_sort()
                .and_then(|sort| sort.event_timestamp(task, context.viewed_at_ms))
                .is_some_and(|at| WorkDateRange::LastSevenDays.contains_timestamp(at)),
        }
    }
}

impl WorkSort {
    pub fn event_timestamp(&self, task: &Task, viewed_at_ms: Option<u64>) -> Option<u64> {
        match self {
            Self::Created => Some(task.created_at_ms),
            Self::Updated if task.updated_at_ms != 0 => Some(task.updated_at_ms),
            Self::Updated => Some(task.created_at_ms),
            Self::Viewed => viewed_at_ms,
            Self::Resolved if task.resolution() == TaskResolution::Resolved => task.resolved_at_ms,
            _ => None,
        }
    }
}

/// 使用任务已有的配置标识；同名内置智能体与 ACP 执行器互不匹配。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExecutionAgent {
    Builtin { id: String },
    Acp { id: String },
}

impl ExecutionAgent {
    fn matches(&self, task: &Task) -> bool {
        let acp = task.acp_agent.as_deref().and_then(normalize_task_acp_agent_input);
        match self {
            Self::Builtin { id } => {
                acp.is_none()
                    && !id.is_empty()
                    && task.agent.as_deref().unwrap_or(TASK_AGENT_MAIN) == id
            }
            Self::Acp { id } => !id.is_empty() && acp.as_deref() == Some(id.as_str()),
        }
    }
}

/// 空选项列表表示不限制；同字段选项取并集，不同字段取交集。
/// 状态 key 不转换为默认状态：工作流移除 key 后，规则保留且无匹配。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkViewFilter {
    #[serde(
        default,
        alias = "task_type",
        deserialize_with = "deserialize_filter_task_types",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub task_types: Vec<TaskType>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub task_type_excluded: bool,
    #[serde(default)]
    pub status_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub status_excluded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_running: Option<bool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unread_only: bool,
    pub priority_min: Option<u32>,
    pub priority_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub priority_levels: Vec<WorkPriorityLevel>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub priority_excluded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<WorkDateFilter>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scopes: BTreeMap<WorkScopeField, WorkScopeSelection>,
    #[serde(default)]
    pub agents: Vec<ExecutionAgent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub label_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub labels_excluded: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_version_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub affected_versions_excluded: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub release_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub releases_excluded: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub modules_excluded: bool,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub properties: vw_api_agent_scheduler::AgentSchedulerTaskPropertyValues,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unset_properties: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advanced: Option<WorkFilterGroup>,
}

fn deserialize_filter_task_types<'de, D>(deserializer: D) -> Result<Vec<TaskType>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StoredTaskTypes {
        Multiple(Vec<TaskType>),
        Single(Option<TaskType>),
    }

    let mut types = match StoredTaskTypes::deserialize(deserializer)? {
        StoredTaskTypes::Multiple(types) => types,
        StoredTaskTypes::Single(kind) => kind.into_iter().collect(),
    };
    types.sort_unstable();
    types.dedup();
    Ok(types)
}

impl WorkViewFilter {
    pub fn has_status_filter(&self) -> bool {
        !self.status_keys.is_empty()
            || self.advanced.as_ref().is_some_and(WorkFilterGroup::has_status_filter)
    }

    pub fn matches(&self, task: &Task, workflow: &TaskWorkflow, context: WorkFilterContext<'_>) -> bool {
        (!task.archived || self.includes_archived()) && self.matches_fields(task, workflow, context)
    }

    fn matches_fields(&self, task: &Task, workflow: &TaskWorkflow, context: WorkFilterContext<'_>) -> bool {
        !task.deleted
            && (self.task_types.is_empty()
                || self.task_types.contains(&task.task_type) != self.task_type_excluded)
            && (self.status_keys.is_empty()
                || (workflow.status_definition(task.status)
                    .is_some_and(|definition| self.status_keys.contains(&definition.key))
                    != self.status_excluded))
            && self.agent_running.is_none_or(|running| {
                (workflow.status_role(task.status) == Some(StatusRole::Executing)) == running
            })
            && (!self.unread_only || context.unread)
            && self.priority_min.is_none_or(|min| task.priority >= min)
            && self.priority_max.is_none_or(|max| task.priority <= max)
            && (self.priority_levels.is_empty()
                || (self.priority_levels.contains(&WorkPriorityLevel::for_priority(task.priority))
                    != self.priority_excluded))
            && self.date.is_none_or(|date| date.matches(task))
            && self.scopes.iter().all(|(&field, selection)| {
                selection.matches(field, task, workflow, context)
            })
            && (self.agents.is_empty() || self.agents.iter().any(|agent| agent.matches(task)))
            && (self.label_ids.is_empty()
                || (self.label_ids.iter().any(|id| task.label_ids.contains(id)) != self.labels_excluded))
            && (self.affected_version_ids.is_empty()
                || (self.affected_version_ids.iter().any(|id| task.affected_version_ids.contains(id)) != self.affected_versions_excluded))
            && (self.release_ids.is_empty()
                || (self.release_ids.iter().any(|id| task.release_ids.contains(id)) != self.releases_excluded))
            && (self.module_ids.is_empty()
                || (self.module_ids.iter().any(|id| task.module_ids.contains(id)) != self.modules_excluded))
            && self.unset_properties.iter().all(|id| {
                self.properties.contains_key(id) || !task.properties.contains_key(id)
            })
            && self.properties.iter().all(|(id, expected)| {
                use vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue::{MultiMember, MultiSelect};
                match (task.properties.get(id), expected) {
                    (Some(MultiSelect(actual)), MultiSelect(expected))
                    | (Some(MultiMember(actual)), MultiMember(expected)) => {
                        expected.iter().any(|value| actual.contains(value))
                    }
                    (None, _) => self.unset_properties.contains(id),
                    (actual, expected) => actual == Some(expected),
                }
            })
            && self.advanced.as_ref().and_then(|group| group.matches(task, workflow, context)).unwrap_or(true)
    }

    pub fn includes_archived(&self) -> bool {
        fn has_archive_filter(group: &WorkFilterGroup) -> bool {
            group.children.iter().any(|node| match node {
                WorkFilterNode::Condition(condition) => condition.rule.includes_archived(),
                WorkFilterNode::Group(group) => has_archive_filter(group),
            })
        }

        self.scopes.get(&WorkScopeField::Archive).is_some_and(|selection| !selection.values.is_empty())
            || self.advanced.as_ref().is_some_and(has_archive_filter)
    }

    pub fn remove(&mut self, field: &WorkFilterField) {
        match field {
            WorkFilterField::TaskType => {
                self.task_types.clear();
                self.task_type_excluded = false;
            }
            WorkFilterField::Status => {
                self.status_keys.clear();
                self.status_excluded = false;
            }
            WorkFilterField::AgentRunning => self.agent_running = None,
            WorkFilterField::ReadState => self.unread_only = false,
            WorkFilterField::Agent => self.agents.clear(),
            WorkFilterField::Priority => {
                self.priority_min = None;
                self.priority_max = None;
                self.priority_levels.clear();
                self.priority_excluded = false;
            }
            WorkFilterField::Date => self.date = None,
            WorkFilterField::Scope(field) => {
                self.scopes.remove(field);
            }
            WorkFilterField::Label => {
                self.label_ids.clear();
                self.labels_excluded = false;
            }
            WorkFilterField::AffectedVersion => {
                self.affected_version_ids.clear();
                self.affected_versions_excluded = false;
            }
            WorkFilterField::Release => {
                self.release_ids.clear();
                self.releases_excluded = false;
            }
            WorkFilterField::Module => {
                self.module_ids.clear();
                self.modules_excluded = false;
            }
            WorkFilterField::Property(id) => {
                self.properties.remove(id);
                self.unset_properties.remove(id);
            }
            WorkFilterField::Advanced => self.advanced = None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorkView {
    pub id: String,
    pub name: String,
    pub filter: WorkViewFilter,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<BuiltinWorkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<SavedWorkDisplay>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWorkDisplay {
    pub mode: TaskBoardViewMode,
    pub options: WorkDisplayProfiles,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkDisplayPreferences {
    pub board: SavedWorkDisplay,
    pub project_tasks: SavedWorkDisplay,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub builtins: BTreeMap<BuiltinWorkView, SavedWorkDisplay>,
}

impl Default for WorkDisplayPreferences {
    fn default() -> Self {
        Self {
            board: SavedWorkDisplay {
                mode: TaskBoardViewMode::default(),
                options: WorkDisplayProfiles::from_shared(WorkDisplay {
                    hide_empty_statuses: true,
                    ..WorkDisplay::default()
                }),
            },
            project_tasks: SavedWorkDisplay::default(),
            builtins: BTreeMap::new(),
        }
    }
}

impl SavedWorkView {
    pub fn has_changes(
        &self,
        filter: &WorkViewFilter,
        mode: TaskBoardViewMode,
        options: &WorkDisplayProfiles,
    ) -> bool {
        &self.filter != filter
            || self.display.as_ref().is_none_or(|display| {
                display.mode != mode || &display.options != options
            })
    }

    pub fn matches(
        &self,
        task: &Task,
        workflow: &TaskWorkflow,
        personal_task_ids: &[String],
        context: WorkFilterContext<'_>,
    ) -> bool {
        self.filter.matches(task, workflow, context)
            && self.preset.is_none_or(|preset| {
                preset.matches_scope(task, workflow, personal_task_ids, context)
            })
    }
}
