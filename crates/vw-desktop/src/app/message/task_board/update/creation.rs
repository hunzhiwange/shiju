#[path = "creation_ai.rs"]
mod ai;
#[path = "creation_attachments.rs"]
pub(super) mod attachments;

use super::{
    next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope,
    sync_task_board_gateway_snapshot,
};
use crate::app::components::system_settings::task_settings::{catalog, properties, releases};
use crate::app::message::{TaskBoardMessage, ViewMessage};
use crate::app::{App, Message};
use chrono::{Datelike, Local, Months, NaiveDate, NaiveTime, TimeZone};
use desktop_settings_shell::SystemTab;
use desktop_task_board::creation::{Event, Field, INPUT_ID, ScheduleDraft};
use desktop_task_board::detail::AttachmentUploadResult;
use desktop_task_board::update::{forms, projection};
use desktop_task_board::{draft, helpers};
use desktop_task_model::TaskVersionField;
use iced::Task;
use iced::futures::SinkExt;
use iced::widget::{operation, text_editor};
use vw_api_agent_scheduler::{
    AgentSchedulerCreateTaskRequest, AgentSchedulerTaskBoardCreateDetailsDto,
    AgentSchedulerTaskCreationTreeRequest, AgentSchedulerTaskLabelMutation,
    AgentSchedulerTaskModuleMutation, AgentSchedulerTaskPropertyKind as Kind,
    AgentSchedulerTaskPropertyValue as Value, TASK_LABEL_IDS_METADATA_KEY,
    TASK_MODULE_IDS_METADATA_KEY,
};

fn message(event: Event) -> Message {
    TaskBoardMessage::Creation(event).into()
}

