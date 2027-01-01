use super::{
    apply_list_bulk_via_gateway, next_agent_scheduler_status_generation,
    recycle_worktrees_for_project_removal, sync_agent_scheduler_status, task_board_project_matches,
    task_flag_command,
};
use crate::app::message::TaskBoardMessage;
use crate::app::state::ToastKind;
use crate::app::views::task_board::configured_work_agent;
use crate::app::{App, Message};
use desktop_task_board::bulk::{
    ListBulkAction, ListBulkPicker, ListBulkResult, agent_scheduler_command_request,
    clear_selected_task_ids, list_task_selectable,
};
use desktop_task_board::work_views::task_matches_search;
use desktop_task_model::{StatusRole, Task as BoardTask, TaskWorkflow};
use iced::Task;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use vw_api_agent_scheduler::{
    AgentSchedulerCommandKindDto as Command, AgentSchedulerCommandPayloadDto as Payload,
    AgentSchedulerMoveTaskPayloadDto, AgentSchedulerTaskBoardDetailUpdate as DetailUpdate,
    AgentSchedulerTaskMetadataPatchDto as MetadataPatch, AgentSchedulerTaskTitleColorChange,
    AgentSchedulerTaskPropertyKind as PropertyKind,
};

pub(super) fn update(
    app: &mut App,
    message: TaskBoardMessage,
) -> Result<Task<Message>, TaskBoardMessage> {
    let action = match message {
        TaskBoardMessage::SetListTaskSelection { task_ids, selected } => {
            if list_ready(app) {
                app.task_board.close_list_bulk_picker();
                if selected {
                    let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() else {
                        return Ok(Task::none());
                    };
                    let requested: HashSet<_> = task_ids.iter().map(String::as_str).collect();
                    let workflow = list_workflow(app);
                    let ids: Vec<_> = app
                        .task_board
                        .task_board_tasks
                        .iter()
                        .filter(|task| {
                            requested.contains(task.id.as_str())
                                && selectable(app, project_path, &workflow, task)
                        })
                        .map(|task| task.id.clone())
                        .collect();
                    app.task_board.task_board_selected_tasks.extend(ids);
                } else {
                    clear_selected_task_ids(
                        &mut app.task_board.task_board_selected_tasks,
                        &task_ids,
                    );
                }
                app.task_board.task_board_context_menu = None;
            }
            Task::none()
        }
        TaskBoardMessage::ClearListTaskSelection => {
            if list_ready(app) {
                app.task_board.close_list_bulk_picker();
                app.task_board.task_board_selected_tasks.clear();
            }
            Task::none()
        }
        TaskBoardMessage::ApplyListBulkAction(action) => match action {
            ListBulkAction::Rename(_)
            | ListBulkAction::SetTaskType(_)
            | ListBulkAction::SetFlag(_) => Task::none(),
            action => apply(app, action, None),
        },
        TaskBoardMessage::ApplyListCellAction { task_id, action } => {
            let Some((id, picker)) = app.task_board.list_cell_picker.as_ref() else {
                return Ok(Task::none());
            };
            if !super::list_bulk_editor::cell_ready(app)
                || id != &task_id
                || action.cell_picker().as_ref() != Some(picker)
                || editable_cell_task(app, &task_id, picker).is_none()
            {
                return Ok(Task::none());
            }
            apply(app, action, Some(&task_id))
        }
        TaskBoardMessage::ListBulkActionCompleted {
            project_path,
            generation,
            assignee,
            deleted,
            single,
            result,
        } => completed(app, project_path, generation, assignee, deleted, single, result),
        other => return Err(other),
    };
    Ok(action)
}

fn list_ready(app: &App) -> bool {
    super::list_bulk_editor::editor_ready(app)
}

pub(super) fn selected_tasks(app: &App) -> Vec<&BoardTask> {
    let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() else {
        return Vec::new();
    };
    let workflow = list_workflow(app);
    let selected = &app.task_board.task_board_selected_tasks;
    app.task_board
        .task_board_tasks
        .iter()
        .filter(|task| {
            selected.contains(&task.id) && selectable(app, project_path, &workflow, task)
        })
        .collect()
}

