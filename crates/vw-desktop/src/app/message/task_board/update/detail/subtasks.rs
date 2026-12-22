use super::{
    Event as DetailEvent, Operation, TaskBoardMessage, next_agent_scheduler_status_generation,
    request, resolve_task_board_scheduler_scope, shift_calendar, sync_task_board_gateway_snapshot,
};
use crate::app::state::ToastKind;
use crate::app::{App, Message};
use desktop_task_board::detail::PROPERTY_INPUT_ID;
use desktop_task_board::detail::subtasks::{
    Column, DISPLAY_PREFS_KEY, Event, Menu, archived_child_of, editable, shared,
};
use desktop_task_model::TaskVersionField;
use iced::{Task, widget::text_editor};
use vw_api_agent_scheduler::{
    AgentSchedulerSubtaskBatchRequest, AgentSchedulerSubtaskChange as Change,
    AgentSchedulerTaskPropertyValue as Value,
};

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    let board = &mut app.task_board;
    let state = &mut board.detail;
    match &event {
        Event::HoverSection(hovered) => {
            state.subtasks.hovered = *hovered;
            if !*hovered {
                state.subtasks.hovered_row = None;
            }
            return Task::none();
        }
        Event::HoverRow(id, hovered) => {
            let current = &mut state.subtasks.hovered_row;
            if *hovered {
                *current = Some(id.clone());
            } else if current.as_ref() == Some(id) {
                *current = None;
            }
            return Task::none();
        }
        _ => {}
    }
    if let Event::Finished { request: id, assignee, release_change, result } = event {
        let Some((_, operation)) = state.request.filter(|(request, operation)| {
            *request == id
                && matches!(operation, Operation::ChangeSubtasks | Operation::AssignSubtask)
        }) else {
            return Task::none();
        };
        state.request = None;
        let feedback = match result {
            Ok(result) => {
                if !result.updated.is_empty()
                    && let Some(assignee) = assignee
                {
                    board.recent_assignees.retain(|id| id != &assignee);
                    board.recent_assignees.insert(0, assignee);
                    board.recent_assignees.truncate(5);
                }
                if let Some((field, release_id, selected)) = release_change {
                    board.task_board_workflow_generation = next_agent_scheduler_status_generation();
                    for task in board
                        .task_board_tasks
                        .iter_mut()
                        .filter(|task| result.updated.contains(&task.id))
                    {
                        let ids = task.version_ids_mut(field);
                        if selected && !ids.contains(&release_id) {
                            ids.push(release_id.clone());
                        } else if !selected {
                            ids.retain(|id| id != &release_id);
                        }
                    }
                } else if operation == Operation::ChangeSubtasks {
                    for id in result.updated {
                        state.subtasks.selected.remove(&id);
                    }
                }
                result.failed.into_values().next().map(|error| {
                    app.show_localized_toast(
                        ToastKind::Error,
                        "部分子任务未更新：%s",
                        vec![error.into()],
                    )
                })
            }
            Err(error) => Some(app.show_error_toast(error)),
        };
        let project = app.task_board.detail.project.clone();
        return Task::batch(
            [request(app, Operation::Load, None), sync_task_board_gateway_snapshot(project)]
                .into_iter()
                .chain(feedback),
        );
    }
    if state.write_pending() {
        return Task::none();
    }
    let Some(detail) = &state.data else { return Task::none() };
    let available = board
        .task_board_tasks
        .iter()
        .filter(|task| {
            (editable(task) && detail.child_task_ids.contains(&task.id))
                || archived_child_of(task, &state.task_id, &board.task_parent_ids)
        })
        .collect::<Vec<_>>();
    let can_write = board.task_board_viewing_logs.as_ref().is_some_and(editable);
    state.subtasks.selected.retain(|id| available.iter().any(|task| task.id == *id));
    let selected = available
        .iter()
        .copied()
        .filter(|task| state.subtasks.selected.contains(&task.id))
        .collect::<Vec<_>>();
    let editable_selection =
        selected.iter().copied().filter(|task| editable(task)).collect::<Vec<_>>();
    match event {
        Event::ToggleCollapsed => {
            state.subtasks.collapsed = !state.subtasks.collapsed;
            state.subtasks.hovered_row = None;
            state.subtasks.menu = None;
            state.subtasks.selected.clear();
        }
        Event::Toggle(id) if can_write && available.iter().any(|task| task.id == id) => {
            if !state.subtasks.selected.remove(&id) {
                state.subtasks.selected.insert(id);
            }
            state.subtasks.menu = None;
        }
        Event::ToggleAll if can_write => {
            if selected.len() == available.len() {
                state.subtasks.selected.clear();
            } else {
                state.subtasks.selected = available.iter().map(|task| task.id.clone()).collect();
            }
            state.subtasks.menu = None;
        }
        Event::Clear => {
            state.subtasks.selected.clear();
            state.subtasks.menu = None;
        }
        Event::Show(menu)
            if match &menu {
                None | Some(Menu::Display) => true,
                Some(Menu::Flag(_)) => can_write && !selected.is_empty(),
                Some(Menu::RowAssignee(id)) => {
                    can_write && available.iter().any(|task| &task.id == id && editable(task))
                }
                _ => can_write && !editable_selection.is_empty(),
            } =>
        {
            if let Some(Menu::Versions(field)) = &menu {
                state.subtasks.release_status = field.initial_status();
            }
            state.subtasks.menu = menu;
            state.subtasks.property_draft = None;
            state.toolbar = None;
            state.editor = None;
            state.reaction_picker = None;
            state.reply_menu_target = None;
            state.input.clear();
            state.calendar_month = None;
            if let Some(Menu::Property(id)) = &state.subtasks.menu {
                let value = shared(&editable_selection, |task| task.properties.get(id)).flatten();
                if let Some(Value::Date(date)) = value {
                    state.calendar_month = date.parse().ok();
                }
                state.property_text = match value {
                    Some(Value::Text(text)) => text_editor::Content::with_text(text),
                    _ => text_editor::Content::new(),
                };
            }
            if matches!(
                state.subtasks.menu,
                Some(
                    Menu::TaskType
                        | Menu::Status
                        | Menu::Assignee
                        | Menu::RowAssignee(_)
                        | Menu::Labels
                        | Menu::Versions(_)
                        | Menu::Modules
                        | Menu::Parent
                        | Menu::Property(_)
                )
            ) {
                return iced::widget::operation::focus(PROPERTY_INPUT_ID);
            }
        }
        Event::Display(column, visible)
            if state.subtasks.menu == Some(Menu::Display)
                && match &column {
                    Column::Custom(id) => board
                        .task_properties
                        .iter()
                        .any(|property| &property.id == id && !property.archived),
                    _ => true,
                } =>
        {
            if board.subtask_display.set_visible(column, visible) {
                let preferences = serde_json::json!(board.subtask_display);
                return app.save_desktop_preference(DISPLAY_PREFS_KEY, preferences);
            }
        }
        Event::PickReleaseStatus(status)
            if matches!(state.subtasks.menu, Some(Menu::Versions(_))) =>
        {
            state.subtasks.release_status = status;
        }
        Event::Input(input) => state.input = input,
        Event::ShiftCalendar(offset) => shift_calendar(state, offset),
        Event::EditText(action) if matches!(state.subtasks.menu, Some(Menu::Property(_))) => {
            state.property_text.perform(action);
            let text = state.property_text.text();
            state.subtasks.property_draft =
                Some((!text.trim().is_empty()).then_some(Value::Text(text)));
        }
        Event::PropertyDraft(draft) if matches!(state.subtasks.menu, Some(Menu::Property(_))) => {
            state.subtasks.property_draft = Some(draft);
        }
        Event::SubmitProperty => {
            let Some(Menu::Property(field_id)) = &state.subtasks.menu else { return Task::none() };
            let value = state.subtasks.property_draft.clone().unwrap_or_else(|| {
                shared(&editable_selection, |task| task.properties.get(field_id)).flatten().cloned()
            });
            let change = Change::Property { field_id: field_id.clone(), value };
            return update(app, Event::Apply(change));
        }
        Event::AppendPropertyItem(item) => {
            let Some(Menu::Property(field_id)) = &state.subtasks.menu else { return Task::none() };
            let Some(property) =
                board.task_properties.iter().find(|property| &property.id == field_id)
            else {
                return Task::none();
            };
            let current =
                shared(&editable_selection, |task| task.properties.get(field_id)).flatten();
            let value = append_property_item(property.kind, current, item);
            if let Some(value) = value {
                let change = Change::Property { field_id: field_id.clone(), value: Some(value) };
                return update(app, Event::Apply(change));
            }
        }
        Event::Apply(change) if can_write && !selected.is_empty() => {
            if (matches!(change, Change::Delete) && state.subtasks.menu != Some(Menu::Delete))
                || (matches!(change, Change::TaskType { .. })
                    && state.subtasks.menu != Some(Menu::TaskType))
            {
                return Task::none();
            }
            let task_ids = selected
                .iter()
                .filter(|task| match &change {
                    Change::TaskType { task_type } => {
                        editable(task) && task.task_type != *task_type
                    }
                    Change::Resolved { resolved } => task.resolution() != (*resolved).into(),
                    Change::Resolution { resolution } => task.resolution() != *resolution,
                    Change::Archive => !task.archived,
                    Change::Restore => task.archived,
                    _ => editable(task),
                })
                .map(|task| task.id.clone())
                .collect::<Vec<_>>();
            if !task_ids.is_empty() {
                return submit(app, task_ids, change, Operation::ChangeSubtasks);
            }
            if matches!(
                change,
                Change::TaskType { .. }
                    | Change::Resolution { .. }
                    | Change::Archive
                    | Change::Restore
            ) {
                state.subtasks.menu = None;
            }
        }
        Event::Assign { task_id, assignee }
            if can_write
                && matches!(&state.subtasks.menu, Some(Menu::RowAssignee(id)) if id == &task_id)
                && available.iter().any(|task| task.id == task_id && editable(task)) =>
        {
            return submit(
                app,
                vec![task_id],
                Change::Assignee { assignee },
                Operation::AssignSubtask,
            );
        }
        _ => {}
    }
    Task::none()
}

