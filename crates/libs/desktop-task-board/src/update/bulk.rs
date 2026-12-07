//! 批量编辑的本地转换与持久化意图。
use crate::message::TaskBoardMessage;
use desktop_task_model::{Task, TaskStatus};
pub struct BulkState<'a> {
    pub task_board_bulk_active_status: &'a mut Option<TaskStatus>,
    pub task_board_bulk_priority_input: &'a mut String,
    pub task_board_context_menu: &'a mut Option<(String, f32, f32)>,
    pub task_board_draft: &'a mut desktop_task_model::TaskDraft,
    pub task_board_manual_merge_queue: &'a mut Vec<String>,
    pub task_board_selected_tasks: &'a mut std::collections::HashSet<String>,
    pub task_board_tasks: &'a mut Vec<Task>,
}
pub enum BulkEffect {
    None,
    Persist(Vec<Task>, &'static str),
    Archive(Vec<String>),
    Delete(Vec<String>),
    Move(Vec<String>, TaskStatus),
    Merge(Vec<Task>),
}
pub fn update_bulk(
    mut state: BulkState<'_>,
    message: TaskBoardMessage,
) -> Result<BulkEffect, TaskBoardMessage> {
    let effect = match message {
        TaskBoardMessage::ToggleBulkSelectionMode(status) => {
            *state.task_board_context_menu = None;
            let active = *state.task_board_bulk_active_status == Some(status);
            state.deactivate();
            if !active {
                *state.task_board_bulk_active_status = Some(status);
                state.reset_inputs();
            }
            BulkEffect::None
        }
        TaskBoardMessage::BulkSetPriorityInStatus(status) => {
            (*state.task_board_context_menu) = None;
            let mut tasks = crate::bulk::selected_tasks_for_status(
                state.task_board_tasks,
                state.task_board_selected_tasks,
                status,
            );
            if tasks.is_empty() {
                return Ok(BulkEffect::None);
            }

            let priority = crate::draft::parse_priority_or_default(
                &(*state.task_board_bulk_priority_input),
                999,
            );
            (*state.task_board_bulk_priority_input) = priority.to_string();

            crate::update::rules::set_bulk_priority(&mut tasks, priority);

            let task_ids = tasks.iter().map(|task| task.id.clone()).collect::<Vec<_>>();
            crate::bulk::clear_selected_task_ids(state.task_board_selected_tasks, &task_ids);

            BulkEffect::Persist(tasks, "批量设置优先级")
        }
        TaskBoardMessage::BulkArchiveTasksInStatus(status) => {
            (*state.task_board_context_menu) = None;
            let task_ids = crate::bulk::selected_task_ids_for_status(
                state.task_board_tasks,
                state.task_board_selected_tasks,
                status,
            );
            if task_ids.is_empty() {
                return Ok(BulkEffect::None);
            }
            crate::bulk::clear_selected_task_ids(state.task_board_selected_tasks, &task_ids);
            BulkEffect::Archive(task_ids)
        }
        TaskBoardMessage::BulkDeleteTasksInStatus(status) => {
            (*state.task_board_context_menu) = None;
            let task_ids = crate::bulk::selected_task_ids_for_status(
                state.task_board_tasks,
                state.task_board_selected_tasks,
                status,
            );
            if task_ids.is_empty() {
                return Ok(BulkEffect::None);
            }
            crate::bulk::clear_selected_task_ids(state.task_board_selected_tasks, &task_ids);
            BulkEffect::Delete(task_ids)
        }
        TaskBoardMessage::BulkMoveTasksInStatus { from_status, to_status } => {
            (*state.task_board_context_menu) = None;
            if from_status == to_status {
                return Ok(BulkEffect::None);
            }
            let task_ids = crate::bulk::selected_task_ids_for_status(
                state.task_board_tasks,
                state.task_board_selected_tasks,
                from_status,
            );
            if task_ids.is_empty() {
                return Ok(BulkEffect::None);
            }
            crate::bulk::clear_selected_task_ids(state.task_board_selected_tasks, &task_ids);
            BulkEffect::Move(task_ids, to_status)
        }
        TaskBoardMessage::BulkMergeTasksInStatus(status) => {
            (*state.task_board_context_menu) = None;
            if status != TaskStatus::PrSubmitted {
                return Ok(BulkEffect::None);
            }
            let mut tasks = crate::bulk::selected_tasks_for_status(
                state.task_board_tasks,
                state.task_board_selected_tasks,
                status,
            );
            if tasks.is_empty() {
                return Ok(BulkEffect::None);
            }
            let task_ids = crate::update::rules::prepare_manual_merge_queue(&mut tasks);
            (*state.task_board_manual_merge_queue) = task_ids.clone();
            crate::bulk::clear_selected_task_ids(state.task_board_selected_tasks, &task_ids);

            BulkEffect::Merge(tasks)
        }
        other => return Err(other),
    };
    Ok(effect)
}

impl BulkState<'_> {
    pub fn reset_inputs(&mut self) {
        *self.task_board_bulk_priority_input =
            crate::draft::parse_priority_or_default(&self.task_board_draft.priority, 999)
                .to_string();
    }
    pub fn deactivate(&mut self) {
        if let Some(status) = self.task_board_bulk_active_status.take() {
            crate::bulk::clear_selection_for_status(
                self.task_board_tasks,
                self.task_board_selected_tasks,
                status,
            );
        }
    }
}

/// 网关确认后的看板刷新与执行唤醒策略。
pub fn completion_messages(queue_empty: bool) -> Vec<TaskBoardMessage> {
    if queue_empty { vec![TaskBoardMessage::LoadTasks] } else { Vec::new() }
}
pub fn move_completion_messages(
    result: &Result<(), String>,
    target: TaskStatus,
    running: bool,
) -> Vec<TaskBoardMessage> {
    let mut messages = vec![TaskBoardMessage::LoadTasks];
    if result.is_ok() && target == TaskStatus::Pending && running {
        messages.push(TaskBoardMessage::ExecutionTick);
    }
    messages
}
