//! 聊天工作流执行（task-plan-run）领域模块。
//!
//! 提供 `tasks.json` 解析、批次调度，以及规划/子会话执行器。
//! Gateway SSE 路由不在本模块内（见 gateway handlers）。

mod control;
mod goal;
mod model;
mod prompts;
mod runner;
mod schedule;
#[cfg(not(target_arch = "wasm32"))]
mod scheduled;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use scheduled::collect_scheduled_plan;
mod session_bind;

pub(crate) use control::global_plan_run_control_registry;
pub use model::{PlanTaskEntry, PlanTasksDocument, load_tasks_json, parse_tasks_json};
pub use prompts::{
    build_execution_prompt, build_goal_planning_prompt, build_planning_prompt, plan_dir_abs,
    plan_dir_name, sanitize_task_plan_id_part,
};
pub use runner::{
    GatewaySessionRunner, SessionRunRequest, SessionRunner, run_task_plan,
    run_task_plan_with_cancellation,
};
pub use schedule::build_batch_stages;

// schedule tests live in task-plan-runner.

#[cfg(test)]
#[path = "runner_tests.rs"]
mod runner_tests;

#[cfg(test)]
#[path = "prompts_tests.rs"]
mod prompts_tests;


// model tests live in task-plan-runner.

#[cfg(test)]
#[path = "goal_tests.rs"]
mod goal_tests;

pub use goal::{
    GoalTaskFilesState, build_goal_continuation_prompt, goal_turn_session_id,
    inspect_goal_task_files,
};
