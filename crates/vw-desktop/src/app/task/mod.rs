//! 桌面任务执行、模型、工作流与存储的兼容入口。
//! 执行中的任务可使用独立 Git 工作树，由工作树池负责创建、复用和清理。

#[path = "executor/mod.rs"]
pub mod executor;

pub mod models;

/// 任务状态工作流元数据与注册
///
/// 承载状态顺序、key、标签、终态与自动执行候选分类，并以注册式提供工作流定义。
pub mod workflow;

pub mod store;

pub use executor::{
    ExecutorCommand, ExecutorEvent, TaskExecutorState, TaskLogStream,
    WorktreePoolSnapshot, WorktreeSlotSnapshot, WorktreeState,
    assign_task_execution_worktree, build_executor_command, build_review_diff_context,
    commit_merge_all_worktrees, commit_merge_all_worktrees_async,
    commit_merge_all_worktrees_async_with_logs, commit_merge_all_worktrees_with_logs,
    count_running_tasks, delete_all_managed_worktrees, delete_all_managed_worktrees_async,
    delete_all_managed_worktrees_async_with_logs, delete_all_managed_worktrees_with_logs,
    execute_gateway_prompt_with_streaming, execute_task_async, execute_task_command,
    execute_task_command_with_streaming, execute_task_merge_async,
    execute_task_retry_async, get_next_tasks_for_execution,
    get_pool_and_pending_count, get_total_task_count, reset_all_managed_worktrees,
    reset_all_managed_worktrees_async, reset_all_managed_worktrees_async_with_logs,
    reset_all_managed_worktrees_with_logs, simulate_task_execution_step,
};

pub use models::{
    CLAUDE_DEFAULT_MODEL_ALIAS, CLAUDE_SUPPORTED_MODEL_ALIASES,
    TASK_AGENT_MAIN, TASK_MODEL_AUTO, Task, TaskBoardSettings, TaskDraft, TaskExecutorBackend,
    TaskIndex, TaskLogEntry, TaskStatus, claude_model_alias,
    legacy_executor_to_task_acp_agent, normalize_task_acp_agent_input, normalize_task_model_input,
};

pub use workflow::{
    DEFAULT_TASK_WORKFLOW_ID, OwnedStatusDefinition, OwnedStatusTransition, OwnedTaskWorkflow,
    StatusOutcome, StatusRole, TaskStateMachine, TaskStatusDefinition, TaskStatusTransition,
    TaskTransitionError, TaskTransitionIntent, TaskWorkflow, TaskWorkflowDefinition,
    all_task_workflows, default_task_workflow, default_task_workflow_statuses,
    is_builtin_task_workflow_id, task_workflow_by_id, update_runtime_task_lifecycle_cache,
};

pub use store::*;

#[cfg(test)]
mod tests;
