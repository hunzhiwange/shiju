use super::{
    attachment_link, next_agent_scheduler_status_generation, persist_task_labels_via_gateway,
    resolve_task_board_scheduler_scope, sync_task_board_gateway_snapshot,
};
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_task_board::detail::{
    ATTACHMENT_INPUT_ID, COMMENT_EDITOR_ID, Event, Field, Operation, PROPERTY_INPUT_ID,
    PropertySubmission, SIDEBAR_PREFS_KEY, State,
};
use iced::Task;
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskPropertyKind as PropertyKind,
    AgentSchedulerTaskPropertyValue as PropertyValue,
    AgentSchedulerTaskReplyDelivery, AgentSchedulerTaskReplyMode,
};

pub(super) fn open(app: &mut App) -> Task<Message> {
    app.task_board.detail = State::default();
    let (Some(project), Some(task)) = (
        app.navigation_tabs.project_path.as_ref(),
        app.task_board.task_board_viewing_logs.as_ref(),
    ) else {
        return Task::none();
    };
    app.task_board.detail.project.clone_from(project);
    app.task_board.detail.task_id.clone_from(&task.id);
    request(app, Operation::Load, None)
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let Some(task) = app.task_board.task_board_viewing_logs.as_ref().filter(|task| {
        task.id == state.task_id
            && app.navigation_tabs.project_path.as_deref() == Some(state.project.as_str())
    }) else {
        return Task::none();
    };
    match event {
        Event::Loaded { request: id, result } => {
            let Some((_, operation)) = state.request.filter(|(pending, _)| *pending == id) else {
                return Task::none();
            };
            state.request = None;
            state.reply_poll_generation = id;
            let data = match result {
                Ok(data) => data,
                Err(_) if operation == Operation::PollReplies => return poll_replies(state),
                Err(error) => {
                    state.load_failed = operation == Operation::Load && state.data.is_none();
                    if operation == Operation::PostComment {
                        return Task::batch([
                            app.show_error_toast(error),
                            request(app, Operation::PollReplies, None),
                        ]);
                    }
                    let poll = poll_replies(state);
                    return Task::batch([poll, app.show_error_toast(error)]);
                }
            };
            state.load_failed = false;
            let posted = operation == Operation::PostComment
                || state.comment_id.as_ref().is_some_and(|id| {
                    data.collaboration.comments.iter().any(|comment| &comment.id == id)
                });
            if state.data.as_ref().and_then(|detail| detail.reply_agent.as_ref())
                != data.reply_agent.as_ref()
            {
                state.reply_mode = None;
                state.restart_turn_id = None;
                state.reply_menu_open = false;
                state.comment_id = None;
            }
            state.data = Some(data);
            if posted {
                state.comment = text_editor::Content::new();
                state.comment_id = None;
                state.reply_to = None;
                state.attachments.clear();
                state.comment_expanded = false;
                state.reply_mode = None;
                state.restart_turn_id = None;
                state.reply_menu_open = false;
            }
            if operation == Operation::SaveField {
                let board_field = matches!(
                    state.editor,
                    Some(Field::Assignee | Field::Priority | Field::DueDate)
                );
                state.editor = None;
                state.input.clear();
                if board_field {
                    let path = state.project.clone();
                    app.task_board.task_board_workflow_generation =
                        next_agent_scheduler_status_generation();
                    return Task::batch([
                        poll_replies(state),
                        sync_task_board_gateway_snapshot(path),
                    ]);
                }
            }
            return poll_replies(state);
        }
        Event::Reload if !state.write_pending() => {
            let logs = super::sync_agent_scheduler_logs_for_project_path(
                state.project.clone(),
                state.task_id.clone(),
            );
            return Task::batch([request(app, Operation::Load, None), logs]);
        }
        Event::PollReplies(generation)
            if generation == state.reply_poll_generation
                && state.request.is_none()
                && state.has_active_replies() =>
        {
            return request(app, Operation::PollReplies, None);
        }
        Event::ExpandComment if state.data.is_some() && !task.archived && !task.deleted => {
            state.comment_expanded = true;
            return iced::widget::operation::focus(COMMENT_EDITOR_ID);
        }
        Event::CollapseComment
            if !posting(state)
                && state.comment.text().trim().is_empty()
                && state.attachments.is_empty() =>
        {
            state.comment_expanded = false;
            state.reply_to = None;
            state.reply_mode = None;
            state.restart_turn_id = None;
            state.reply_menu_open = false;
            state.comment_id = None;
        }
        Event::EditComment(action) if state.comment_expanded && !posting(state) => {
            if action.is_edit() {
                state.comment_id = None;
            }
            state.comment.perform(action);
        }
        Event::ReplyTo(id) if !posting(state) && !task.archived && !task.deleted => {
            if state.reply_to != id {
                state.comment_id = None;
                state.reply_to = id;
            }
            state.comment_expanded = true;
            return iced::widget::operation::focus(COMMENT_EDITOR_ID);
        }
        Event::ToggleReplyMenu
            if !posting(state)
                && state.data.as_ref().is_some_and(|detail| detail.reply_agent.is_some()) =>
        {
            state.reply_menu_open = !state.reply_menu_open;
        }
        Event::CloseReplyMenu => state.reply_menu_open = false,
        Event::SelectReplyMode(mode) if !posting(state) => {
            if mode.is_none_or(|mode| state.reply_mode_allowed(mode)) {
                state.reply_menu_open = false;
                let restart_turn_id = state
                    .data
                    .as_ref()
                    .filter(|_| mode == Some(AgentSchedulerTaskReplyMode::Restart))
                    .and_then(|detail| detail.reply_active_turn_id.clone());
                if state.reply_mode != mode || state.restart_turn_id != restart_turn_id {
                    state.comment_id = None;
                    state.reply_mode = mode;
                    state.restart_turn_id = restart_turn_id;
                }
            }
        }
        Event::AddAttachment if state.editor == Some(Field::Attachment) && !posting(state) => {
            if let Some(link) =
                attachment_link(&state.input).filter(|_| state.attachments.len() < 5)
            {
                if !state.attachments.contains(&link) {
                    state.attachments.push(link);
                    state.comment_id = None;
                }
                state.editor = None;
                state.input.clear();
                return iced::widget::operation::focus(COMMENT_EDITOR_ID);
            }
        }
        Event::RemoveAttachment(index) if !posting(state) && index < state.attachments.len() => {
            state.attachments.remove(index);
            state.comment_id = None;
        }
        Event::PostComment if state.can_post() && !task.archived && !task.deleted => {
            let body = state.comment.text();
            let id = match &state.comment_id {
                Some(id) => id.clone(),
                None => match ordered_id::ascending(ordered_id::Prefix::Message, None) {
                    Ok(id) => id,
                    Err(error) => return app.show_error_toast(error.to_string()),
                },
            };
            state.comment_id = Some(id.clone());
            let delivery = state
                .reply_mode
                .zip(state.data.as_ref().and_then(|detail| detail.reply_agent.clone()))
                .map(|(mode, agent)| AgentSchedulerTaskReplyDelivery {
                    agent,
                    mode,
                    active_turn_id: state.restart_turn_id.clone(),
                });
            state.reply_menu_open = false;
            let change = Change::Comment {
                id,
                reply_to: state.reply_to.clone(),
                body,
                attachments: state.attachments.clone(),
                delivery,
            };
            return request(app, Operation::PostComment, Some(change));
        }
        Event::StopReply(id) if !state.write_pending() => {
            return request(app, Operation::StopReply, Some(Change::StopReply { id }));
        }
        Event::EditField(None)
            if !state.write_pending() || state.editor == Some(Field::Sidebar) =>
        {
            if state.editor == Some(Field::Custom)
                && app.task_board.task_property_save_in_progress.is_none()
                && let Some(id) = state.property_id.as_ref()
            {
                app.task_board.task_board_draft.property_changes.remove(id);
            }
            state.editor = None;
            state.input.clear();
            state.property_id = None;
            state.sidebar_drag = None;
        }
        Event::EditField(Some(Field::Sidebar)) => {
            state.editor = Some(Field::Sidebar);
            state.sidebar_drag = None;
        }
        Event::DragSidebarSection(section) if state.editor == Some(Field::Sidebar) => {
            state.sidebar_drag = Some(section);
        }
        Event::CancelSidebarDrag => state.sidebar_drag = None,
        Event::DropSidebarSection(target) if state.editor == Some(Field::Sidebar) => {
            if let Some(section) = state.sidebar_drag.take().filter(|section| *section != target) {
                return update(app, Event::MoveSidebarSection(section, target));
            }
        }
        Event::MoveSidebarSection(section, target) if state.editor == Some(Field::Sidebar) => {
            app.task_board.detail_sidebar.move_to(section, target);
            return persist_sidebar(app);
        }
        Event::SetSidebarSectionVisible(section, visible)
            if state.editor == Some(Field::Sidebar) =>
        {
            app.task_board.detail_sidebar.set_visible(section, visible);
            return persist_sidebar(app);
        }
        Event::ResetSidebar if state.editor == Some(Field::Sidebar) => {
            app.task_board.detail_sidebar = Default::default();
            return persist_sidebar(app);
        }
        Event::EditField(Some(Field::Attachment))
            if !state.write_pending()
                && state.data.is_some()
                && !task.archived
                && !task.deleted
                && state.attachments.len() < 5 =>
        {
            state.comment_expanded = true;
            state.reply_menu_open = false;
            state.editor = Some(Field::Attachment);
            state.input.clear();
            return iced::widget::operation::focus(ATTACHMENT_INPUT_ID);
        }
        Event::EditField(Some(Field::Attachment)) => {}
        Event::EditField(field) if !state.write_pending() && !task.archived && !task.deleted => {
            let data = state.data.as_ref();
            state.input = match field {
                Some(Field::Priority) => {
                    data.and_then(|detail| detail.priority).unwrap_or(task.priority).to_string()
                }
                Some(Field::StartDate) => data
                    .and_then(|detail| detail.collaboration.start_date.clone())
                    .unwrap_or_default(),
                Some(Field::DueDate) => data
                    .and_then(|detail| detail.collaboration.due_date.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            state.editor = field;
            state.property_id = None;
            state.calendar_month = state.input.parse().ok();
            if matches!(
                field,
                Some(Field::Status | Field::Assignee | Field::Priority | Field::Labels)
            ) {
                return iced::widget::operation::focus(PROPERTY_INPUT_ID);
            }
        }
        Event::EditProperty(id)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && app.task_board.task_property_save_in_progress.is_none() =>
        {
            if let Some(property) =
                app.task_board.task_properties.iter().find(|p| p.id == id && !p.archived)
            {
                let stored = task.properties.get(&id);
                let value = app
                    .task_board
                    .task_board_draft
                    .property_changes
                    .get(&id)
                    .map_or(stored, Option::as_ref);
                state.editor = Some(Field::Custom);
                state.input.clear();
                state.calendar_month = match value {
                    Some(PropertyValue::Date(date)) => date.parse().ok(),
                    _ => None,
                };
                state.property_text = match value {
                    Some(PropertyValue::Text(text)) => text_editor::Content::with_text(text),
                    _ => text_editor::Content::new(),
                };
                state.property_id = Some(property.id.clone());
                return iced::widget::operation::focus(PROPERTY_INPUT_ID);
            }
        }
        Event::CreateProperty(kind)
            if state.editor == Some(Field::Properties)
                && !state.write_pending()
                && !task.archived
                && !task.deleted =>
        {
            use crate::app::components::system_settings::task_settings::properties;
            state.editor = Some(Field::PropertyDefinition);
            return properties::update(app, properties::Event::NewOfKind(kind));
        }
        Event::CreateLabel
            if state.editor == Some(Field::Labels)
                && !state.write_pending()
                && app.task_board.task_label_save_in_progress.is_none()
                && !task.archived
                && !task.deleted =>
        {
            use crate::app::components::system_settings::task_settings::labels;
            let name = state.input.trim().to_owned();
            if !name.is_empty() {
                let task_id = task.id.clone();
                state.editor = Some(Field::LabelDefinition);
                return labels::update(app, labels::Event::NewForTask { name, task_id });
            }
        }
        Event::SetLabel { id, selected }
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && task.label_ids.contains(&id) != selected =>
        {
            let mut label_ids = task.label_ids.clone();
            if selected {
                if !app.task_board.task_labels.iter().any(|label| label.id == id && !label.archived)
                {
                    return Task::none();
                }
                label_ids.push(id);
            } else {
                label_ids.retain(|label_id| label_id != &id);
            }
            return save_labels(app, label_ids);
        }
        Event::ClearLabels
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && !task.label_ids.is_empty() =>
        {
            return save_labels(app, Vec::new());
        }
        Event::LabelCreated { task_id, label_id }
            if state.editor == Some(Field::LabelDefinition)
                && task.id == task_id
                && !task.archived
                && !task.deleted =>
        {
            state.editor = Some(Field::Labels);
            state.input.clear();
            let save = update(app, Event::SetLabel { id: label_id, selected: true });
            return Task::batch([save, iced::widget::operation::focus(PROPERTY_INPUT_ID)]);
        }
        Event::PickProperty { field_id, value } => {
            return submit_property(app, field_id, value, PropertySubmission::Selection);
        }
        Event::SubmitPropertyInput(field_id) => {
            let value = app
                .task_board
                .task_board_draft
                .property_changes
                .get(&field_id)
                .map_or_else(|| task.properties.get(&field_id), Option::as_ref)
                .cloned();
            return submit_property(app, field_id, value, PropertySubmission::Input);
        }
        Event::EditPropertyText(action)
            if state.editor == Some(Field::Custom)
                && !state.write_pending()
                && app.task_board.task_property_save_in_progress.is_none() =>
        {
            let Some(field_id) = state.property_id.clone() else {
                return Task::none();
            };
            let edited = action.is_edit();
            state.property_text.perform(action);
            if edited {
                let text = state.property_text.text();
                let value = (!text.trim().is_empty()).then_some(PropertyValue::Text(text));
                let task_id = task.id.clone();
                return super::update(
                    app,
                    TaskBoardMessage::EditingTaskPropertyChanged { task_id, field_id, value },
                );
            }
        }
        Event::AppendPropertyItem(item)
            if state.editor == Some(Field::Custom)
                && !state.write_pending()
                && app.task_board.task_property_save_in_progress.is_none() =>
        {
            let item = item.trim().to_owned();
            let Some(field_id) = state.property_id.clone().filter(|_| !item.is_empty()) else {
                return Task::none();
            };
            let old = app
                .task_board
                .task_board_draft
                .property_changes
                .get(&field_id)
                .map_or_else(|| task.properties.get(&field_id), Option::as_ref);
            let Some(property) =
                app.task_board.task_properties.iter().find(|p| p.id == field_id && !p.archived)
            else {
                return Task::none();
            };
            let (mut items, wrap): (_, fn(Vec<String>) -> PropertyValue) = match property.kind {
                PropertyKind::TextList => (
                    match old {
                        Some(PropertyValue::TextList(items)) => items.clone(),
                        _ => Vec::new(),
                    },
                    PropertyValue::TextList,
                ),
                PropertyKind::LinkList if attachment_link(&item).is_some() => (
                    match old {
                        Some(PropertyValue::LinkList(items)) => items.clone(),
                        _ => Vec::new(),
                    },
                    PropertyValue::LinkList,
                ),
                _ => return Task::none(),
            };
            items.push(item);
            return submit_property(
                app, field_id, Some(wrap(items)), PropertySubmission::ListItem,
            );
        }
        Event::ShiftCalendar(offset)
            if matches!(state.editor, Some(Field::StartDate | Field::DueDate | Field::Custom)) =>
        {
            use chrono::{Datelike, Local, Months};
            let date = state.calendar_month.unwrap_or_else(|| Local::now().date_naive());
            let month = date.with_day(1).unwrap_or(date);
            let step = Months::new(offset.unsigned_abs());
            state.calendar_month = if offset < 0 {
                month.checked_sub_months(step)
            } else {
                month.checked_add_months(step)
            }
            .or(Some(month));
        }
        Event::PickStatus(new_status)
            if state.editor == Some(Field::Status)
                && !state.write_pending()
                && !task.archived
                && !task.deleted =>
        {
            state.editor = None;
            state.input.clear();
            return Task::done(
                TaskBoardMessage::TaskStatusChanged { task_id: task.id.clone(), new_status }.into(),
            );
        }
        Event::FieldInput(value) if !state.write_pending() && state.editor.is_some() => {
            state.input = value;
        }
        Event::SaveField | Event::ClearField | Event::PickField(_, _)
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            if let Event::PickField(expected, ref value) = event {
                if state.editor != Some(expected) {
                    return Task::none();
                }
                state.input.clone_from(value);
            }
            let clearing = matches!(event, Event::ClearField);
            let value = state.input.trim();
            let change = match state.editor {
                Some(Field::Assignee) => Change::SetAssignee {
                    assignee: if clearing { String::new() } else { value.to_owned() },
                },
                Some(Field::Priority) => {
                    let Ok(priority) = value.parse() else {
                        return Task::none();
                    };
                    Change::SetPriority { priority }
                }
                Some(Field::StartDate) => Change::SetStartDate {
                    date: (!clearing && !value.is_empty()).then(|| value.to_owned()),
                },
                Some(Field::DueDate) => Change::SetDueDate {
                    date: (!clearing && !value.is_empty()).then(|| value.to_owned()),
                },
                Some(Field::PullRequest) if !value.is_empty() => {
                    Change::LinkPullRequest { url: value.to_owned() }
                }
                _ => return Task::none(),
            };
            return request(app, Operation::SaveField, Some(change));
        }
        Event::UnlinkPullRequest(url)
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            return request(app, Operation::Unlink, Some(Change::UnlinkPullRequest { url }));
        }
        Event::ToggleProperties => {
            let picker_open = matches!(
                state.editor,
                Some(
                    Field::Status
                        | Field::Assignee
                        | Field::Priority
                        | Field::StartDate
                        | Field::DueDate
                        | Field::Labels
                        | Field::Properties
                        | Field::Custom
                )
            );
            if picker_open && state.write_pending() {
                return Task::none();
            }
            state.properties_collapsed = !state.properties_collapsed;
            if state.properties_collapsed && picker_open {
                return update(app, Event::EditField(None));
            }
        }
        Event::ToggleQuickActions => {
            state.quick_actions_collapsed = !state.quick_actions_collapsed;
        }
        Event::ToggleDetails => state.details_collapsed = !state.details_collapsed,
        Event::ToggleActivity => state.activity_expanded = !state.activity_expanded,
        Event::ShowExecution => state.activity_expanded = true,
        Event::ToggleRun(id) => {
            state.expanded_run = (state.expanded_run.as_ref() != Some(&id)).then_some(id);
        }
        _ => {}
    }
    Task::none()
}