pub(super) fn start_reply_plan(
    app: &mut App,
    source: desktop_task_board::creation::CommentSource,
) -> Task<Message> {
    use desktop_task_board::creation::AiEvent;

    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let text = format!(
        "{}\n\n{}\n\n{}\n{}\n\n{}\n{}",
        i18n.__("从回复生成计划"),
        source.body,
        source.parent_title,
        source.parent_description,
        source.links.join("\n"),
        source.file_names.join("\n"),
    );
    let text = text[..text.floor_char_boundary(28 * 1024)].trim();
    let board = &mut app.task_board;
    board.task_board_draft.prompt = text.to_owned();
    board.task_board_prompt_editor = text_editor::Content::with_text(text);
    board.create.comment_source = Some(source);

    let load = ai::update(app, AiEvent::UseAgent(true));
    let select = ai::update(app, AiEvent::UsePlanSkill(true));
    Task::batch([load, select])
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    let board = &mut app.task_board;
    if !board.task_board_create_modal_open {
        return Task::none();
    }
    if let Event::Ai(event) = event {
        return ai::update(app, event);
    }
    let state = &mut board.create;
    match event {
        Event::AttachmentUploadProgress { generation, progress }
            if state.submitting && state.submit_request == generation =>
        {
            state.attachment_upload = Some(progress);
            return Task::none();
        }
        Event::Submitted { generation, result } if state.submit_request == generation => {
            state.submitting = false;
            state.attachment_upload = None;
            return match result {
                Ok(outcome) => {
                    let (task, uploads) = *outcome;
                    finish(app, task, uploads)
                }
                Err(error) => {
                    state.error = Some(error.clone());
                    app.show_error_toast(error)
                }
            };
        }
        Event::AttachmentsPicked { generation, result }
            if state.attachment_request == Some(generation) =>
        {
            state.attachment_request = None;
            if state.submitting || board.task_board_is_import_mode {
                return Task::none();
            }
            return attachments::apply_picked(app, result);
        }
        Event::DroppedAttachmentsInspected { generation, result }
            if state.attachment_request == Some(generation) =>
        {
            state.attachment_request = None;
            if state.submitting || board.task_board_is_import_mode {
                return Task::none();
            }
            return attachments::apply_dropped(app, result);
        }
        Event::PasteResolved { generation, outcome }
            if state.attachment_request == Some(generation) =>
        {
            state.attachment_request = None;
            if state.submitting || board.task_board_is_import_mode {
                return Task::none();
            }
            return attachments::apply_paste(app, outcome);
        }
        Event::PasteAttachmentsOnlyResolved { generation, outcome }
            if state.attachment_request == Some(generation) =>
        {
            state.attachment_request = None;
            if state.submitting || board.task_board_is_import_mode {
                return Task::none();
            }
            return attachments::apply_paste_attachments_only(app, outcome);
        }
        Event::DraftPromptImageLoaded { id, request, report_error, result } => {
            return attachments::draft_prompt_image_loaded(app, id, request, report_error, result);
        }
        Event::ProjectLoaded { generation, result } if state.project_request == generation => {
            state.candidates_loading = false;
            match result {
                Ok(snapshot) => {
                    if let Some(settings) = state.settings.as_mut() {
                        settings.apply_workflow_snapshot(snapshot.read_model.workflow);
                    }
                    if state.status.is_some()
                        && state
                            .status_workflow(&board.task_board_settings)
                            .is_some_and(|workflow| state.selected_status(&workflow).is_none())
                    {
                        let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
                        state.error = Some(i18n.__("请选择可用的任务状态").to_owned());
                    }
                    state.labels = snapshot.read_model.labels;
                    state.releases = snapshot.read_model.releases;
                    state.modules = snapshot.read_model.modules;
                    state.properties = snapshot.read_model.properties;
                    state.highest_child_phase.clear();
                    for task in &snapshot.tasks {
                        let model = &task.read_model;
                        if let (Some(parent), Some(phase)) =
                            (&model.parent_task_id, model.subtask_phase)
                        {
                            let top = state.highest_child_phase.entry(parent.clone()).or_default();
                            *top = (*top).max(phase);
                        }
                    }
                    state.candidate_tasks = snapshot
                        .tasks
                        .iter()
                        .map(projection::task_from_agent_scheduler_snapshot)
                        .filter(|task| !task.archived && !task.deleted)
                        .collect();
                }
                Err(error) => state.candidates_error = Some(error),
            }
            return Task::none();
        }
        Event::LabelCreated { generation, name, result }
            if state.label_request == Some(generation) =>
        {
            state.label_request = None;
            match result {
                Ok(labels) => {
                    if let Some(label) =
                        labels.iter().find(|label| label.name == name && !label.archived)
                    {
                        let ids = board.task_board_draft.label_ids.get_or_insert_with(Vec::new);
                        if !ids.contains(&label.id) {
                            ids.push(label.id.clone());
                        }
                    }
                    state.labels = labels;
                    if state.editor == Some(Field::Labels) && state.input.trim() == name {
                        state.input.clear();
                    }
                }
                Err(error) => return app.show_error_toast(error),
            }
            return Task::none();
        }
        Event::ModuleCreated { generation, name, result }
            if state.module_request == Some(generation) =>
        {
            state.module_request = None;
            match result {
                Ok(modules) => {
                    if let Some(module) = modules.iter().find(|module| {
                        module.definition.name == name && !module.definition.archived
                    }) {
                        let ids = board.task_board_draft.module_ids.get_or_insert_with(Vec::new);
                        if !ids.contains(&module.definition.id) {
                            ids.push(module.definition.id.clone());
                        }
                    }
                    if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == state.project_path.as_deref()
                    {
                        board.task_modules.clone_from(&modules);
                        board.task_modules_generation = next_agent_scheduler_status_generation();
                    }
                    state.modules = modules;
                    if state.editor == Some(Field::Modules) && state.input.trim() == name {
                        state.input.clear();
                    }
                }
                Err(error) => return app.show_error_toast(error),
            }
            return Task::none();
        }
        _ if state.submitting || state.editing_handoff || board.task_board_is_import_mode => {
            return Task::none();
        }
        Event::ToggleCommentSource => {
            if let Some(source) = &mut state.comment_source {
                source.expanded = !source.expanded;
            }
        }

        Event::EditField(Some(Field::Project | Field::Parent))
        | Event::PickProject(_)
        | Event::SetParent(_)
            if state.creating_subtask =>
        {
            return Task::none();
        }
        Event::EditField(Some(Field::SubtaskPhase)) if state.parent_id.is_none() => {
            return Task::none();
        }
        Event::EditField(field) => {
            if field.is_some()
                && let Some(ai) = &mut state.ai
            {
                ai.references.set_picker(None);
            }
            state.editor = field;
            board.form_prompt.toolbar_menu = None;
            board.form_prompt.context_menu = Default::default();
            if let Some(Field::Versions(version_field)) = field {
                state.release_status = version_field.initial_status();
            }
            if field == Some(Field::TitleColor) {
                state.input =
                    crate::app::views::task_board::title_color::draft_value(state.title_color);
            } else {
                state.input.clear();
            }
            state.property_id = None;
            state.calendar_month = match field {
                Some(Field::StartDate) => parse_date(state.start_date.as_deref()),
                Some(Field::DueDate) => parse_date(state.due_date.as_deref()),
                Some(Field::Schedule) => {
                    parse_date(state.schedule.as_ref().and_then(|draft| draft.date.as_deref()))
                }
                _ => None,
            };
            if matches!(
                field,
                Some(
                    Field::TaskType
                        | Field::Status
                        | Field::Assignee
                        | Field::Labels
                        | Field::Versions(_)
                        | Field::Modules
                        | Field::Project
                        | Field::Parent
                        | Field::Children
                        | Field::Properties
                )
            ) {
                return operation::focus(INPUT_ID);
            }
        }
        Event::Input(input) => state.input = input,
        Event::SetTitleColor(color) if state.editor == Some(Field::TitleColor) => {
            state.title_color = color;
            state.editor = None;
            state.input.clear();
            return operation::focus(desktop_task_board::panel::CREATE_TITLE_INPUT_ID);
        }
        Event::ShiftCalendar(offset) => {
            let date = state.calendar_month.unwrap_or_else(|| Local::now().date_naive());
            let month = date.with_day(1).unwrap_or(date);
            let step = Months::new(offset.unsigned_abs());
            state.calendar_month = Some(
                if offset < 0 {
                    month.checked_sub_months(step)
                } else {
                    month.checked_add_months(step)
                }
                .unwrap_or(month),
            );
        }
        Event::PickProject(path) => return pick_project(app, path),
        Event::PickTaskType(task_type) if state.editor == Some(Field::TaskType) => {
            board.task_board_draft.task_type = task_type;
            state.editor = None;
        }
        Event::PickStatus(status) if state.editor == Some(Field::Status) => {
            if state.status_workflow(&board.task_board_settings).is_some_and(|workflow| {
                workflow.selectable_statuses().any(|definition| definition.status == status)
            }) {
                state.status = Some(status);
                state.error = None;
                state.editor = None;
            }
        }
        Event::PickPriority(priority) => {
            board.task_board_draft.priority = priority.to_string();
            state.editor = None;
        }
        Event::PickAssignee(assignee) => {
            board.task_board_draft.assignee = assignee;
            state.editor = None;
        }
        Event::SetTaskFlag(value) => {
            use desktop_task_board::work_views::TaskFlagValue;
            match value {
                TaskFlagValue::Resolution(resolution) => state.resolution = resolution,
                TaskFlagValue::Archive(archived) => state.archived = archived,
            }
            state.editor = None;
        }
        Event::ToggleLabel(id)
            if state.labels.iter().any(|label| label.id == id && !label.archived) =>
        {
            let ids = board.task_board_draft.label_ids.get_or_insert_with(Vec::new);
            if let Some(index) = ids.iter().position(|existing| existing == &id) {
                ids.remove(index);
            } else {
                ids.push(id);
            }
        }
        Event::ToggleRelease(field, id)
            if state
                .releases
                .iter()
                .any(|release| release.definition.id == id && !release.definition.archived) =>
        {
            let ids = board.task_board_draft.version_ids_mut(field).get_or_insert_with(Vec::new);
            if let Some(index) = ids.iter().position(|existing| existing == &id) {
                ids.remove(index);
            } else {
                ids.push(id);
            }
        }
        Event::PickReleaseStatus(status) => state.release_status = status,
        Event::CreateRelease
            if matches!(state.editor, Some(Field::Versions(_)))
                && releases::can_create(&state.releases, &state.input) =>
        {
            let name = state.input.trim().to_owned();
            let Some(Field::Versions(field)) = state.editor else { return Task::none() };
            state.editor = Some(Field::ReleaseDefinition(field));
            return releases::update(app, releases::Event::NewForDraft { name });
        }
        Event::ManageReleases => return manage_catalog(app, SystemTab::TaskReleases),
        Event::CreateLabel => return create_label(app),
        Event::ManageLabels => return manage_catalog(app, SystemTab::TaskLabels),
        Event::ToggleModule(id)
            if state
                .modules
                .iter()
                .any(|module| module.definition.id == id && !module.definition.archived) =>
        {
            let ids = board.task_board_draft.module_ids.get_or_insert_with(Vec::new);
            if let Some(index) = ids.iter().position(|existing| existing == &id) {
                ids.remove(index);
            } else {
                ids.push(id);
            }
        }
        Event::CreateModule => return create_module(app),
        Event::ManageModules => return manage_catalog(app, SystemTab::TaskModules),
        Event::ManageProperties => return manage_catalog(app, SystemTab::TaskProperties),
        Event::SetDate(field, date) => {
            let value = date.map(|date| date.to_string());
            match field {
                Field::StartDate => state.start_date = value,
                Field::DueDate => state.due_date = value,
                Field::Schedule => {
                    state.schedule.get_or_insert_with(ScheduleDraft::default).date = value
                }
                _ => return Task::none(),
            }
            state.error = None;
            if field != Field::Schedule {
                state.editor = None;
            }
        }
        Event::SetParent(parent)
            if parent.as_ref().is_none_or(|id| {
                !state.child_ids.contains(id)
                    && state.candidate_tasks.iter().any(|task| task.id == *id)
            }) =>
        {
            if state.parent_id != parent {
                state.subtask_phase = None;
            }
            state.parent_id = parent;
            state.editor = None;
        }
        Event::PickSubtaskPhase(phase)
            if state.editor == Some(Field::SubtaskPhase)
                && state.parent_id.is_some()
                && phase.is_none_or(|phase| phase > 0) =>
        {
            state.subtask_phase = phase;
            state.editor = None;
        }
        Event::ToggleChild(id)
            if state.parent_id.as_ref() != Some(&id)
                && state.candidate_tasks.iter().any(|task| task.id == id) =>
        {
            if let Some(index) = state.child_ids.iter().position(|existing| existing == &id) {
                state.child_ids.remove(index);
            } else {
                state.child_ids.push(id);
            }
        }
        Event::EditProperty(id)
            if state.properties.iter().any(|property| property.id == id && !property.archived) =>
        {
            let value = board.task_board_draft.property_changes.get(&id).and_then(Option::as_ref);
            state.editor = Some(Field::Custom);
            state.input = match value {
                Some(Value::Number(value) | Value::Link(value)) => value.clone(),
                _ => String::new(),
            };
            state.property_id = Some(id);
            state.calendar_month = match value {
                Some(Value::Date(date)) => parse_date(Some(date)),
                _ => None,
            };
            state.property_text = match value {
                Some(Value::Text(text)) => text_editor::Content::with_text(text),
                _ => text_editor::Content::new(),
            };
            return operation::focus(INPUT_ID);
        }
        Event::EditPropertyText(action) if state.editor == Some(Field::Custom) => {
            state.property_text.perform(action);
        }
        Event::SetProperty(id, value) if state.property_id.as_ref() == Some(&id) => {
            let Some(kind) = state
                .properties
                .iter()
                .find(|property| property.id == id && !property.archived)
                .map(|property| property.kind)
            else {
                return Task::none();
            };
            if let Some(value) = value {
                board.task_board_draft.property_changes.insert(id, Some(value));
            } else {
                board.task_board_draft.property_changes.remove(&id);
            }
            if matches!(kind, Kind::TextList | Kind::LinkList) {
                state.input.clear();
            } else if !matches!(kind, Kind::MultiSelect | Kind::MultiMember) {
                state.editor = None;
                state.property_id = None;
            }
        }
        Event::CreateProperty(kind)
            if state.project_path.is_some() && !state.candidates_loading =>
        {
            state.editor = Some(Field::PropertyDefinition);
            return properties::update(app, properties::Event::NewOfKind(kind));
        }
        Event::ToggleSchedule(enabled) => {
            state.schedule = enabled.then(|| state.schedule.take().unwrap_or_default());
            state.editor = enabled.then_some(Field::Schedule);
            state.error = None;
        }
        Event::SetScheduleTime(time) if state.schedule.is_some() => {
            if let Some(schedule) = state.schedule.as_mut() {
                schedule.time = time;
            }
            state.error = None;
        }
        Event::PickAttachments => return attachments::pick(app),
        Event::DropAttachment(path) => return attachments::drop_file(app, path),
        Event::FlushDroppedAttachments => return attachments::flush_dropped(app),
        Event::Paste => return attachments::paste(app),
        Event::PasteAttachmentsOnly => return attachments::paste_attachments_only(app),
        Event::LoadDraftPromptImage(id) => return attachments::retry_draft_prompt_image(app, id),
        Event::RemoveAttachment(id) => {
            state.attachments.retain(|item| item.id != id);
            state.prompt_images.remove(&id);
        }
        _ => {}
    }
    Task::none()
}

