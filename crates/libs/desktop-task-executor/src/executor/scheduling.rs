//! 任务执行器的 scheduling.rs 子模块。

use std::collections::HashMap;
use desktop_task_model::{TaskStatus, models};
use desktop_task_store as store;


#[derive(Debug, Clone)]
pub enum ExecutorEvent {
    TaskStarted { task_id: String },
    TaskProgress { task_id: String, message: String },
    TaskCompleted { task_id: String },
    TaskFailed { task_id: String, error: String },
    StatusChanged { task_id: String, from: TaskStatus, to: TaskStatus },
}

pub fn get_next_tasks_for_execution(
    project_path: &str,
    max_count: u32,
    exclude_ids: &[String],
) -> Vec<(String, u32, u32)> {
    let tasks_by_status = store::load_tasks_by_status(project_path);
    select_next_tasks(&tasks_by_status, max_count, exclude_ids)
}

fn select_next_tasks(
    tasks_by_status: &HashMap<TaskStatus, Vec<models::Task>>,
    max_count: u32,
    exclude_ids: &[String],
) -> Vec<(String, u32, u32)> {
    let mut candidates: Vec<(String, u32, u32)> = Vec::new();

    if let Some(pending_tasks) = tasks_by_status.get(&TaskStatus::Pending) {
        for task in pending_tasks {
            if !exclude_ids.contains(&task.id) {
                candidates.push((task.id.clone(), task.priority, task.order));
            }
        }
    }

    candidates.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
    candidates.truncate(max_count as usize);
    candidates
}

pub fn simulate_task_execution_step(
    _project_path: &str,
    _task_id: &str,
    current_status: TaskStatus,
) -> Option<TaskStatus> {
    desktop_task_model::TaskStateMachine::default_lifecycle()
        .next_for_intent(current_status, desktop_task_model::TaskTransitionIntent::Simulation)
}

pub fn count_running_tasks(tasks_by_status: &HashMap<TaskStatus, Vec<models::Task>>) -> usize {
    let workflow = desktop_task_model::default_task_workflow();
    tasks_by_status
        .iter()
        .filter(|(status, _)| workflow.role_occupies_execution_slot(**status))
        .map(|(_, tasks)| tasks.len())
        .sum()
}

pub fn get_pool_and_pending_count(
    tasks_by_status: &HashMap<TaskStatus, Vec<models::Task>>,
) -> usize {
    let workflow = desktop_task_model::default_task_workflow();
    tasks_by_status
        .iter()
        .filter(|(status, _)| workflow.role_is_scheduling_backlog(**status))
        .map(|(_, tasks)| tasks.len())
        .sum()
}

pub fn get_total_task_count(tasks_by_status: &HashMap<TaskStatus, Vec<models::Task>>) -> usize {
    tasks_by_status.values().map(std::vec::Vec::len).sum()
}

#[cfg(test)]
#[path = "scheduling_tests.rs"]
mod scheduling_tests;