fn submit_property(
    app: &mut App,
    field_id: String,
    value: Option<PropertyValue>,
    submission: PropertySubmission,
) -> Task<Message> {
    let board = &mut app.task_board;
    let state = &mut board.detail;
    if state.editor != Some(Field::Custom)
        || state.property_id.as_ref() != Some(&field_id)
        || board.task_board_editing_task_id.as_ref() != Some(&state.task_id)
        || state.write_pending()
        || board.task_property_save_in_progress.is_some()
    {
        return Task::none();
    }
    let (Some(task), Some(property)) = (
        board.task_board_viewing_logs.as_ref().filter(|task| !task.archived && !task.deleted),
        board.task_properties.iter().find(|property| property.id == field_id && !property.archived),
    ) else {
        return Task::none();
    };

    let single_selection = submission == PropertySubmission::Selection
        && matches!(
            property.kind,
            PropertyKind::SingleSelect
                | PropertyKind::Member
                | PropertyKind::Checkbox
                | PropertyKind::Date
        );
    if value.as_ref() == task.properties.get(&field_id) {
        if single_selection || submission == PropertySubmission::Input {
            board.task_board_draft.property_changes.remove(&field_id);
            close_property_picker(state);
        }
        return Task::none();
    }
    if single_selection {
        close_property_picker(state);
    }
    let task_id = task.id.clone();
    board.task_board_draft.property_changes.insert(field_id.clone(), value);
    super::save_editing_task_property(app, &task_id, &field_id, Some(submission))
}