fn parse_date(date: Option<&str>) -> Option<NaiveDate> {
    date.and_then(|date| date.parse().ok())
}

fn pick_project(app: &mut App, path: String) -> Task<Message> {
    if app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() != Some(&path)
        && !app.workspace_state.recent_projects.contains(&path)
    {
        return Task::none();
    }
    let board = &mut app.task_board;
    let state = &mut board.create;
    state.editor = None;
    if state.project_path.as_ref() == Some(&path) {
        if state.candidates_error.is_some() {
            return load_project(app, path);
        }
        return Task::none();
    }
    board.import.clear_project_values(&mut board.task_board_import_editor);
    state.project_path = Some(path.clone());
    state.settings = Some(if app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() == Some(&path) {
        board.task_board_settings.clone()
    } else {
        desktop_workspace::projects::project_board_settings(
            &app.workspace_state.recent_projects_meta,
            &path,
        )
    });
    state.parent_id = None;
    state.subtask_phase = None;
    state.highest_child_phase.clear();
    state.child_ids.clear();
    state.candidate_tasks.clear();
    state.labels.clear();
    state.modules.clear();
    state.releases.clear();
    state.properties.clear();
    state.property_id = None;
    state.label_request = None;
    state.module_request = None;
    state.error = None;
    state.retry_request = None;
    state.retry_tree_draft = None;
    if let Some(ai) = &mut state.ai {
        *ai = desktop_task_board::creation::AiState {
            selected_agent: ai.selected_agent.take(),
            use_plan_skill: ai.use_plan_skill,
            ..Default::default()
        };
    }
    board.task_board_draft.label_ids = None;
    board.task_board_draft.affected_version_ids = None;
    board.task_board_draft.release_ids = None;
    board.task_board_draft.module_ids = None;
    board.task_board_draft.property_changes.clear();
    let load = load_project(app, path);
    if app.task_board.create.ai.is_some() {
        return Task::batch([
            load,
            ai::reload_directory(app, None),
            operation::focus(desktop_task_board::panel::CREATE_TITLE_INPUT_ID),
        ]);
    }
    load
}

