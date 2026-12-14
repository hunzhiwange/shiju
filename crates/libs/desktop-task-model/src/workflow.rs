#[path = "workflow/registry.rs"]
pub(crate) mod registry;

mod builtin;
#[cfg(test)]
use builtin::DEV_LIFECYCLE_WORKFLOW;
pub use builtin::{builtin_task_workflows, default_task_workflow, default_task_workflow_statuses};

use std::collections::HashSet;

use crate::models::TaskStatus;
pub use registry::TaskWorkflowRegistry;
pub use registry::{
    OwnedStatusDefinition, OwnedStatusTransition, OwnedTaskWorkflow, StatusOutcome, TaskWorkflow,
    all_task_workflows, is_builtin_task_workflow_id, lifecycle_dto_from_task_workflow,
    task_workflow_by_id, update_runtime_task_lifecycle_cache,
};
#[cfg(any(test, feature = "test-support"))]
pub use registry::{
    register_runtime_task_workflow, replace_runtime_task_lifecycle_workflows_for_tests,
    reset_runtime_task_lifecycle_cache, runtime_task_lifecycle_cache_test_lock,
};
pub use vw_api_task::{
    TaskPoolWorkflowSnapshotDto, TaskPoolWorkflowStepDto, TaskPoolWorkflowStepHandoffDto,
};
pub const DEFAULT_TASK_WORKFLOW_ID: &str = "generic_task";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusRole {
    Backlog,
    Queued,
    Planning,
    Executing,
    Failed,
    Paused,
    ReviewReady,
    Review,
    Merging,
    Done,
    Archived,
    Custom,
}

