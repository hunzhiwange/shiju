use serde::{Deserialize, Serialize};
use vw_api_transport::{ProjectId, TaskId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPoolStatus {
    Pool,
    Pending,
    Planning,
    Running,
    Failed,
    Paused,
    #[serde(alias = "code_review")]
    CodeComplete,
    PrSubmitted,
    Completed,
    Archived,
}

impl TaskPoolStatus {
    pub fn status_key(self) -> &'static str {
        match self {
            TaskPoolStatus::Pool => "pool",
            TaskPoolStatus::Pending => "pending",
            TaskPoolStatus::Planning => "planning",
            TaskPoolStatus::Running => "running",
            TaskPoolStatus::Failed => "failed",
            TaskPoolStatus::Paused => "paused",
            TaskPoolStatus::CodeComplete => "code_complete",
            TaskPoolStatus::PrSubmitted => "pr_submitted",
            TaskPoolStatus::Completed => "completed",
            TaskPoolStatus::Archived => "archived",
        }
    }

    pub fn from_status_key(value: &str) -> Option<Self> {
        match value {
            "pool" => Some(TaskPoolStatus::Pool),
            "pending" => Some(TaskPoolStatus::Pending),
            "planning" => Some(TaskPoolStatus::Planning),
            "running" => Some(TaskPoolStatus::Running),
            "failed" => Some(TaskPoolStatus::Failed),
            "paused" => Some(TaskPoolStatus::Paused),
            "code_complete" | "code_review" => Some(TaskPoolStatus::CodeComplete),
            "pr_submitted" => Some(TaskPoolStatus::PrSubmitted),
            "completed" => Some(TaskPoolStatus::Completed),
            "archived" => Some(TaskPoolStatus::Archived),
            _ => None,
        }
    }

    pub fn canonical_status_key<'a>(key: &'a str, workflow_id: Option<&str>) -> &'a str {
        if key == "code_review" && workflow_id.is_none_or(|id| id == "dev_lifecycle") {
            "code_complete"
        } else {
            key
        }
    }
}

pub use vw_api_task_lifecycle::{
    TaskLifecycleStatusCategoryDto as TaskPoolWorkflowStatusCategoryDto,
    TaskLifecycleStatusDto as TaskPoolWorkflowStatusDto,
    TaskLifecycleStepDto as TaskPoolWorkflowStepDto,
    TaskLifecycleStepHandoffDto as TaskPoolWorkflowStepHandoffDto,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPoolWorkflowSnapshotDto {
    pub id: String,
    pub label: String,
    pub statuses: Vec<TaskPoolWorkflowStatusDto>,
    pub initial_status_key: String,
    pub steps: Vec<TaskPoolWorkflowStepDto>,
}

impl TaskPoolWorkflowSnapshotDto {
    pub fn validate_for_schedule(&self) -> Result<(), String> {
        vw_api_task_lifecycle::step_workflow::StepWorkflow {
            id: self.id.clone(),
            label: self.label.clone(),
            initial_status_key: self.initial_status_key.clone(),
            steps: self.steps.clone(),
        }
        .validate(&self.statuses)
    }

    pub fn handoff(&self, status_key: &str) -> Option<&TaskPoolWorkflowStepHandoffDto> {
        self.steps.iter().find(|step| step.status_key == status_key).map(|step| &step.handoff)
    }

    pub fn completion_status_key(&self, status_key: &str) -> Option<&str> {
        let index = self.steps.iter().position(|step| step.status_key == status_key)?;
        let TaskPoolWorkflowStepHandoffDto::Agent { completion_status_key, .. } =
            &self.steps[index].handoff
        else {
            return None;
        };
        completion_status_key
            .as_deref()
            .or_else(|| self.steps.get(index + 1).map(|step| step.status_key.as_str()))
    }
}

impl From<vw_api_task_lifecycle::TaskLifecycleWorkflowDto> for TaskPoolWorkflowSnapshotDto {
    fn from(workflow: vw_api_task_lifecycle::TaskLifecycleWorkflowDto) -> Self {
        Self {
            id: workflow.id,
            label: workflow.label,
            statuses: workflow.statuses,
            initial_status_key: workflow.initial_status_key,
            steps: workflow.steps,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPoolWorktreeSlotStateDto {
    Idle,
    Busy,
    Tainted,
    Recycling,
    Dead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeSlotDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub id: String,
    pub path: String,
    pub branch: String,
    pub state: TaskPoolWorktreeSlotStateDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leased_task_id: Option<TaskId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taint_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeMergeLockDto {
    pub target_branch: String,
    pub task_id: TaskId,
    #[serde(default)]
    pub age_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeSnapshotRequest {
    pub project_id: ProjectId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeSnapshotResponse {
    pub project_id: ProjectId,
    pub repo_root: String,
    pub pool_root: String,
    pub base_branch: String,
    #[serde(default)]
    pub idle_count: u32,
    #[serde(default)]
    pub busy_count: u32,
    #[serde(default)]
    pub tainted_count: u32,
    #[serde(default)]
    pub recycling_count: u32,
    #[serde(default)]
    pub dead_count: u32,
    #[serde(default)]
    pub merge_target_locks: Vec<TaskPoolWorktreeMergeLockDto>,
    #[serde(default)]
    pub slots: Vec<TaskPoolWorktreeSlotDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeMaintenanceRequest {
    pub project_id: ProjectId,
    pub desired_capacity: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeMaintenanceResponse {
    #[serde(default)]
    pub idle_count: u32,
    #[serde(default)]
    pub target_idle_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<TaskPoolWorktreeSnapshotResponse>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeAcquireRequest {
    pub project_id: ProjectId,
    pub task_id: TaskId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeAcquireResponse {
    #[serde(default)]
    pub leased: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<TaskPoolWorktreeSlotDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeReleaseRequest {
    pub project_id: ProjectId,
    pub task_id: TaskId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeReleaseResponse {
    pub released: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeRecycleRequest {
    pub project_id: ProjectId,
    pub task_id: TaskId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taint_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeRecycleResponse {
    pub recycled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeSlotRecycleRequest {
    pub project_id: ProjectId,
    pub slot_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeSlotRecycleResponse {
    pub recycled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeMergeLockRequest {
    pub project_id: ProjectId,
    pub task_id: TaskId,
    pub target_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeMergeLockResponse {
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder_task_id: Option<TaskId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeMergeUnlockRequest {
    pub project_id: ProjectId,
    pub task_id: TaskId,
    pub target_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPoolWorktreeMergeUnlockResponse {
    pub released: bool,
}