pub(super) fn load_project(app: &mut App, path: String) -> Task<Message> {
    let state = &mut app.task_board.create;
    let generation = next_agent_scheduler_status_generation();
    state.project_request = generation;
    state.candidates_error = None;
    state.candidates_loading = true;
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                .agent_scheduler_status(&scope)
                .await
                .map(Box::new)
        },
        move |result| message(Event::ProjectLoaded { generation, result }),
    )
}

fn create_label(app: &mut App) -> Task<Message> {
    let state = &mut app.task_board.create;
    let name = state.input.trim().to_owned();
    let Some(path) = state
        .project_path
        .clone()
        .filter(|_| state.label_request.is_none() && !state.candidates_loading && !name.is_empty())
    else {
        return Task::none();
    };
    let generation = next_agent_scheduler_status_generation();
    state.label_request = Some(generation);
    let mutation = AgentSchedulerTaskLabelMutation::Create {
        name: name.clone(),
        color: catalog::DEFAULT_COLOR.to_owned(),
        description: String::new(),
    };
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            client.agent_scheduler_mutate_task_labels(&scope, &mutation).await
        },
        move |result| message(Event::LabelCreated { generation, name: name.clone(), result }),
    )
}

fn create_module(app: &mut App) -> Task<Message> {
    let state = &mut app.task_board.create;
    let name = state.input.trim().to_owned();
    let Some(path) = state.project_path.clone().filter(|_| {
        state.module_request.is_none() && !state.candidates_loading && !name.is_empty()
    }) else {
        return Task::none();
    };
    let generation = next_agent_scheduler_status_generation();
    state.module_request = Some(generation);
    let mutation = AgentSchedulerTaskModuleMutation::Create {
        name: name.clone(),
        color: catalog::DEFAULT_COLOR.to_owned(),
        description: String::new(),
        owner: None,
    };
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            client.agent_scheduler_mutate_task_modules(&scope, &mutation).await
        },
        move |result| message(Event::ModuleCreated { generation, name: name.clone(), result }),
    )
}