pub(super) fn is_visible_selectable_task(app: &App, task_id: &str) -> bool {
    let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() else {
        return false;
    };
    let workflow = list_workflow(app);
    app.task_board.task_board_tasks.iter().any(|task| {
        task.id == task_id && selectable(app, project_path, &workflow, task)
    })
}

pub(super) fn editable_cell_task<'a>(
    app: &'a App,
    task_id: &str,
    picker: &ListBulkPicker,
) -> Option<&'a BoardTask> {
    let project_path = app.resource_tabs.boards.project(&app.navigation_tabs).as_deref()?;
    if let ListBulkPicker::Property(id) = picker
        && !app.task_board.task_properties.iter().any(|field| field.id == *id && !field.archived)
    {
        return None;
    }
    app.task_board.task_board_tasks.iter().find(|task| {
        task.id == task_id
            && picker.can_edit_cell(task)
            && app.task_board.work_task_visible(project_path, task, configured_work_agent(app, task))
    })
}

pub(crate) fn list_bulk_parent_open(app: &App) -> bool {
    list_ready(app)
        && app.task_board.list_bulk_picker.as_ref() == Some(&ListBulkPicker::Parent)
        && !selected_tasks(app).is_empty()
}

pub(crate) fn list_bulk_parent_candidates<'a>(app: &'a App, query: &str) -> Vec<&'a BoardTask> {
    let query = query.trim();
    if query.is_empty() || !list_bulk_parent_open(app) {
        return Vec::new();
    }
    let mut candidates: Vec<_> = matching_parent_tasks(app, query).collect();
    candidates
        .sort_by_key(|task| (!task.id.eq_ignore_ascii_case(query), Reverse(task.updated_at_ms)));
    candidates
}

fn matching_parent_tasks<'a>(app: &'a App, query: &str) -> impl Iterator<Item = &'a BoardTask> {
    let board = &app.task_board;
    let mut excluded: HashSet<_> =
        board.task_board_selected_tasks.iter().map(String::as_str).collect();
    let mut children = HashMap::<&str, Vec<&str>>::new();
    for (child, parent) in &board.task_parent_ids {
        children.entry(parent.as_str()).or_default().push(child.as_str());
    }
    let mut frontier: Vec<_> = excluded.iter().copied().collect();
    while let Some(parent) = frontier.pop() {
        if let Some(children) = children.get(parent) {
            frontier.extend(children.iter().copied().filter(|&child| excluded.insert(child)));
        }
    }
    board.task_board_tasks.iter().filter(move |task| {
        !query.is_empty()
            && list_task_selectable(task)
            && !excluded.contains(task.id.as_str())
            && task_matches_search(task, query)
    })
}

fn list_workflow(app: &App) -> TaskWorkflow {
    app.task_board
        .task_board_settings
        .workflow()
        .unwrap_or_else(|| desktop_task_model::default_task_workflow().into())
}

fn selectable(app: &App, project_path: &str, workflow: &TaskWorkflow, task: &BoardTask) -> bool {
    list_task_selectable(task)
        && workflow.status_definition(task.status).is_some_and(|status| status.enabled)
        && app.task_board.work_task_visible(project_path, task, configured_work_agent(app, task))
}