pub(super) fn close_property_picker(state: &mut State) {
    state.editor = None;
    state.property_id = None;
    state.input.clear();
}

fn persist_sidebar(app: &mut App) -> Task<Message> {
    app.save_desktop_preference(SIDEBAR_PREFS_KEY, serde_json::json!(app.task_board.detail_sidebar))
}

fn save_labels(app: &mut App, label_ids: Vec<String>) -> Task<Message> {
    let board = &mut app.task_board;
    if board.task_label_save_in_progress.is_some() {
        return Task::none();
    }
    let project_path = board.detail.project.clone();
    let task_id = board.detail.task_id.clone();
    let generation = next_agent_scheduler_status_generation();
    board.task_board_draft.label_ids = Some(label_ids.clone());
    board.task_label_save_in_progress = Some(generation);

    let result_path = project_path.clone();
    let result_task_id = task_id.clone();
    Task::perform(
        async move { persist_task_labels_via_gateway(&project_path, &task_id, label_ids).await },
        move |result| {
            TaskBoardMessage::EditingTaskLabelsSaved {
                project_path: result_path.clone(),
                task_id: result_task_id.clone(),
                generation,
                result,
            }
            .into()
        },
    )
}

fn posting(state: &State) -> bool {
    state.request.is_some_and(|(_, operation)| operation == Operation::PostComment)
}

fn poll_replies(state: &State) -> Task<Message> {
    if !state.has_active_replies() {
        return Task::none();
    }
    crate::app::message::after(
        std::time::Duration::from_secs(1),
        TaskBoardMessage::Detail(Event::PollReplies(state.reply_poll_generation)).into(),
    )
}

fn request(app: &mut App, operation: Operation, change: Option<Change>) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let request = next_agent_scheduler_status_generation();
    state.request = Some((request, operation));
    let (path, task_id) = (state.project.clone(), state.task_id.clone());
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            let client = gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone());
            match change {
                Some(change) => {
                    client.agent_scheduler_change_task_detail(&scope, &task_id, &change).await
                }
                None => client.agent_scheduler_task_detail(&scope, &task_id).await,
            }
        },
        move |result| TaskBoardMessage::Detail(Event::Loaded { request, result }).into(),
    )
}