fn manage_catalog(app: &mut App, tab: SystemTab) -> Task<Message> {
    let Some(path) = app.task_board.create.project_path.clone() else {
        return Task::none();
    };
    app.task_board.create.editor = None;
    app.task_settings_project = Some(path);
    crate::app::message::view::update(app, ViewMessage::OpenSystemSettingsTab(tab))
}

pub(super) fn submit(app: &mut App, confirm_ai: bool) -> Task<Message> {
    let board = &mut app.task_board;
    let state = &mut board.create;
    if !board.task_board_create_modal_open
        || state.submitting
        || state.editing_handoff
        || state.ai.is_some() != confirm_ai
        || state.candidates_loading
        || state.label_request.is_some()
        || state.module_request.is_some()
        || state.attachment_request.is_some()
        || state.candidates_error.is_some()
    {
        return Task::none();
    }
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let (Some(path), Some(settings)) = (state.project_path.clone(), state.settings.as_ref()) else {
        state.error = Some(i18n.__("请选择项目后创建任务").to_owned());
        return Task::none();
    };
    let preview = if let Some(ai) = &state.ai {
        let Some(preview) = &ai.preview else {
            return Task::none();
        };
        if !preview.can_confirm() {
            return operation::focus(desktop_task_board::creation::PREVIEW_TITLE_ID);
        }
        Some(preview.edited())
    } else {
        if board.task_board_draft.description.trim().is_empty() {
            return operation::focus(desktop_task_board::panel::CREATE_TITLE_INPUT_ID);
        }
        None
    };
    let mut form = board.task_board_draft.clone();
    // All finite board creations enter the selected workflow, including scheduled roots.
    form.acp_native_selection = None;
    if let Some(preview) = &preview {
        form.description.clone_from(&preview.title);
        form.prompt.clone_from(&preview.description);
    }
    let tree = preview.filter(|preview| !preview.children.is_empty());
    if tree.is_some() && state.schedule.is_some() {
        state.error = Some(i18n.__("请关闭定时设置后创建任务树").to_owned());
        return Task::none();
    }
    let Some(workflow) = settings.workflow() else {
        state.error = Some(i18n.__("无法加载项目工作流").to_owned());
        return Task::none();
    };
    let Some(status) = state.selected_status(&workflow) else {
        state.error = Some(i18n.__("请选择可用的任务状态").to_owned());
        return Task::none();
    };
    if state
        .start_date
        .as_ref()
        .zip(state.due_date.as_ref())
        .is_some_and(|(start, due)| start > due)
    {
        state.error = Some(i18n.__("截止日期不能早于开始日期").to_owned());
        return Task::none();
    }
    let mut scheduled_at = None;
    let mut schedule_in_past = false;
    if let Some(schedule) = state.schedule.as_ref() {
        if status.is_terminal {
            state.error = Some(i18n.__("请选择非终态以设置定时任务").to_owned());
            return Task::none();
        }
        let scheduled = parse_date(schedule.date.as_deref())
            .zip(NaiveTime::parse_from_str(schedule.time.trim(), "%H:%M").ok())
            .and_then(|(date, time)| Local.from_local_datetime(&date.and_time(time)).single());
        let Some(scheduled) = scheduled else {
            state.error = Some(i18n.__("请输入有效的未来日期和时间").to_owned());
            return Task::none();
        };
        schedule_in_past = scheduled <= Local::now();
        scheduled_at = Some(scheduled.to_rfc3339());
    }
    let Some(mut task) = forms::task_from_draft(&form, status.status) else {
        return Task::none();
    };
    task.assignee.clone_from(&board.task_board_draft.assignee);
    task.title_color = state.title_color;
    let details = AgentSchedulerTaskBoardCreateDetailsDto {
        task_type: (task.task_type != desktop_task_model::TaskType::Task).then_some(task.task_type),
        title_color: task.title_color,
        resolved: state.resolution == desktop_task_model::TaskResolution::Resolved,
        resolution: (state.resolution != desktop_task_model::TaskResolution::Unresolved)
            .then_some(state.resolution),
        archived: state.archived,
        start_date: state.start_date.clone(),
        due_date: state.due_date.clone(),
        parent_task_id: state.parent_id.clone(),
        subtask_phase: state.parent_id.as_ref().and(state.subtask_phase),
        source_comment_id: state.comment_source.as_ref().map(|source| source.comment_id.clone()),
        child_task_ids: state.child_ids.clone(),
        properties: board.task_board_draft.property_changes.clone(),
    };
    let mut request = helpers::execution::agent_scheduler_new_board_task_request(
        &task,
        &settings.workflow_id,
        &details,
    );
    request.title.clone_from(&task.description);
    request.metadata["task_board.status_key"] = serde_json::json!(status.key);
    if let Some(ids) = board.task_board_draft.label_ids.as_ref() {
        request.metadata[TASK_LABEL_IDS_METADATA_KEY] = serde_json::json!(ids);
    }
    for field in TaskVersionField::ALL {
        if let Some(ids) = board.task_board_draft.version_ids(field) {
            request.metadata[field.metadata_key()] = serde_json::json!(ids);
        }
    }
    if let Some(ids) = board.task_board_draft.module_ids.as_ref() {
        request.metadata[TASK_MODULE_IDS_METADATA_KEY] = serde_json::json!(ids);
    }
    request.next_scheduled_at = scheduled_at;
    let previous = state.retry_request.as_ref().filter(|_| state.retry_tree_draft == tree);
    let request = retry_request(request, previous);
    if schedule_in_past && state.retry_request.as_ref() != Some(&request) {
        state.error = Some(i18n.__("请输入有效的未来日期和时间").to_owned());
        return Task::none();
    }
    state.retry_request = Some(request.clone());
    state.retry_tree_draft.clone_from(&tree);
    let status_key = status.key.clone();
    let generation = next_agent_scheduler_status_generation();
    state.submit_request = generation;
    state.submitting = true;
    state.attachment_upload = None;
    state.error = None;
    state.editor = None;
    board.form_prompt.toolbar_menu = None;
    board.form_prompt.context_menu = Default::default();
    let pending_attachments = state.attachments.clone();
    let invalid_response = i18n.__("任务树响应缺少主任务").to_owned();
    Task::run(
        iced::stream::channel(2, async move |mut output| {
            let result = async {
                let scope = resolve_task_board_scheduler_scope(&path).await?;
                let gateway = crate::app::config::gateway_client()?;
                let client =
                    gateway_scheduler::GatewaySchedulerClient::new(gateway.transport().clone());
                let is_tree = tree.is_some();
                let (id, created) = if let Some(draft) = tree {
                    let request = AgentSchedulerTaskCreationTreeRequest {
                        project_id: scope.project_scope().project_id().clone(),
                        request_id: request.task_id,
                        draft,
                        status_key: Some(status_key),
                        assignee: Some(task.assignee.clone()).filter(|value| !value.is_empty()),
                        priority: Some(task.priority),
                        order_no: Some(task.order.into()),
                        label_ids: form.label_ids.unwrap_or_default(),
                        module_ids: form.module_ids.unwrap_or_default(),
                        affected_version_ids: form.affected_version_ids.unwrap_or_default(),
                        release_ids: form.release_ids.unwrap_or_default(),
                        details: details.clone(),
                    };
                    let created = client.agent_scheduler_create_task_tree(&scope, &request).await?;
                    let root = created
                        .tasks
                        .into_iter()
                        .find(|task| task.id == created.root_task_id)
                        .ok_or(invalid_response)?;
                    (created.root_task_id, root)
                } else {
                    let created = client.agent_scheduler_create_task(&scope, &request).await?;
                    (created.task_id, created.task)
                };
                let (uploads, id_mappings) = if pending_attachments.is_empty() || details.archived {
                    (AttachmentUploadResult::default(), Vec::new())
                } else {
                    attachments::upload_draft_attachments(
                        &client,
                        &scope,
                        &id,
                        pending_attachments,
                        generation,
                        i18n,
                        &mut output,
                    )
                    .await
                };
                if !is_tree && !id_mappings.is_empty() {
                    let rewritten =
                        attachments::rewrite_prompt_attachment_ids(&task.prompt, &id_mappings);
                    if rewritten != task.prompt {
                        if let Ok(updated) = gateway
                            .agent_scheduler_update_task_metadata(
                                &scope,
                                &id,
                                &vw_api_agent_scheduler::AgentSchedulerTaskMetadataUpdateRequest {
                                    patch:
                                        vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto {
                                            prompt: Some(rewritten.clone()),
                                            ..Default::default()
                                        },
                                    reason: None,
                                },
                            )
                            .await
                        {
                            task.prompt = updated.task.prompt;
                        } else {
                            task.prompt = rewritten;
                        }
                    }
                }
                task.id = id;
                task.description = created.title;
                task.scheduled_at = created.next_scheduled_at;
                task.archived = details.archived;
                task.resolved = details.resolved;
                task.resolution = details.resolution;
                task.start_date = details.start_date;
                task.due_date = details.due_date;
                Ok(Box::new((task, uploads)))
            }
            .await;
            let _ = output.send(Event::Submitted { generation, result }).await;
        }),
        message,
    )
}

