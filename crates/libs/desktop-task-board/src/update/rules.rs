//! 批量任务元数据的局部转换。
use desktop_task_model::{Task, TaskStatus};
use crate::helpers::execution::{truncate_for_ui, TASK_LOG_UI_MAX_DETAIL_CHARS};


pub fn set_bulk_priority(tasks: &mut [Task], priority: u32) {
    for task in tasks {
        let previous_priority = task.priority;
        task.priority = priority;
        task.add_localized_log(
            "批量设置优先级: %s -> %s",
            vec![(previous_priority).to_string().into(), (priority).to_string().into()],
        );
    }
}

pub fn drop_insert_index(tasks: &[Task], task_id: &str, to_status: desktop_task_model::TaskStatus, insert_index: Option<usize>) -> Option<usize> {
    let mut status_tasks: Vec<_> = tasks
        .iter()
        .filter(|t| t.status == to_status && t.id != task_id)
        .collect();
    status_tasks.sort_by(|a, b| {
        a.order.cmp(&b.order).then_with(|| a.created_at_ms.cmp(&b.created_at_ms))
    });
    let insert_at = insert_index.unwrap_or(status_tasks.len()).min(status_tasks.len());
    let drag_task = tasks.iter().find(|t| t.id == task_id)?;
    status_tasks.insert(insert_at, drag_task);

    Some(insert_at)
}

pub fn completed_task_ids(tasks: &[Task]) -> Vec<String> {
    tasks.iter().filter(|task| !task.deleted && !task.archived && task.status == desktop_task_model::TaskStatus::Completed)
        .map(|task| task.id.clone()).collect()
}
pub fn prepare_manual_merge_queue(tasks: &mut [Task]) -> Vec<String> {
    tasks.sort_by_key(|task| (task.priority, task.order));
    for task in tasks.iter_mut() {
        task.add_localized_log("手动批量合并已入队", vec![]);
    }
    tasks.iter().map(|task| task.id.clone()).collect()
}

pub fn log_worktree_maintenance_failure(tasks: &mut [Task], error: &str) -> bool {
    let mut changed = false;
    for task in tasks {
        if task.status == TaskStatus::Pending
            || task.status == TaskStatus::Running
            || task.status == TaskStatus::CodeComplete
            || task.status == TaskStatus::PrSubmitted
        {
            task.add_localized_log(
                "后台 worktree 池维护失败: %s",
                vec![
                    (truncate_for_ui(error, TASK_LOG_UI_MAX_DETAIL_CHARS))
                        .to_string()
                        .into(),
                ],
            );
            changed = true;
        }
    }
    changed
}