impl StatusRole {
    pub fn progress_category(self) -> vw_api_task_lifecycle::TaskLifecycleStatusCategoryDto {
        use vw_api_task_lifecycle::TaskLifecycleStatusCategoryDto as Category;

        match self {
            Self::Backlog | Self::Queued => Category::Unstarted,
            Self::Done => Category::Done,
            Self::Archived => Category::Closed,
            _ => Category::Started,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskStatusDefinition {
    pub status: TaskStatus,
    pub role: StatusRole,
    pub key: &'static str,
    pub label: &'static str,
    pub is_terminal: bool,
    pub auto_execution_candidate: bool,
    pub occupies_execution_slot: bool,
    pub is_scheduling_backlog: bool,
    pub next: Option<TaskStatus>,
}

#[derive(Debug, Clone, Copy)]
pub struct TaskWorkflowDefinition {
    pub id: &'static str,
    pub label: &'static str,
    pub statuses: &'static [TaskStatusDefinition],
}

impl TaskWorkflowDefinition {
    pub fn status_definition(&self, status: TaskStatus) -> Option<&TaskStatusDefinition> {
        self.statuses.iter().find(|definition| definition.status == status)
    }

    pub fn next_status(&self, status: TaskStatus) -> Option<TaskStatus> {
        self.status_definition(status).and_then(|definition| definition.next)
    }

    pub fn status_role(&self, status: TaskStatus) -> Option<StatusRole> {
        self.status_definition(status).map(|definition| definition.role)
    }

    pub fn occupies_execution_slot(&self, status: TaskStatus) -> bool {
        self.status_definition(status).is_some_and(|definition| definition.occupies_execution_slot)
    }

    pub fn is_scheduling_backlog(&self, status: TaskStatus) -> bool {
        self.status_definition(status).is_some_and(|definition| definition.is_scheduling_backlog)
    }

    pub fn role_occupies_execution_slot(&self, status: TaskStatus) -> bool {
        matches!(self.status_role(status), Some(StatusRole::Executing | StatusRole::Planning))
    }

    pub fn role_is_scheduling_backlog(&self, status: TaskStatus) -> bool {
        matches!(
            self.status_role(status),
            Some(StatusRole::Backlog | StatusRole::Queued | StatusRole::Planning)
        )
    }

    pub fn role_is_retry_candidate(&self, status: TaskStatus) -> bool {
        matches!(self.status_role(status), Some(StatusRole::Failed))
    }

    pub fn role_is_timeout_monitored(&self, status: TaskStatus) -> bool {
        matches!(self.status_role(status), Some(StatusRole::Executing))
    }
}

pub fn task_workflow_snapshot_for_gateway(workflow: &TaskWorkflow) -> TaskPoolWorkflowSnapshotDto {
    registry::lifecycle_dto_from_task_workflow(workflow.clone(), false).into()
}

pub fn task_workflow_from_snapshot(snapshot: &TaskPoolWorkflowSnapshotDto) -> Option<TaskWorkflow> {
    snapshot.validate_for_schedule().ok()?;
    registry::task_workflow_from_lifecycle_dto(&vw_api_task_lifecycle::TaskLifecycleWorkflowDto {
        id: snapshot.id.clone(),
        label: snapshot.label.clone(),
        built_in: false,
        statuses: snapshot.statuses.clone(),
        initial_status_key: snapshot.initial_status_key.clone(),
        steps: snapshot.steps.clone(),
    })
    .ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskTransitionIntent {
    ManualMove,
    AutoPromote,
    StartExecution,
    ExecutionSucceeded,
    ExecutionFailed,
    EnterMerge,
    MergeSucceeded,
    MergeFailed,
    Archive,
    Simulation,
}

impl TaskTransitionIntent {
    fn outcome(self) -> Option<StatusOutcome> {
        match self {
            Self::ManualMove => None,
            Self::ExecutionFailed | Self::MergeFailed => Some(StatusOutcome::failed()),
            Self::AutoPromote
            | Self::StartExecution
            | Self::ExecutionSucceeded
            | Self::EnterMerge
            | Self::MergeSucceeded
            | Self::Archive
            | Self::Simulation => Some(StatusOutcome::succeed()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskStatusTransition {
    pub from: TaskStatus,
    pub to: TaskStatus,
    pub intent: TaskTransitionIntent,
}

const DEV_LIFECYCLE_TRANSITIONS: &[TaskStatusTransition] = &[
    TaskStatusTransition {
        from: TaskStatus::Pool,
        to: TaskStatus::Pending,
        intent: TaskTransitionIntent::AutoPromote,
    },
    TaskStatusTransition {
        from: TaskStatus::Pending,
        to: TaskStatus::Running,
        intent: TaskTransitionIntent::StartExecution,
    },
    TaskStatusTransition {
        from: TaskStatus::Failed,
        to: TaskStatus::Running,
        intent: TaskTransitionIntent::StartExecution,
    },
    TaskStatusTransition {
        from: TaskStatus::Running,
        to: TaskStatus::Completed,
        intent: TaskTransitionIntent::ExecutionSucceeded,
    },
    TaskStatusTransition {
        from: TaskStatus::Running,
        to: TaskStatus::CodeComplete,
        intent: TaskTransitionIntent::ExecutionSucceeded,
    },
    TaskStatusTransition {
        from: TaskStatus::Running,
        to: TaskStatus::Failed,
        intent: TaskTransitionIntent::ExecutionFailed,
    },
    TaskStatusTransition {
        from: TaskStatus::CodeComplete,
        to: TaskStatus::PrSubmitted,
        intent: TaskTransitionIntent::EnterMerge,
    },
    TaskStatusTransition {
        from: TaskStatus::PrSubmitted,
        to: TaskStatus::Completed,
        intent: TaskTransitionIntent::MergeSucceeded,
    },
    TaskStatusTransition {
        from: TaskStatus::PrSubmitted,
        to: TaskStatus::Failed,
        intent: TaskTransitionIntent::MergeFailed,
    },
    TaskStatusTransition {
        from: TaskStatus::Completed,
        to: TaskStatus::Archived,
        intent: TaskTransitionIntent::Archive,
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTransitionError {
    pub workflow_id: String,
    pub from: TaskStatus,
    pub to: TaskStatus,
    pub intent: TaskTransitionIntent,
}

impl std::fmt::Display for TaskTransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "工作流 {} 拒绝转移: {:?} -> {:?} (意图 {:?})",
            self.workflow_id, self.from, self.to, self.intent
        )
    }
}

impl std::error::Error for TaskTransitionError {}

#[derive(Debug, Clone)]
pub struct TaskStateMachine {
    workflow: TaskWorkflow,
}

impl TaskStateMachine {
    pub fn new(workflow: impl Into<TaskWorkflow>) -> Self {
        Self { workflow: workflow.into() }
    }

    pub fn default_lifecycle() -> Self {
        Self::new(default_task_workflow())
    }

    pub fn workflow(&self) -> &TaskWorkflow {
        &self.workflow
    }

    pub fn can_transition(
        &self,
        from: TaskStatus,
        to: TaskStatus,
        intent: TaskTransitionIntent,
    ) -> bool {
        match intent {
            TaskTransitionIntent::ManualMove => {
                self.workflow.status_definition(from).is_some()
                    && self.workflow.status_definition(to).is_some()
            }
            TaskTransitionIntent::Simulation => self.workflow.next_status(from) == Some(to),
            _ if self.workflow.id() == "dev_lifecycle" => {
                DEV_LIFECYCLE_TRANSITIONS.iter().any(|edge| {
                    edge.from == from
                        && self.workflow.next_enabled_status(edge.to) == Some(to)
                        && edge.intent == intent
                })
            }
            _ => {
                intent
                    .outcome()
                    .and_then(|outcome| self.workflow.next_status_for_outcome(from, outcome))
                    == Some(to)
            }
        }
    }

    pub fn validate_transition(
        &self,
        from: TaskStatus,
        to: TaskStatus,
        intent: TaskTransitionIntent,
    ) -> Result<(), TaskTransitionError> {
        if self.can_transition(from, to, intent) {
            Ok(())
        } else {
            Err(TaskTransitionError { workflow_id: self.workflow.id.clone(), from, to, intent })
        }
    }

    pub fn next_for_intent(
        &self,
        from: TaskStatus,
        intent: TaskTransitionIntent,
    ) -> Option<TaskStatus> {
        match intent {
            TaskTransitionIntent::ManualMove => None,
            TaskTransitionIntent::Simulation => self.workflow.next_status(from),
            _ if self.workflow.id() == "dev_lifecycle" => DEV_LIFECYCLE_TRANSITIONS
                .iter()
                .find(|edge| edge.from == from && edge.intent == intent)
                .and_then(|edge| self.workflow.next_enabled_status(edge.to)),
            _ => intent
                .outcome()
                .and_then(|outcome| self.workflow.next_status_for_outcome(from, outcome)),
        }
    }

    pub fn is_known_transition(&self, from: TaskStatus, to: TaskStatus) -> bool {
        if from == to {
            return false;
        }
        let mut visited = HashSet::new();
        let mut stack = vec![from];
        while let Some(current) = stack.pop() {
            if !visited.insert(current) {
                continue;
            }
            for transition in self.workflow.status_transitions(current) {
                let Some(target) = self.workflow.next_enabled_status(transition.target) else {
                    continue;
                };
                if target == to {
                    return true;
                }
                stack.push(target);
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "workflow/registry_tests.rs"]
mod registry_tests;

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod workflow_tests;