pub(super) fn retry_request(
    request: AgentSchedulerCreateTaskRequest,
    previous: Option<&AgentSchedulerCreateTaskRequest>,
) -> AgentSchedulerCreateTaskRequest {
    let Some(previous) = previous else {
        return request;
    };
    let mut retry = request.clone();
    retry.task_id.clone_from(&previous.task_id);
    retry.spec_uri.clone_from(&previous.spec_uri);
    retry.meta_uri.clone_from(&previous.meta_uri);
    retry.created_at_ms = previous.created_at_ms;
    if &retry == previous { retry } else { request }
}

fn finish(
    app: &mut App,
    task: desktop_task_model::Task,
    uploads: AttachmentUploadResult,
) -> Task<Message> {
    app.task_board.form_prompt = Default::default();
    let Some(project) = app.task_board.create.project_path.clone() else {
        return Task::none();
    };
    let feedback = creation_toast(app, &uploads);
    let board = &mut app.task_board;
    if board.task_board_close_after_create {
        board.task_board_create_modal_open = false;
        board.create = Default::default();
        draft::reset_create_draft(&mut board.task_board_draft, &mut board.task_board_prompt_editor);
        let open = open_created_task(app, project, task);
        return Task::batch([open, feedback]);
    }

    let current = app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() == Some(&project);
    let refresh_parent = current
        && board.create.parent_id.as_ref().is_some_and(|parent| {
            board.task_board_viewing_logs.as_ref().is_some_and(|task| &task.id == parent)
        });
    if board.task_board_clear_prompt_after_create {
        board.task_board_draft.description.clear();
        board.create.title_color = None;
        board.task_board_draft.prompt.clear();
        board.task_board_prompt_editor = text_editor::Content::new();
    }
    if !board.create.creating_subtask {
        board.create.parent_id = None;
        board.create.subtask_phase = None;
    }
    board.create.attachments.clear();
    board.create.pending_dropped_paths.clear();
    board.create.drop_flush_scheduled = false;
    board.create.prompt_images.clear();
    board.create.attachment_request = None;
    board.create.attachment_upload = None;
    board.create.child_ids.clear();
    board.create.schedule = None;
    board.create.retry_request = None;
    board.create.retry_tree_draft = None;
    if let Some(ai) = board.create.ai.as_mut() {
        ai.preview = None;
        ai.model = Default::default();
        ai.native_scope = None;
        if board.task_board_clear_prompt_after_create {
            ai.references.selection = Default::default();
        }
    }
    let reload = load_project(app, project.clone());
    let parent = if refresh_parent {
        app.task_board.detail.subtasks.collapsed = false;
        super::detail_update::update(app, desktop_task_board::detail::Event::Reload)
    } else {
        Task::none()
    };
    let refresh = if current {
        app.task_board.task_board_workflow_generation = next_agent_scheduler_status_generation();
        sync_task_board_gateway_snapshot(project)
    } else {
        super::sidebar_projects::refresh(app, project)
    };
    Task::batch([
        refresh,
        reload,
        operation::focus(desktop_task_board::panel::CREATE_TITLE_INPUT_ID),
        feedback,
        parent,
    ])
}