fn apply(app: &mut App, action: ListBulkAction, cell_task_id: Option<&str>) -> Task<Message> {
    if !list_ready(app) || cell_task_id.is_none() && app.task_board.list_cell_picker.is_some() {
        return Task::none();
    }
    if matches!(&action, ListBulkAction::Rename(title) if title.trim().is_empty()) {
        return Task::none();
    }
    let deleted = action == ListBulkAction::Delete;
    if deleted && app.task_board.list_bulk_picker.as_ref() != Some(&ListBulkPicker::Delete) {
        return Task::none();
    }
    if matches!(action, ListBulkAction::SetTitleColor(_))
        && !super::list_bulk_editor::title_color_open(app)
    {
        return Task::none();
    }
    if let ListBulkAction::SetParent(Some(parent_id)) = &action
        && (!list_bulk_parent_open(app)
            || !matching_parent_tasks(app, app.task_board.list_bulk_query.trim())
                .any(|task| task.id == *parent_id))
    {
        return Task::none();
    }
    let keep_property_open = cell_task_id.is_some()
        && app.task_board.list_cell_picker.as_ref().is_some_and(|(_, picker)| {
            let ListBulkPicker::Property(id) = picker else { return false };
            app.task_board.task_properties.iter().any(|field| {
                field.id == *id && matches!(field.kind,
                    PropertyKind::MultiSelect | PropertyKind::MultiMember
                    | PropertyKind::TextList | PropertyKind::LinkList)
            })
        });
    if keep_property_open {
        if matches!(&action, ListBulkAction::AppendPropertyItem { .. }) {
            app.task_board.list_bulk_query.clear();
        }
    } else {
        app.task_board.close_list_bulk_picker();
    }
    let Some(project_path) = app.resource_tabs.boards.project(&app.navigation_tabs).clone() else {
        return Task::none();
    };
    let workflow = list_workflow(app);
    let (command, reason, payload) = match action {
        ListBulkAction::Rename(title) => (
            Command::UpdateMetadata,
            "修改任务标题",
            metadata_payload(MetadataPatch {
                title: Some(title.trim().to_owned()),
                ..Default::default()
            }),
        ),
        ListBulkAction::SetTaskType(task_type) => (
            Command::UpdateMetadata,
            "更新任务类型",
            metadata_payload(MetadataPatch { task_type: Some(task_type), ..Default::default() }),
        ),
        ListBulkAction::SetFlag(value) => {
            let (command, payload, reason) = task_flag_command(value);
            (command, reason, payload)
        }
        ListBulkAction::Move(target) => {
            let Some(status) = workflow
                .selectable_statuses()
                .find(|status| status.status == target && status.role != StatusRole::Archived)
            else {
                return Task::none();
            };
            (
                Command::Move,
                "批量移动任务",
                Payload {
                    move_task: Some(AgentSchedulerMoveTaskPayloadDto {
                        from_status_key: None,
                        to_status_key: status.key().to_owned(),
                        to_status: None,
                        order_no: None,
                    }),
                    ..Default::default()
                },
            )
        }
        ListBulkAction::SetPriority(priority) => (
            Command::UpdateMetadata,
            "批量设置优先级",
            metadata_payload(MetadataPatch { priority: Some(priority), ..Default::default() }),
        ),
        ListBulkAction::SetTitleColor(color) => (
            Command::UpdateMetadata,
            "批量更新任务标题颜色",
            metadata_payload(MetadataPatch {
                title_color: Some(color.map_or(
                    AgentSchedulerTaskTitleColorChange::Clear,
                    AgentSchedulerTaskTitleColorChange::Set,
                )),
                ..Default::default()
            }),
        ),
        ListBulkAction::SetAssignee(assignee) => (
            Command::SetAssignee,
            "批量设置负责人",
            Payload { assignee: Some(assignee.trim().to_owned()), ..Default::default() },
        ),
        ListBulkAction::SetLabel { id, selected } => (
            Command::UpdateMetadata,
            "批量设置标签",
            metadata_payload(MetadataPatch {
                label_changes: [(id, selected)].into(),
                ..Default::default()
            }),
        ),
        ListBulkAction::ClearLabels => (
            Command::UpdateMetadata,
            "清空标签",
            metadata_payload(MetadataPatch { label_ids: Some(Vec::new()), ..Default::default() }),
        ),
        ListBulkAction::SetStartDate(date) => (
            Command::UpdateDetails,
            "批量设置开始日期",
            detail_payload(DetailUpdate::StartDate { date }),
        ),
        ListBulkAction::SetDueDate(date) => (
            Command::UpdateDetails,
            "批量设置截止日期",
            detail_payload(DetailUpdate::DueDate { date }),
        ),
        ListBulkAction::SetParent(parent_task_id) => (
            Command::UpdateDetails,
            "批量设置父任务",
            detail_payload(DetailUpdate::Parent { parent_task_id }),
        ),
        ListBulkAction::SetProperty { field_id, value } => (
            Command::UpdateMetadata,
            "批量设置自定义属性",
            metadata_payload(MetadataPatch {
                property_changes: [(field_id, value)].into(),
                ..Default::default()
            }),
        ),
        ListBulkAction::AppendPropertyItem { field_id, item } => (
            Command::UpdateDetails,
            "批量设置自定义属性",
            detail_payload(DetailUpdate::AppendPropertyItem { field_id, item }),
        ),
        ListBulkAction::Archive => (Command::Archive, "归档任务", Payload::default()),
        ListBulkAction::Delete => (Command::SoftDelete, "删除任务", Payload::default()),
    };
    let assignee = payload.assignee.clone().filter(|assignee| !assignee.is_empty());
    let single = cell_task_id.is_some();
    let tasks = match cell_task_id {
        Some(id) => {
            app.task_board.task_board_tasks.iter().find(|task| task.id == id).into_iter().collect()
        }
        None => selected_tasks(app),
    };
    let reason = if single { reason.strip_prefix("批量").unwrap_or(reason) } else { reason };
    let commands: Vec<_> = tasks
        .into_iter()
        .filter_map(|task| {
            let mut payload = payload.clone();
            if let Some(movement) = &mut payload.move_task {
                let source = workflow.status_definition(task.status)?.key();
                movement.from_status_key = Some(source.to_owned());
            }
            Some(agent_scheduler_command_request(
                &task.id,
                command,
                Some(reason.to_owned()),
                payload,
            ))
        })
        .collect();
    if commands.is_empty() {
        return Task::none();
    }
    app.task_board.task_board_context_menu = None;
    let generation = next_agent_scheduler_status_generation();
    app.task_board.list_bulk_pending = Some(generation);
    let reply_project = project_path.clone();
    Task::perform(
        async move { apply_list_bulk_via_gateway(&project_path, commands, single).await },
        move |result| {
            TaskBoardMessage::ListBulkActionCompleted {
                project_path: reply_project.clone(),
                generation,
                assignee: assignee.clone(),
                deleted,
                single,
                result,
            }
            .into()
        },
    )
}

