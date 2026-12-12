use super::{StatusRole, TaskStatusDefinition, DEFAULT_TASK_WORKFLOW_ID, TaskWorkflowDefinition};
use crate::models::TaskStatus;

mod content_publishing;
use content_publishing::CONTENT_PUBLISHING_WORKFLOW;
mod marketing_campaign;
use marketing_campaign::MARKETING_CAMPAIGN_WORKFLOW;
mod customer_support;
use customer_support::CUSTOMER_SUPPORT_WORKFLOW;
mod recruiting;
use recruiting::RECRUITING_WORKFLOW;

const DEV_LIFECYCLE_STATUSES: &[TaskStatusDefinition] = &[
    TaskStatusDefinition {
        status: TaskStatus::Pool,
        role: StatusRole::Backlog,
        key: "pool",
        label: "任务池",
        is_terminal: false,
        auto_execution_candidate: true,
        occupies_execution_slot: false,
        is_scheduling_backlog: true,
        next: Some(TaskStatus::Pending),
    },
    TaskStatusDefinition {
        status: TaskStatus::Pending,
        role: StatusRole::Queued,
        key: "pending",
        label: "待执行",
        is_terminal: false,
        auto_execution_candidate: true,
        occupies_execution_slot: false,
        is_scheduling_backlog: true,
        next: Some(TaskStatus::Running),
    },
    TaskStatusDefinition {
        status: TaskStatus::Running,
        role: StatusRole::Executing,
        key: "running",
        label: "执行中",
        is_terminal: false,
        auto_execution_candidate: true,
        occupies_execution_slot: true,
        is_scheduling_backlog: false,
        next: Some(TaskStatus::CodeComplete),
    },
    TaskStatusDefinition {
        status: TaskStatus::Failed,
        role: StatusRole::Failed,
        key: "failed",
        label: "执行失败",
        is_terminal: false,
        auto_execution_candidate: true,
        occupies_execution_slot: false,
        is_scheduling_backlog: false,
        next: Some(TaskStatus::Pending),
    },
    TaskStatusDefinition {
        status: TaskStatus::Paused,
        role: StatusRole::Paused,
        key: "paused",
        label: "暂停中",
        is_terminal: true,
        auto_execution_candidate: false,
        occupies_execution_slot: false,
        is_scheduling_backlog: false,
        next: None,
    },
    TaskStatusDefinition {
        status: TaskStatus::CodeComplete,
        role: StatusRole::ReviewReady,
        key: "code_complete",
        label: "代码完成",
        is_terminal: false,
        auto_execution_candidate: true,
        occupies_execution_slot: false,
        is_scheduling_backlog: false,
        next: Some(TaskStatus::PrSubmitted),
    },
    TaskStatusDefinition {
        status: TaskStatus::PrSubmitted,
        role: StatusRole::Merging,
        key: "pr_submitted",
        label: "合并代码",
        is_terminal: false,
        auto_execution_candidate: true,
        occupies_execution_slot: false,
        is_scheduling_backlog: false,
        next: Some(TaskStatus::Completed),
    },
    TaskStatusDefinition {
        status: TaskStatus::Completed,
        role: StatusRole::Done,
        key: "completed",
        label: "任务完成",
        is_terminal: false,
        auto_execution_candidate: false,
        occupies_execution_slot: false,
        is_scheduling_backlog: false,
        next: Some(TaskStatus::Archived),
    },
    TaskStatusDefinition {
        status: TaskStatus::Archived,
        role: StatusRole::Archived,
        key: "archived",
        label: "任务归档",
        is_terminal: true,
        auto_execution_candidate: false,
        occupies_execution_slot: false,
        is_scheduling_backlog: false,
        next: None,
    },
];

pub(super) const DEV_LIFECYCLE_WORKFLOW: TaskWorkflowDefinition = TaskWorkflowDefinition {
    id: "dev_lifecycle",
    label: "开发生命周期",
    statuses: DEV_LIFECYCLE_STATUSES,
};

const GENERIC_TASK_STATUSES: &[TaskStatusDefinition] = &[
    DEV_LIFECYCLE_STATUSES[0],
    DEV_LIFECYCLE_STATUSES[1],
    TaskStatusDefinition { next: Some(TaskStatus::Completed), ..DEV_LIFECYCLE_STATUSES[2] },
    DEV_LIFECYCLE_STATUSES[3],
    DEV_LIFECYCLE_STATUSES[4],
    TaskStatusDefinition { is_terminal: true, next: None, ..DEV_LIFECYCLE_STATUSES[7] },
    DEV_LIFECYCLE_STATUSES[8],
];
const GENERIC_TASK_WORKFLOW: TaskWorkflowDefinition = TaskWorkflowDefinition {
    id: DEFAULT_TASK_WORKFLOW_ID,
    label: "通用任务",
    statuses: GENERIC_TASK_STATUSES,
};

const BUILTIN_TASK_WORKFLOWS: &[&TaskWorkflowDefinition] = &[
    &GENERIC_TASK_WORKFLOW,
    &DEV_LIFECYCLE_WORKFLOW,
    &CONTENT_PUBLISHING_WORKFLOW,
    &MARKETING_CAMPAIGN_WORKFLOW,
    &CUSTOMER_SUPPORT_WORKFLOW,
    &RECRUITING_WORKFLOW,
];

pub fn default_task_workflow() -> &'static TaskWorkflowDefinition {
    &GENERIC_TASK_WORKFLOW
}

pub fn builtin_task_workflows() -> &'static [&'static TaskWorkflowDefinition] {
    BUILTIN_TASK_WORKFLOWS
}

pub fn default_task_workflow_statuses() -> &'static [TaskStatusDefinition] {
    DEV_LIFECYCLE_STATUSES
}