fn creation_toast(app: &mut App, uploads: &AttachmentUploadResult) -> Task<Message> {
    use crate::app::state::ToastKind;

    match uploads.failures.first() {
        Some(error) => app.show_localized_toast(
            ToastKind::Warning,
            "任务已创建，附件上传成功 %u 个，失败 %u 个。%s",
            vec![
                uploads.uploaded.len().into(),
                uploads.failures.len().into(),
                error.clone().into(),
            ],
        ),
        None => app.show_localized_toast(ToastKind::Success, "任务已创建", vec![]),
    }
}

fn open_created_task(
    app: &mut App,
    project_path: String,
    task: desktop_task_model::Task,
) -> Task<Message> {
    let refresh = if app.task_board_active()
        && app.resource_tabs.boards.project(&app.navigation_tabs).as_ref() == Some(&project_path)
    {
        app.task_board.task_board_workflow_generation = next_agent_scheduler_status_generation();
        sync_task_board_gateway_snapshot(project_path.clone())
    } else if let Some(switch) =
        crate::app::resource_tabs::board::switch_project(app, &project_path)
    {
        switch
    } else {
        super::open_tab(app, project_path.clone())
    };

    let show_board = if app.task_board.task_board_worktree_pixel_office {
        super::update(app, TaskBoardMessage::ToggleWorktreePixelOffice(false))
    } else {
        Task::none()
    };
    let task_id = task.id.clone();
    if !app.task_board.task_board_tasks.iter().any(|task| task.id == task_id) {
        app.task_board.task_board_tasks.push(task);
    }
    let open = super::update(app, TaskBoardMessage::OpenTaskDetail { project_path, task_id });
    Task::batch([refresh, show_board, open])
}