fn metadata_payload(patch: MetadataPatch) -> Payload {
    Payload { metadata_update: Some(patch), ..Default::default() }
}

fn detail_payload(update: DetailUpdate) -> Payload {
    Payload { detail_update: Some(update), ..Default::default() }
}

fn completed(
    app: &mut App,
    project_path: String,
    generation: u64,
    assignee: Option<String>,
    deleted: bool,
    single: bool,
    result: Result<ListBulkResult, String>,
) -> Task<Message> {
    let recycle = if deleted && let Ok(result) = &result {
        recycle_worktrees_for_project_removal(&project_path, &result.succeeded)
    } else {
        Task::none()
    };
    if !task_board_project_matches(app, &project_path)
        || app.task_board.list_bulk_pending != Some(generation)
    {
        return recycle;
    }
    app.task_board.list_bulk_pending = None;
    app.task_board.task_board_workflow_generation = next_agent_scheduler_status_generation();
    let feedback = match result {
        Err(error) => app.show_error_toast(error),
        Ok(ListBulkResult { succeeded, failed, updated_task }) => {
            if let Some(snapshot) = updated_task
                && let Some(task) = app.task_board.task_board_tasks.iter_mut().find(|task| {
                    task.id == snapshot.task_id.as_ref()
                        && task.updated_at_ms
                            <= u64::try_from(snapshot.updated_at_ms.0).unwrap_or_default()
                })
            {
                desktop_task_board::update::projection::apply_agent_scheduler_task_snapshot(
                    task, &snapshot,
                );
            }
            if !succeeded.is_empty()
                && let Some(assignee) = assignee
            {
                let recent = &mut app.task_board.recent_assignees;
                recent.retain(|id| id != &assignee);
                recent.insert(0, assignee);
                recent.truncate(5);
            }
            if !single && app.task_board.work_display_mode().supports_bulk_editing() {
                clear_selected_task_ids(&mut app.task_board.task_board_selected_tasks, &succeeded);
            }
            if single {
                let (kind, key) = if failed == 0 {
                    (ToastKind::Success, "任务已更新")
                } else {
                    (ToastKind::Error, "更新任务失败")
                };
                app.show_localized_toast(kind, key, vec![])
            } else if failed == 0 {
                app.show_localized_toast(
                    ToastKind::Success,
                    "批量操作完成：成功 %u 项",
                    vec![succeeded.len().into()],
                )
            } else {
                app.show_localized_toast(
                    if succeeded.is_empty() { ToastKind::Error } else { ToastKind::Warning },
                    "批量操作完成：成功 %u 项，失败 %u 项",
                    vec![succeeded.len().into(), failed.into()],
                )
            }
        }
    };
    Task::batch([sync_agent_scheduler_status(project_path), feedback, recycle])
}