fn submit(
    app: &mut App,
    task_ids: Vec<String>,
    change: Change,
    operation: Operation,
) -> Task<Message> {
    let release_change = match &change {
        Change::AffectedVersion { release_id, selected } => {
            Some((TaskVersionField::Affected, release_id.clone(), *selected))
        }
        Change::Release { release_id, selected } => {
            Some((TaskVersionField::Release, release_id.clone(), *selected))
        }
        _ => None,
    };
    let state = &mut app.task_board.detail;
    if release_change.is_none() {
        state.subtasks.menu = None;
    }
    state.subtasks.property_draft = None;
    let project = state.project.clone();
    let parent = state.task_id.clone();
    let request = next_agent_scheduler_status_generation();
    state.request = Some((request, operation));
    let assignee = match &change {
        Change::Assignee { assignee } if !assignee.trim().is_empty() => {
            Some(assignee.trim().to_owned())
        }
        _ => None,
    };
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&project).await?;
            let gateway = crate::app::config::gateway_client()?;
            gateway_scheduler::GatewaySchedulerClient::new(gateway.transport().clone())
                .agent_scheduler_change_subtasks(
                    &scope,
                    &parent,
                    &AgentSchedulerSubtaskBatchRequest { task_ids, change },
                )
                .await
        },
        move |result| {
            TaskBoardMessage::Detail(DetailEvent::Subtasks(Event::Finished {
                request,
                assignee: assignee.clone(),
                release_change: release_change.clone(),
                result,
            }))
            .into()
        },
    )
}

fn append_property_item(
    kind: vw_api_agent_scheduler::AgentSchedulerTaskPropertyKind,
    current: Option<&Value>,
    item: String,
) -> Option<Value> {
    use vw_api_agent_scheduler::AgentSchedulerTaskPropertyKind as Kind;
    let item = item.trim();
    if item.is_empty() {
        return None;
    }
    let wrap = match kind {
        Kind::TextList => Value::TextList,
        Kind::LinkList if super::attachment_link(item).is_some() => Value::LinkList,
        _ => return None,
    };
    let mut items = match current {
        Some(Value::TextList(items) | Value::LinkList(items)) => items.clone(),
        _ => Vec::new(),
    };
    items.push(item.to_owned());
    Some(wrap(items))
}
