//! 实现任务执行器的命令调度、进程输出和辅助处理。

use std::sync::mpsc::Sender;

use super::models::Task;

use desktop_task_executor::executor::command_exec;

mod git;

use desktop_task_executor::executor::programs;
mod runner;
use desktop_task_executor::executor::scheduling;
mod worktree_admin;

pub use command_exec::{execute_task_command, execute_task_command_with_streaming};
pub use desktop_task_executor::executor::state::{
    TaskExecutorState, TaskLogStream, WorktreePoolSnapshot, WorktreeSlotSnapshot, WorktreeState,
};
pub use git::build_review_diff_context;
pub use programs::{ExecutorCommand, build_executor_command};
pub use runner::{
    execute_gateway_prompt_with_streaming,
    execute_task_async, execute_task_merge_async,
    execute_task_retry_async,
};
pub use scheduling::{
    ExecutorEvent, count_running_tasks, get_next_tasks_for_execution, get_pool_and_pending_count,
    get_total_task_count, simulate_task_execution_step,
};
pub use worktree_admin::{
    assign_task_execution_worktree, commit_merge_all_worktrees, commit_merge_all_worktrees_async,
    commit_merge_all_worktrees_async_with_logs, commit_merge_all_worktrees_with_logs,
    delete_all_managed_worktrees, delete_all_managed_worktrees_async,
    delete_all_managed_worktrees_async_with_logs, delete_all_managed_worktrees_with_logs,
    reset_all_managed_worktrees, reset_all_managed_worktrees_async,
    reset_all_managed_worktrees_async_with_logs, reset_all_managed_worktrees_with_logs,
};
