use super::{
    attachment_link, load_task_board_snapshot, move_task_status_via_gateway,
    next_agent_scheduler_status_generation, persist_detail_task_flag_via_gateway,
    persist_task_labels_via_gateway, persist_task_modules_via_gateway,
    persist_task_releases_via_gateway, resolve_task_board_scheduler_scope,
    sync_task_board_gateway_snapshot,
};
use crate::app::components::markdown_editor;
use crate::app::message::TaskBoardMessage;
use crate::app::state::TaskBoardDetailTab;
use crate::app::subagents::execution;
use crate::app::views::task_board::comment_scroll;
use crate::app::{App, Message};
use desktop_task_board::board::{full_task_title, numbered_title};
use desktop_task_board::detail::ACTIVITY_NEWEST_FIRST_PREF_KEY;
use desktop_task_board::detail::subtasks::archived_child_of;
use desktop_task_board::detail::{
    ActivityTab, AttachmentPasteTarget, COMMENT_EDIT_INPUT_ID, CommentDelivery, CommentDraft,
    CommentEditDraft, CommentEditorMenuAction, CommentTarget, Event, FORM_PROMPT_EDITOR_ID, Field,
    Operation, PROMPT_EDITOR_ID, PROMPT_IMAGE_ATTACHMENT_PREFIX, PROPERTY_INPUT_ID,
    PendingAttachmentUpload, PromptContextMenuEvent, PromptDraft, PromptInsertTarget,
    PromptToolbarMenu, PropertySubmission, REACTION_SCROLL_ID, REACTION_SEARCH_ID, ReactionPicker,
    ReactionTarget, SIDEBAR_PREFS_KEY, State, TITLE_INPUT_ID, TitleCopy, ToolbarAnchor,
    ToolbarPage, can_manage_comment,
};
use desktop_task_board::update::projection::apply_agent_scheduler_task_snapshot;
use desktop_task_board::work_views::TaskFlagValue;
use desktop_ui_controls::text_editor_context_menu::{
    SelectionActionOutcome, close_menu, focus_editor_task, paste_action, selection_copy_task,
    selection_cut_task, selection_delete_task,
};
use iced::Task;
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerCopyTaskRequest, AgentSchedulerCopyTaskResponse,
    AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskDetailChange as Change,
    AgentSchedulerTaskIssueLink as IssueLink, AgentSchedulerTaskLogDto,
    AgentSchedulerTaskMetadataPatchDto, AgentSchedulerTaskMetadataUpdateRequest,
    AgentSchedulerTaskPropertyKind as PropertyKind,
    AgentSchedulerTaskPropertyValue as PropertyValue, AgentSchedulerTaskReplyMode,
    AgentSchedulerTaskTitleColorChange,
};

#[cfg(not(target_arch = "wasm32"))]
#[path = "detail/attachments.rs"]
mod attachments;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use attachments::{decode_inline_image, prepare_file, preview_bytes, save_bytes};
#[path = "detail/comment_stream.rs"]
mod comment_stream;
#[path = "detail/issue_links.rs"]
mod issue_links;
#[cfg(not(target_arch = "wasm32"))]
#[path = "detail/prompt_images.rs"]
mod prompt_images;
#[path = "detail/reply.rs"]
mod reply;
#[path = "detail/subtasks.rs"]
mod subtasks;
#[path = "detail/time_tracking.rs"]
mod time_tracking;

pub(super) fn open(app: &mut App) -> Task<Message> {
    execution::close(app);
    app.task_board.detail = State::default();
    let (Some(project), Some(task)) = (
        app.resource_tabs.boards.project(&app.navigation_tabs).as_ref(),
        app.task_board.task_board_viewing_logs.as_ref(),
    ) else {
        return Task::none();
    };
    app.task_board.detail.project.clone_from(project);
    app.task_board.detail.task_id.clone_from(&task.id);
    app.task_board.detail.prompt_markdown.update(&task.prompt);
    request(app, Operation::Load, None)
}

pub(super) fn sync_activity(
    app: &mut App,
    project: &str,
    logs: &[AgentSchedulerTaskLogDto],
    cursor: Option<i64>,
) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let Some(task) = app
        .task_board
        .task_board_viewing_logs
        .as_ref()
        .filter(|task| task.id == state.task_id && state.project == project && !task.deleted)
    else {
        return Task::none();
    };
    let mut refresh_board = false;
    for log in logs.iter().filter(|log| cursor.is_none_or(|cursor| log.seq_no > cursor)) {
        let changes = log.field_changes.as_ref();
        let fields_changed = changes.is_some_and(|changes| !changes.changes.is_empty());
        let renamed = log.title_change.as_ref().is_some_and(|title| title.to != task.description);
        let status_changed = log
            .from_status_key
            .as_ref()
            .zip(log.to_status_key.as_ref())
            .is_some_and(|(from, to)| from != to && to.as_str() != task.status.to_string_key());
        let at_or_after_snapshot = u64::try_from(log.timestamp_ms.0)
            .is_ok_and(|timestamp| timestamp >= task.updated_at_ms);
        if at_or_after_snapshot {
            refresh_board |= renamed || fields_changed || status_changed;
        }

        let activity = changes.and_then(|changes| changes.activity.as_ref());
        state.activity_refresh_pending |= match activity {
            Some(Activity::WorkLogAdded { work_log_id }) => {
                state.data.as_ref().map_or(at_or_after_snapshot, |detail| {
                    !detail
                        .collaboration
                        .time_tracking
                        .work_logs
                        .iter()
                        .any(|log| log.id == *work_log_id)
                })
            }
            _ => {
                (activity.is_some() || fields_changed)
                    && state.data.as_ref().map_or(at_or_after_snapshot, |detail| {
                        log.timestamp_ms >= detail.updated_at_ms
                    })
            }
        };
    }

    let board = if refresh_board {
        sync_task_board_gateway_snapshot(project.to_owned())
    } else {
        Task::none()
    };
    Task::batch([refresh_activity(app), board])
}

fn refresh_activity(app: &mut App) -> Task<Message> {
    let state = &mut app.task_board.detail;
    if state.request.is_some() || !std::mem::take(&mut state.activity_refresh_pending) {
        return Task::none();
    }
    request(app, Operation::RefreshActivity, None)
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    let refresh_comment = matches!(&event, Event::Loaded { request, result: Ok(_) }
        if app.task_board.detail.request.is_some_and(|(pending, _)| pending == *request));
    let refresh_images = matches!(
        &event,
        Event::Loaded { result: Ok(_), .. }
            | Event::PromptSaved { result: Ok(_), .. }
            | Event::PreviewPrompt(true)
    );
    let updated = update_event(app, event);
    Task::batch([
        updated,
        refresh_activity(app),
        if refresh_images { refresh_prompt_images(app) } else { Task::none() },
        if refresh_comment { execution::refresh_comment(app) } else { Task::none() },
        if refresh_comment { comment_stream::sync(app) } else { Task::none() },
        if refresh_comment { reply::refresh_selected_sessions(app) } else { Task::none() },
    ])
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn refresh_prompt_images(app: &mut App) -> Task<Message> {
    prompt_images::refresh(app)
}

#[cfg(target_arch = "wasm32")]
pub(super) fn refresh_prompt_images(_app: &mut App) -> Task<Message> {
    Task::none()
}

fn comment_draft(app: &mut App, target: CommentTarget) -> &mut CommentDraft {
    use crate::app::config::{gateway_client_endpoint, preferences_scope};
    use desktop_chat_input::input_panel::execution_model_picker::Picker;
    use desktop_task_board::detail::reply::ReplyDraft;

    let board = &mut app.task_board;
    let default_agent = board.detail.data.as_ref().and_then(|data| data.reply_agent.as_deref());
    board.detail.comment_drafts.entry(target).or_insert_with(|| {
        let scope = preferences_scope(&gateway_client_endpoint());
        let Some(preferences) = board.detail_reply_preferences.get(&scope) else {
            return CommentDraft::default();
        };
        CommentDraft {
            delivery: if preferences.comment_only {
                CommentDelivery::CommentOnly
            } else {
                CommentDelivery::Automatic
            },
            reply: ReplyDraft {
                agent: preferences.agent.clone(),
                model: Picker::new(
                    preferences.model_for(preferences.agent.as_deref().or(default_agent)),
                    None,
                ),
                ..Default::default()
            },
            ..Default::default()
        }
    })
}

fn update_event(app: &mut App, event: Event) -> Task<Message> {
    let posting_scope = match &event {
        Event::PostComment(target) => reply::native_scope(app, target),
        _ => None,
    };
    let event = match event {
        Event::ReplyStream { comment_id, request, update } => {
            return comment_stream::update(app, &comment_id, request, update);
        }
        Event::TaskCopied { project_path, request, result } => {
            return finish_copy(app, project_path, request, result);
        }
        Event::TaskTypeSaved { project_path, task_id, request, result } => {
            if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() != Some(project_path.as_str()) {
                return Task::none();
            }
            let board = &mut app.task_board;
            let state = &mut board.detail;
            let polling = if state.request == Some((request, Operation::SaveTaskType)) {
                state.request = None;
                state.reply_poll_generation = request;
                if let Ok(task_type) = &result {
                    if let Some(detail) = &mut state.data {
                        detail.task_type = *task_type;
                    }
                    close_property_picker(state);
                    state.toolbar = None;
                }
                poll_replies(state)
            } else {
                Task::none()
            };
            let task_type = match result {
                Ok(task_type) => task_type,
                Err(error) => return Task::batch([polling, app.show_error_toast(error)]),
            };
            if let Some(task) = board.task_board_tasks.iter_mut().find(|task| task.id == task_id) {
                task.task_type = task_type;
            }
            if let Some(task) =
                board.task_board_viewing_logs.as_mut().filter(|task| task.id == task_id)
            {
                task.task_type = task_type;
            }
            board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            return Task::batch([polling, sync_task_board_gateway_snapshot(project_path)]);
        }
        Event::TaskStatusSaved { project_path, request, status, result } => {
            if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() != Some(project_path.as_str()) {
                return Task::none();
            }
            let state = &mut app.task_board.detail;
            let polling = if state.request == Some((request, Operation::SaveTaskStatus)) {
                state.request = None;
                state.reply_poll_generation = request;
                poll_replies(state)
            } else {
                Task::none()
            };
            let completion =
                TaskBoardMessage::MoveTaskStatusCompleted { target_status: status, result };
            return Task::batch([polling, super::update(app, completion)]);
        }
        Event::TaskFlagSaved { project_path, request, value, result } => {
            if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() != Some(project_path.as_str()) {
                return Task::none();
            }
            let board = &mut app.task_board;
            let state = &mut board.detail;
            let polling = if state.request == Some((request, Operation::SaveTaskFlag)) {
                state.request = None;
                state.reply_poll_generation = request;
                poll_replies(state)
            } else {
                Task::none()
            };
            board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            let feedback = match result {
                Ok(snapshot) => {
                    let task_id = snapshot.task_id.as_ref();
                    let updated_at = u64::try_from(snapshot.updated_at_ms.0).unwrap_or_default();
                    for task in board
                        .task_board_tasks
                        .iter_mut()
                        .chain(&mut board.task_board_viewing_logs)
                        .filter(|task| task.id == task_id && task.updated_at_ms <= updated_at)
                    {
                        apply_agent_scheduler_task_snapshot(task, &snapshot);
                    }
                    let label = match value {
                        TaskFlagValue::Archive(true) => "已归档",
                        TaskFlagValue::Archive(false) => "未归档",
                        TaskFlagValue::Resolution(_) => "任务已更新",
                    };
                    app.show_localized_toast(crate::app::state::ToastKind::Success, label, vec![])
                }
                Err(error) => app.show_error_toast(error),
            };
            return Task::batch([
                polling,
                feedback,
                sync_task_board_gateway_snapshot(project_path),
            ]);
        }
        Event::TitleColorSaved { project_path, task_id, request, result } => {
            if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() != Some(project_path.as_str()) {
                return Task::none();
            }
            let board = &mut app.task_board;
            let state = &mut board.detail;
            let current = state.request == Some((request, Operation::SaveTitleColor))
                && state.task_id == task_id;
            let follow_up = if current {
                state.request = None;
                state.reply_poll_generation = request;
                let focus = if result.is_ok() { dismiss_title_color(state) } else { Task::none() };
                Task::batch([poll_replies(state), focus])
            } else {
                Task::none()
            };
            let color = match result {
                Ok(color) => color,
                Err(error) if current => {
                    return Task::batch([follow_up, app.show_error_toast(error)]);
                }
                Err(_) => return Task::none(),
            };
            if current {
                if let Some(task) =
                    board.task_board_tasks.iter_mut().find(|task| task.id == task_id)
                {
                    task.title_color = color;
                }
                if let Some(task) =
                    board.task_board_viewing_logs.as_mut().filter(|task| task.id == task_id)
                {
                    task.title_color = color;
                }
            }
            board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            return Task::batch([follow_up, sync_task_board_gateway_snapshot(project_path)]);
        }
        event => event,
    };
    let state = &mut app.task_board.detail;
    let Some(task) = app.task_board.task_board_viewing_logs.as_ref().filter(|task| {
        task.id == state.task_id
            && app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(state.project.as_str())
    }) else {
        return Task::none();
    };
    match event {
        Event::CopyTask if !state.write_pending() && !task.archived && !task.deleted => {
            return copy_task(app);
        }
        Event::TimeTracking(event) => {
            return time_tracking::update(app, event);
        }
        Event::CopyTitle if state.title_copy.as_ref().is_none_or(|copy| copy.copied) => {
            let text = numbered_title(&task.id, full_task_title(task));
            let request = next_agent_scheduler_status_generation();
            state.title_copy = Some(TitleCopy { request, text: text.clone(), copied: false });
            #[cfg(not(target_arch = "wasm32"))]
            let copy = crate::app::message::write_native_clipboard(text);
            #[cfg(target_arch = "wasm32")]
            let copy = iced::clipboard::write(text).chain(Task::done(Ok(())));
            return copy.map(move |result| {
                TaskBoardMessage::Detail(Event::TitleCopyFinished { request, result }).into()
            });
        }
        Event::TitleCopyFinished { request, result } => {
            let Some(copy) = state.title_copy.as_mut().filter(|copy| copy.request == request) else {
                return Task::none();
            };
            if result.is_err() {
                state.title_copy = None;
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "复制失败：系统剪贴板不可用或访问被拒绝",
                    vec![],
                );
            }
            copy.copied = true;
            return crate::app::message::after(
                std::time::Duration::from_secs(2),
                TaskBoardMessage::Detail(Event::TitleCopyExpired(request)).into(),
            );
        }
        Event::TitleCopyExpired(request) => {
            if state.title_copy.as_ref().is_some_and(|copy| copy.request == request) {
                state.title_copy = None;
            }
        }
        Event::StartPromptEdit
            if state.prompt_draft.is_none() && !state.write_pending() && !task.archived && !task.deleted =>
        {
            state.editor = None;
            state.toolbar = None;
            state.title_color_input = None;
            state.prompt_draft = Some(PromptDraft {
                body: text_editor::Content::with_text(&task.prompt),
                history: Default::default(),
                context_menu: Default::default(),
                preview: None,
                toolbar_menu: None,
                text_color: None,
            });
            return iced::widget::operation::focus(PROMPT_EDITOR_ID);
        }
        Event::EditPrompt(action) if !state.write_pending() && !task.archived && !task.deleted => {
            if let Some(draft) = state.prompt_draft.as_mut().filter(|draft| draft.preview.is_none()) {
                if matches!(draft.toolbar_menu, Some(PromptToolbarMenu::Selection(_))) {
                    draft.toolbar_menu = None;
                }
                super::form_prompt::edit(&mut draft.history, &mut draft.body, action);
            }
        }
        Event::PromptContextMenu(event)
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            let Some(draft) = state.prompt_draft.as_mut().filter(|draft| draft.preview.is_none())
            else {
                return Task::none();
            };
            if matches!(&event, PromptContextMenuEvent::Open(_)) {
                draft.toolbar_menu = None;
            }
            if matches!(&event, PromptContextMenuEvent::Paste) && draft.context_menu.menu.open {
                close_menu(&mut draft.context_menu.menu);
                return start_detail_paste(app, AttachmentPasteTarget::PromptModal);
            }
            return super::form_prompt::update_context_menu(
                &mut draft.context_menu,
                &mut draft.history,
                &mut draft.body,
                PROMPT_EDITOR_ID,
                event,
                |event| TaskBoardMessage::Detail(Event::PromptContextMenu(event)).into(),
            )
            .1;
        }
        Event::EditPromptTextColor(color)
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            if let Some(draft) = state.prompt_draft.as_mut().filter(|draft| {
                draft.preview.is_none() && draft.toolbar_menu == Some(PromptToolbarMenu::TextColor)
            }) {
                draft.text_color = Some(color);
            }
        }
        Event::FormatPrompt(format) if !state.write_pending() && !task.archived && !task.deleted => {
            let Some(draft) = state.prompt_draft.as_mut().filter(|draft| draft.preview.is_none())
            else {
                return Task::none();
            };
            let before = draft.history.snapshot(&draft.body);
            format.apply(&mut draft.body);
            draft.history.record(before, &draft.body);
            draft.toolbar_menu = None;
            return iced::widget::operation::focus(PROMPT_EDITOR_ID);
        }
        Event::SetPromptToolbarMenu(menu)
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            if let Some(draft) = state.prompt_draft.as_mut().filter(|draft| draft.preview.is_none()) {
                close_menu(&mut draft.context_menu.menu);
                if super::form_prompt::set_menu(&mut draft.toolbar_menu, menu, &draft.body) {
                    return iced::widget::operation::focus(PROMPT_EDITOR_ID);
                }
            }
        }
        Event::InsertPromptImage(id) if !state.write_pending() && !task.archived && !task.deleted => {
            use desktop_task_board::detail::PROMPT_IMAGE_ATTACHMENT_PREFIX;

            let Some(attachment) = state.data.as_ref().and_then(|detail| {
                detail.attachments.iter().find(|attachment| attachment.id == id)
            }) else {
                return Task::none();
            };
            let Some(draft) = state.prompt_draft.as_mut().filter(|draft| draft.preview.is_none())
            else {
                return Task::none();
            };
            let url = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{}", attachment.id);
            let before = draft.history.snapshot(&draft.body);
            markdown_editor::MarkdownFormat::insert_image(&mut draft.body, &attachment.name, &url);
            draft.history.record(before, &draft.body);
            draft.toolbar_menu = None;
            return iced::widget::operation::focus(PROMPT_EDITOR_ID);
        }
        Event::PreviewPrompt(preview) if !state.write_pending() && !task.archived && !task.deleted => {
            if let Some(draft) = &mut state.prompt_draft {
                draft.toolbar_menu = None;
                draft.context_menu = Default::default();
                draft.preview = preview.then(|| markdown_editor::parse_preview(&draft.body.text()));
                if !preview {
                    return iced::widget::operation::focus(PROMPT_EDITOR_ID);
                }
            }
        }
        Event::ToggleDraftTask(toggle) if !state.write_pending() && !task.archived && !task.deleted => {
            if let Some(draft) = &mut state.prompt_draft
                && draft.preview.is_some()
            {
                let before = draft.history.snapshot(&draft.body);
                if let Some(document) = toggle.apply_to_draft(&mut draft.body) {
                    draft.history.record(before, &draft.body);
                    draft.preview = Some(document);
                }
            }
        }
        Event::TogglePromptTask(toggle)
            if !state.write_pending() && !task.archived && !task.deleted && state.prompt_draft.is_none() =>
        {
            if let Some(prompt) = toggle.apply(task.prompt.clone()) {
                return save_prompt(app, prompt);
            }
        }
        Event::CancelPromptEdit if !state.write_pending() => state.prompt_draft = None,
        Event::SavePrompt if !state.write_pending() && !task.archived && !task.deleted => {
            if let Some(draft) = &mut state.prompt_draft {
                draft.toolbar_menu = None;
                draft.context_menu = Default::default();
                let prompt = draft.body.text();
                if prompt == task.prompt {
                    state.prompt_draft = None;
                } else if !prompt.trim().is_empty() {
                    return save_prompt(app, prompt);
                }
            }
        }
        Event::PromptSaved { request, result }
            if state.request == Some((request, Operation::SavePrompt)) =>
        {
            state.request = None;
            state.reply_poll_generation = request;
            let poll = poll_replies(state);
            let prompt = match result {
                Ok(prompt) => prompt,
                Err(error) => return Task::batch([poll, app.show_error_toast(error)]),
            };
            state.prompt_draft = None;
            state.prompt_markdown.update(&prompt);
            let project = state.project.clone();
            if let Some(task) = app.task_board.task_board_tasks.iter_mut().find(|task| task.id == state.task_id) {
                task.prompt.clone_from(&prompt);
            }
            if let Some(task) = &mut app.task_board.task_board_viewing_logs {
                task.prompt = prompt;
            }
            app.task_board.task_board_workflow_generation = next_agent_scheduler_status_generation();
            return Task::batch([poll, sync_task_board_gateway_snapshot(project)]);
        }
        Event::IssueLinks(event) => {
            let editable = !task.archived && !task.deleted;
            return issue_links::update(app, event, editable);
        }
        Event::Subtasks(event) => return subtasks::update(app, event),
        Event::OpenRelated(task_id)
            if !state.write_pending() && state.data.as_ref().is_some_and(|detail| {
                detail.parent_task_id.as_ref() == Some(&task_id)
                    || detail.child_task_ids.contains(&task_id)
                    || detail.duplicate_of_task_id.as_ref() == Some(&task_id)
                    || detail.collaboration.issue_links.iter().any(|link| {
                        matches!(link, IssueLink::Task { task_id: id, project_id: None } if id == &task_id)
                    })
                    || app.task_board.task_board_tasks.iter().any(|child| {
                        child.id == task_id
                            && archived_child_of(child, &state.task_id, &app.task_board.task_parent_ids)
                    })
            }) =>
        {
            let project_path = state.project.clone();
            if app.task_board.task_board_tasks.iter().any(|task| task.id == task_id && !task.deleted) {
                return super::update(app, TaskBoardMessage::OpenTaskDetail { project_path, task_id });
            }
            let request = next_agent_scheduler_status_generation();
            state.request = Some((request, Operation::OpenRelated));
            return Task::perform(
                async move { load_task_board_snapshot(&project_path).await.map(Box::new) },
                move |result| TaskBoardMessage::Detail(Event::RelatedLoaded {
                    request, task_id: task_id.clone(), result,
                }).into(),
            );
        }
        Event::RelatedLoaded { request, task_id, result }
            if state.request == Some((request, Operation::OpenRelated)) =>
        {
            state.request = None;
            state.reply_poll_generation = request;
            let project_path = state.project.clone();
            let source = state.task_id.clone();
            let snapshot = match result {
                Ok(snapshot) => *snapshot,
                Err(error) => {
                    let poll = poll_replies(state);
                    return Task::batch([poll, app.show_error_toast(error)]);
                }
            };
            let refresh = super::update(app, TaskBoardMessage::AgentSchedulerStatusLoaded {
                project_path: project_path.clone(),
                generation: request,
                result: Ok(snapshot),
            });
            let state = &app.task_board.detail;
            if state.task_id != source || state.project != project_path {
                return refresh;
            }
            if app.task_board.task_board_tasks.iter().any(|task| task.id == task_id && !task.deleted) {
                let open = super::update(app, TaskBoardMessage::OpenTaskDetail { project_path, task_id });
                return Task::batch([refresh, open]);
            }
            let poll = poll_replies(state);
            return Task::batch([
                refresh,
                poll,
                app.show_localized_toast(crate::app::state::ToastKind::Error, "关联任务已不可用", vec![]),
            ]);
        }
        Event::ShowReactionPicker { target, show: false } => {
            if state.reaction_picker.as_ref().is_some_and(|picker| picker.target == target) {
                state.reaction_picker = None;
            }
        }
        Event::ShowReactionPicker { target, show: true }
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.reaction_target_exists(&target) =>
        {
            state.toolbar = None;
            state.thread_menu = None;
            state.attachment_menu = None;
            state.reply_menu_target = None;
            state.reaction_picker = Some(ReactionPicker { target, ..Default::default() });
        }
        Event::ExpandReactionPicker => {
            if let Some(picker) = &mut state.reaction_picker {
                picker.expanded = true;
                return iced::widget::operation::focus(REACTION_SEARCH_ID);
            }
        }
        Event::FilterReactions(query) => {
            if let Some(picker) = state.reaction_picker.as_mut().filter(|picker| picker.expanded) {
                picker.query = query;
                return iced::widget::operation::snap_to(
                    REACTION_SCROLL_ID,
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
        }
        Event::SelectReactionGroup(group) => {
            if let Some(picker) = state.reaction_picker.as_mut().filter(|picker| picker.expanded) {
                picker.group = group;
                picker.query.clear();
                return iced::widget::operation::snap_to(
                    REACTION_SCROLL_ID,
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
        }
        Event::SetReaction { target, emoji, reacted }
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.reaction_target_exists(&target) =>
        {
            state.reaction_picker = None;
            let change = match target {
                ReactionTarget::Task => Change::SetReaction { emoji, reacted },
                ReactionTarget::Comment(id) => Change::SetCommentReaction { id, emoji, reacted },
            };
            return request(app, Operation::SetReaction, Some(change));
        }
        Event::ShowThreadMenu { id, show: false } => {
            if state.thread_menu.as_ref() == Some(&id) {
                state.thread_menu = None;
            }
        }
        Event::ShowThreadMenu { id, show: true }
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.comment(&id).is_some_and(|comment| !comment.deleted) =>
        {
            state.reaction_picker = None;
            state.attachment_menu = None;
            state.reply_menu_target = None;
            state.toolbar = None;
            state.thread_menu = Some(id);
        }
        Event::StartCommentEdit(id)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.comment_edit.is_none() =>
        {
            let Some(comment) = state.comment(&id).filter(|comment| can_manage_comment(comment))
            else {
                return Task::none();
            };
            state.comment_edit = Some(CommentEditDraft {
                original_body: comment.body.clone(),
                editor: text_editor::Content::with_text(&comment.body),
                id,
            });
            state.thread_menu = None;
            return iced::widget::operation::focus(COMMENT_EDIT_INPUT_ID);
        }
        Event::CommentEditAction(action)
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            if let Some(draft) = state.comment_edit.as_mut() {
                draft.editor.perform(action);
            }
        }
        Event::CancelCommentEdit if !state.write_pending() => state.comment_edit = None,
        Event::SaveCommentEdit if !state.write_pending() && !task.archived && !task.deleted => {
            let Some(draft) = state.comment_edit.as_ref() else { return Task::none() };
            if !state
                .comment(&draft.id)
                .is_some_and(|comment| can_manage_comment(comment) && draft.can_save(comment))
            {
                return Task::none();
            }
            let change = Change::EditComment {
                id: draft.id.clone(),
                body: draft.editor.text(),
                expected_body: draft.original_body.clone(),
            };
            return request(app, Operation::EditComment, Some(change));
        }
        Event::AskDeleteComment(id)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.comment(&id).is_some_and(can_manage_comment) =>
        {
            state.thread_menu = None;
            state.reaction_picker = None;
            state.attachment_menu = None;
            state.reply_menu_target = None;
            state.deleting_comment = Some(id);
        }
        Event::CancelDeleteComment if !state.write_pending() => state.deleting_comment = None,
        Event::ConfirmDeleteComment
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            let Some(id) = state
                .deleting_comment
                .clone()
                .filter(|id| state.comment(id).is_some_and(can_manage_comment))
            else {
                return Task::none();
            };
            return request(app, Operation::DeleteComment, Some(Change::DeleteComment { id }));
        }
        Event::CreateSubtaskFromComment(ref id) | Event::CreatePlanFromComment(ref id)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && !app.task_board.task_board_create_modal_open =>
        {
            let use_plan = matches!(event, Event::CreatePlanFromComment(_));
            let id = id.clone();
            let Some(comment) = state.comment(&id).filter(|comment| !comment.deleted) else {
                return Task::none();
            };
            let source = desktop_task_board::creation::CommentSource {
                comment_id: id,
                parent_title: desktop_task_board::board::task_title(task),
                parent_description: task.prompt.clone(),
                author: comment.author.clone(),
                body: comment.body.clone(),
                links: comment.attachments.clone(),
                file_names: state
                    .data
                    .iter()
                    .flat_map(|detail| detail.attachments.iter())
                    .filter(|file| comment.file_ids.contains(&file.id))
                    .map(|file| file.name.clone())
                    .collect(),
                expanded: false,
            };
            let parent = task.id.clone();
            state.thread_menu = None;
            let open = super::update_with_parent(
                app,
                TaskBoardMessage::CreateTask,
                Some(parent),
                super::DetailPresentation::Page,
            );
            if app.task_board.task_board_create_modal_open {
                if use_plan {
                    return Task::batch([open, super::creation::start_reply_plan(app, source)]);
                }
                app.task_board.create.comment_source = Some(source);
            }
            return open;
        }
        Event::ToggleThread(id) => {
            let Some(root) = state.comment(&id).filter(|comment| comment.reply_to.is_none()) else {
                return Task::none();
            };
            let threads = if root.resolved_at_ms.is_some() {
                &mut state.expanded_resolved_threads
            } else {
                &mut state.collapsed_comment_threads
            };
            if !threads.remove(&id) {
                threads.insert(id);
            }
            state.thread_menu = None;
            state.reaction_picker = None;
            state.attachment_menu = None;
            state.reply_menu_target = None;
        }
        Event::SetThreadResolved { id, resolved }
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.comment(&id).is_some_and(|comment| comment.reply_to.is_none()) =>
        {
            state.thread_menu = None;
            state.reply_menu_target = None;
            return request(
                app,
                Operation::SetThreadResolved,
                Some(Change::SetThreadResolved { id, resolved }),
            );
        }
        Event::OpenReplyExecution(id)
            if state
                .comment(&id)
                .is_some_and(|comment| !comment.deleted && comment.agent_turn.is_some()) =>
        {
            let show = super::update(app, TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Logs));
            return Task::batch([show, execution::open_comment(app, id)]);
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::PickAttachment(target)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.data.is_some()
                && target.as_ref().is_none_or(|target| state.comment_target_exists(target)) =>
        {
            state.toolbar = None;
            let remaining = state.data.as_ref().map_or(0, |detail| {
                vw_api_agent_scheduler::MAX_TASK_ATTACHMENTS
                    .saturating_sub(detail.attachments.len())
            });
            if remaining == 0 {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "每个任务最多添加 100 个附件",
                    vec![],
                );
            }
            state.reaction_picker = None;
            state.thread_menu = None;
            state.reply_menu_target = None;
            let request = next_agent_scheduler_status_generation();
            state.request = Some((request, Operation::UploadAttachment));
            let project = state.project.clone();
            let task = state.task_id.clone();
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            return attachments::upload(project, task, target, remaining, request, i18n);
        }
        Event::DropAttachment { target, path } => {
            return queue_detail_drop(app, target, path);
        }
        Event::FlushDroppedAttachments => {
            return flush_detail_dropped_uploads(app);
        }
        Event::PasteIntoTarget(target) => {
            return start_detail_paste(app, target);
        }
        Event::PasteAtPointer { target, editor } => {
            return start_routed_paste(app, target, editor);
        }
        Event::PasteResolved { request, target, editor, outcome } => {
            return apply_detail_paste(app, request, target, editor, outcome);
        }
        Event::AttachmentUploadProgress { request, progress }
            if state.request == Some((request, Operation::UploadAttachment)) =>
        {
            state.attachment_upload = Some(progress);
        }
        Event::AttachmentUploadFinished { request, target, prompt_insert, result }
            if state.request == Some((request, Operation::UploadAttachment)) =>
        {
            use crate::app::state::ToastKind;

            state.request = None;
            state.attachment_upload = None;
            state.reply_poll_generation = request;
            let result = match result {
                Ok(result) => result,
                Err(error) => {
                    let poll = poll_replies(state);
                    let toast = app.show_error_toast(error);
                    let next = flush_detail_dropped_uploads(app);
                    return Task::batch([poll, toast, next]);
                }
            };
            let uploaded = result.uploaded.len();
            let uploaded_images: Vec<(String, String)> = result
                .uploaded
                .iter()
                .filter(|file| {
                    super::creation::attachments::is_supported_image_attachment(&file.name)
                })
                .map(|file| (file.id.clone(), file.name.clone()))
                .collect();
            let target =
                target.filter(|target| uploaded > 0 && state.comment_target_exists(target));
            if let Some(target) = &target {
                let draft = comment_draft(app, target.clone());
                draft.file_ids.extend(result.uploaded.iter().map(|file| file.id.clone()));
                draft.comment_id = None;
            }
            {
                let state = &mut app.task_board.detail;
                if let Some(detail) = &mut state.data {
                    detail.attachments.extend(result.uploaded);
                }
            }
            let prompt_focus = match prompt_insert.filter(|_| uploaded > 0) {
                Some(PromptInsertTarget::Modal) => {
                    if let Some(draft) = app
                        .task_board
                        .detail
                        .prompt_draft
                        .as_mut()
                        .filter(|draft| draft.preview.is_none())
                    {
                        let before = draft.history.snapshot(&draft.body);
                        for (id, name) in &uploaded_images {
                            let url = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{id}");
                            markdown_editor::MarkdownFormat::insert_image(
                                &mut draft.body,
                                name,
                                &url,
                            );
                        }
                        draft.history.record(before, &draft.body);
                        iced::widget::operation::focus(PROMPT_EDITOR_ID)
                    } else {
                        Task::none()
                    }
                }
                Some(PromptInsertTarget::Form) => {
                    let board = &mut app.task_board;
                    if !board.task_board_create_modal_open
                        && board.task_board_editing_task_id.as_ref() == Some(&board.detail.task_id)
                        && board.form_prompt.preview.is_none()
                    {
                        let body = &mut board.task_board_prompt_editor;
                        let before = board.form_prompt.history.snapshot(body);
                        for (id, name) in &uploaded_images {
                            let url = format!("{PROMPT_IMAGE_ATTACHMENT_PREFIX}{id}");
                            markdown_editor::MarkdownFormat::insert_image(body, name, &url);
                        }
                        board.form_prompt.history.record(before, body);
                        board.task_board_draft.prompt = body.text();
                        iced::widget::operation::focus(FORM_PROMPT_EDITOR_ID)
                    } else {
                        Task::none()
                    }
                }
                None => Task::none(),
            };
            let state = &mut app.task_board.detail;
            let poll = poll_replies(state);
            let logs = if uploaded > 0 {
                super::sync_agent_scheduler_logs_for_project_path(
                    state.project.clone(),
                    state.task_id.clone(),
                )
            } else {
                Task::none()
            };
            let toast = match result.failures.first() {
                Some(error) => app.show_localized_toast(
                    if uploaded == 0 { ToastKind::Error } else { ToastKind::Warning },
                    "附件上传完成，成功 %u 个，失败 %u 个。%s",
                    vec![uploaded.into(), result.failures.len().into(), error.clone().into()],
                ),
                None if uploaded > 0 && target.is_none() => app.show_localized_toast(
                    ToastKind::Success,
                    "已上传 %u 个附件",
                    vec![uploaded.into()],
                ),
                None => Task::none(),
            };
            let composer = target.map_or_else(Task::none, |target| {
                Task::batch([
                    iced::widget::operation::focus(target.editor_id()),
                    reply::ensure_directory(app, target),
                ])
            });
            let next = flush_detail_dropped_uploads(app);
            return Task::batch([poll, logs, toast, composer, prompt_focus, next]);
        }
        Event::AttachmentMenu { target, show } => {
            if show && state.data.as_ref().is_some_and(|detail| detail.attachments.iter().any(|file| file.id == target.id)) {
                state.thread_menu = None;
                state.reaction_picker = None;
                state.attachment_menu = Some(target);
            } else if state.attachment_menu.as_ref() == Some(&target) {
                state.attachment_menu = None;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::LoadPromptImage(id) => return prompt_images::retry(app, id),
        #[cfg(not(target_arch = "wasm32"))]
        Event::PromptImageLoaded { id, request, report_error, result } => {
            return prompt_images::loaded(app, id, request, report_error, result);
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenTaskAttachment { id, preview } => {
            let Some(attachment) = state.data.as_ref().and_then(|detail| {
                detail.attachments.iter().find(|attachment| attachment.id == id).cloned()
            }) else {
                return Task::none();
            };
            state.attachment_menu = None;
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            if preview && crate::app::chat_image_preview::storage::supports_image(&attachment.name) {
                use crate::app::chat_image_preview::{self, Source};
                let source = Source::TaskAttachment {
                    project: state.project.clone(),
                    task: state.task_id.clone(),
                    file: attachment,
                };
                return chat_image_preview::update(app, chat_image_preview::Event::Open(source));
            }
            if preview {
                return Task::perform(
                    attachments::preview(state.project.clone(), state.task_id.clone(), attachment, i18n),
                    |result| TaskBoardMessage::Detail(Event::TaskAttachmentPreviewed(result)).into(),
                );
            }
            return Task::perform(
                attachments::download(state.project.clone(), state.task_id.clone(), attachment, i18n),
                |result| TaskBoardMessage::Detail(Event::TaskAttachmentDownloaded(result)).into(),
            );
        }
        Event::TaskAttachmentDownloaded(result) => {
            return match result {
                Ok(true) => app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "已保存附件",
                    vec![],
                ),
                Ok(false) => Task::none(),
                Err(error) => app.show_error_toast(error),
            };
        }
        Event::TaskAttachmentPreviewed(result) => {
            return result.err().map_or_else(Task::none, |error| app.show_error_toast(error));
        }
        Event::DeleteTaskAttachment(id)
            if !task.archived
                && !task.deleted
                && !state.write_pending()
                && state.data.as_ref().is_some_and(|detail| detail.attachments.iter().any(|file| file.id == id)) =>
        {
            state.attachment_menu = None;
            return request(app, Operation::DeleteAttachment, Some(Change::DeleteAttachment { id }));
        }
        Event::OpenToolbar(anchor) if !state.write_pending() => {
            let page = anchor.initial_page();
            if matches!(page, ToolbarPage::Property(_)) && (task.archived || task.deleted) {
                return Task::none();
            }
            state.toolbar_anchor = anchor;
            return update(app, Event::ShowToolbar(Some(page)));
        }
        Event::DismissToolbarSubmenu(page)
            if state.toolbar == Some(page) && page != ToolbarPage::Actions =>
        {
            return update(app, Event::ShowToolbar(Some(ToolbarPage::Actions)));
        }
        Event::ShowToolbar(page)
            if (page.is_none() || !state.write_pending())
                && state.toolbar != page
                && (state.toolbar.is_some() || page == Some(state.toolbar_anchor.initial_page())) =>
        {
            state.toolbar = page;
            state.thread_menu = None;
            state.editor = None;
            state.title_color_input = None;
            state.reply_menu_target = None;
            state.reaction_picker = None;
            state.input.clear();
            match page {
                Some(ToolbarPage::Property(field)) => {
                    return update(app, Event::EditField(Some(field)));
                }
                Some(ToolbarPage::Parent | ToolbarPage::Child | ToolbarPage::Duplicate) => {
                    return iced::widget::operation::focus(PROPERTY_INPUT_ID);
                }
                _ => {}
            }
        }
        Event::ToggleSidebar => {
            state.phase_picker_open = false;
            if matches!(state.toolbar, Some(ToolbarPage::Property(_))) {
                state.toolbar = None;
            }
            if state.editor == Some(Field::Sidebar)
                || !state.write_pending()
                    && !matches!(
                        state.editor,
                        Some(Field::Title | Field::InlineTitle | Field::Delete | Field::PullRequest)
                    )
            {
                state.editor = None;
                state.input.clear();
                state.sidebar_drag = None;
            }
            app.task_board.detail_sidebar.collapsed = !app.task_board.detail_sidebar.collapsed;
            return persist_sidebar(app);
        }
        Event::CreateSubtask if !state.write_pending() && !task.archived && !task.deleted => {
            state.toolbar = None;
            state.subtasks.menu = None;
            let parent = task.id.clone();
            return super::update_with_parent(
                app,
                TaskBoardMessage::CreateTask,
                Some(parent),
                super::DetailPresentation::Page,
            );
        }
        Event::CopyWorkDirectory => {
            state.toolbar = None;
            let path = task
                .selected_worktree_path
                .as_deref()
                .into_iter()
                .chain(std::iter::once(state.project.as_str()))
                .map(std::path::Path::new)
                .find(|path| path.is_absolute() && path.is_dir());
            if let Some(path) = path {
                return iced::clipboard::write(path.to_string_lossy().into_owned());
            }
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "没有可复制的本地工作目录",
                vec![],
            );
        }
        Event::LocateInSidebar => {
            state.toolbar = None;
            state.locate_in_sidebar = true;
            if app.task_board.work_sidebar_visible == Some(false) {
                app.task_board.work_sidebar_visible = None;
            }
            return iced::widget::operation::snap_to(
                crate::app::views::task_board::WORK_SIDEBAR_SCROLL_ID,
                iced::widget::scrollable::RelativeOffset::START,
            );
        }
        Event::ShowSubtaskPhase(show) => {
            state.phase_picker_open = show && !state.write_pending()
                && !task.archived && !task.deleted
                && state.data.as_ref().is_some_and(|data| data.parent_task_id.is_some());
        }
        Event::SetSubtaskPhase(phase)
            if state.phase_picker_open && !state.write_pending() && !task.archived && !task.deleted
                && state.data.as_ref().is_some_and(|data| data.parent_task_id.is_some()) =>
        {
            state.phase_picker_open = false;
            if state.data.as_ref().and_then(|data| data.subtask_phase) != phase {
                return request(app, Operation::SetSubtaskPhase, Some(Change::SetSubtaskPhase { phase }));
            }
        }
        Event::SetFollower { member_id, following }
            if !state.write_pending() && !task.deleted && state.data.is_some() =>
        {
            let member_id = member_id.trim();
            if member_id.is_empty() {
                return Task::none();
            }
            let keep_viewer_following = state.data.as_ref()
                .is_some_and(|detail| detail.collaboration.follower_ids.is_none())
                && app.task_board.work_viewer_id.as_ref()
                    .and_then(|viewer| app.task_board.work_subscriptions.get(viewer))
                    .is_some_and(|ids| ids.contains(&task.id));
            state.input.clear();
            return request(app, Operation::SaveFollowers, Some(Change::SetFollower {
                member_id: member_id.to_owned(),
                following,
                keep_viewer_following,
            }));
        }
        Event::SetParent(parent_task_id)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.data.is_some() =>
        {
            return request(app, Operation::SaveField, Some(Change::SetParent { parent_task_id }));
        }
        Event::SetDuplicateOf(original_task_id)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.data.is_some() =>
        {
            return request(
                app,
                Operation::SaveField,
                Some(Change::SetDuplicateOf { original_task_id }),
            );
        }
        Event::AddChild(child)
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && state.data.is_some() =>
        {
            let parent_task_id = Some(task.id.clone());
            return request_to(
                app,
                Operation::SaveField,
                Some(Change::SetParent { parent_task_id }),
                Some(child),
            );
        }
        Event::ConfirmDelete
            if state.editor == Some(Field::Delete) && !state.write_pending() && !task.deleted =>
        {
            let task_id = task.id.clone();
            state.editor = None;
            return super::update(app, TaskBoardMessage::TaskDeleted(task_id));
        }
        Event::Renamed { request, result }
            if state.request == Some((request, Operation::Rename)) =>
        {
            state.request = None;
            state.reply_poll_generation = request;
            let poll = poll_replies(state);
            let title = match result {
                Ok(title) => title,
                Err(error) => return Task::batch([poll, app.show_error_toast(error)]),
            };
            state.editor = None;
            state.input.clear();
            state.inline_title_original = None;
            let project = state.project.clone();
            let id = state.task_id.as_str();
            if let Some(task) =
                app.task_board.task_board_tasks.iter_mut().find(|task| task.id == id)
            {
                task.description.clone_from(&title);
            }
            if let Some(task) = &mut app.task_board.task_board_viewing_logs {
                task.description = title;
            }
            let snapshot = sync_task_board_gateway_snapshot(project.clone());
            let logs = super::sync_agent_scheduler_logs_for_project_path(project, id.to_owned());
            return Task::batch([poll, snapshot, logs]);
        }
        Event::Loaded { request: id, result } => {
            let Some((_, operation)) = state.request.filter(|(pending, _)| *pending == id) else {
                return Task::none();
            };
            state.request = None;
            let submitted_target = state.posting_comment.take();
            state.reply_poll_generation = id;
            if operation == Operation::DeleteWorkLog {
                state.deleting_work_log = None;
            }
            let data = match result {
                Ok(data) => data,
                Err(_) if matches!(operation, Operation::PollReplies | Operation::RefreshActivity) => {
                    return poll_replies(state);
                }
                Err(error) => {
                    state.load_failed = operation == Operation::Load && state.data.is_none();
                    if matches!(
                        operation,
                        Operation::PostComment | Operation::EditComment | Operation::DeleteComment
                            | Operation::DeleteWorkLog
                    ) {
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
            if matches!(operation, Operation::SaveTimeTracking | Operation::SaveWorkLog) {
                state.time_tracking_editor = None;
            }
            if operation == Operation::AddIssueLink {
                state.issue_link_draft = None;
            }
            if operation == Operation::EditComment {
                state.comment_edit = None;
            }
            if operation == Operation::DeleteComment {
                state.deleting_comment = None;
            }
            let comment_available = |id: &str| {
                data.collaboration
                    .comments
                    .iter()
                    .any(|comment| comment.id == id && !comment.deleted)
            };
            if state.comment_edit.as_ref().is_some_and(|draft| !comment_available(&draft.id)) {
                state.comment_edit = None;
            }
            if state.deleting_comment.as_ref().is_some_and(|id| !comment_available(id)) {
                state.deleting_comment = None;
            }
            state.collapsed_comment_threads.retain(|id| {
                data.collaboration.comments.iter().any(|comment| {
                    &comment.id == id
                        && comment.reply_to.is_none()
                        && comment.resolved_at_ms.is_none()
                })
            });
            state.expanded_resolved_threads.retain(|id| {
                data.collaboration.comments.iter().any(|comment| {
                    &comment.id == id && comment.resolved_at_ms.is_some()
                })
            });
            let child_visible = |id: &String| {
                data.child_task_ids.contains(id)
                    || app.task_board.task_board_tasks.iter().any(|child| {
                        &child.id == id
                            && archived_child_of(child, &state.task_id, &app.task_board.task_parent_ids)
                    })
            };
            state.subtasks.selected.retain(&child_visible);
            if state.subtasks.hovered_row.as_ref().is_some_and(|id| !child_visible(id))
            {
                state.subtasks.hovered_row = None;
            }
            let reveal_comment = submitted_target
                .and_then(|target| {
                    let comment_id = state.comment_drafts.remove(&target)?.comment_id?;
                    if !comment_available(&comment_id) {
                        return None;
                    }
                    if matches!(state.activity_tab, ActivityTab::Changes | ActivityTab::WorkLog) {
                        state.activity_tab = ActivityTab::Notes;
                    }
                    if let CommentTarget::Reply(parent) = &target {
                        state.collapsed_comment_threads.remove(parent);
                        if data.collaboration.comments.iter().any(|comment| {
                            &comment.id == parent && comment.resolved_at_ms.is_some()
                        }) {
                            state.expanded_resolved_threads.insert(parent.clone());
                        }
                    }
                    let prefer_bottom = target == CommentTarget::Task
                        && !app.task_board.detail_activity_newest_first;
                    Some(comment_scroll::reveal(&comment_id, prefer_bottom))
                })
                .unwrap_or_else(Task::none);
            let has_file = |id: &String| data.attachments.iter().any(|file| &file.id == id);
            if state.attachment_menu.as_ref().is_some_and(|target| !has_file(&target.id)) {
                state.attachment_menu = None;
            }
            for draft in state.comment_drafts.values_mut() {
                let previous_count = draft.file_ids.len();
                draft.file_ids.retain(has_file);
                if draft.file_ids.len() != previous_count {
                    draft.comment_id = None;
                }
            }
            state.comment_drafts.retain(|_, draft| {
                draft.comment_id.as_ref().is_none_or(|id| {
                    !data.collaboration.comments.iter().any(|comment| &comment.id == id)
                })
            });
            if state
                .reply_menu_target
                .as_ref()
                .is_some_and(|target| !state.comment_drafts.contains_key(target))
            {
                state.reply_menu_target = None;
            }
            if state.data.as_ref().and_then(|detail| detail.reply_agent.as_ref())
                != data.reply_agent.as_ref()
            {
                for draft in state.comment_drafts.values_mut() {
                    if draft.reply.agent.is_none()
                        && draft.delivery == CommentDelivery::Automatic
                        && draft.reply.options() == Default::default()
                    {
                        draft.delivery = CommentDelivery::CommentOnly;
                        draft.comment_id = None;
                        draft.reply.model.open = false;
                        draft.reply.reference_picker = None;
                    }
                }
                state.reply_menu_target = None;
            }
            if operation == Operation::SaveField
                && state.editor == Some(Field::Assignee)
                && let Some(assignee) = data.assignee.as_ref().filter(|id| !id.is_empty())
            {
                let recent = &mut app.task_board.recent_assignees;
                recent.retain(|id| id != assignee);
                recent.insert(0, assignee.clone());
                recent.truncate(5);
            }
            let parent_changed = state.data.as_ref().is_some_and(|previous| {
                previous.parent_task_id != data.parent_task_id
            });
            let relations_changed = parent_changed || state.data.as_ref().is_some_and(|previous| {
                previous.child_task_ids != data.child_task_ids
            });
            let reply_status = |comment: &vw_api_agent_scheduler::AgentSchedulerTaskCommentDto| {
                comment.agent_turn.as_ref().map(|turn| turn.status)
            };
            let activity_changed = operation == Operation::PollReplies
                && state.data.as_ref().is_some_and(|previous| {
                    previous.collaboration.time_tracking.revision
                        != data.collaboration.time_tracking.revision
                        || previous.collaboration.comments.iter().map(reply_status)
                            .ne(data.collaboration.comments.iter().map(reply_status))
                });
            if data.parent_task_id.is_none() || parent_changed {
                state.phase_picker_open = false;
            }
            let follower_ids = &data.collaboration.follower_ids;
            let pull_requests = &data.collaboration.pull_requests;
            if let Some(task) = app.task_board.task_board_tasks.iter_mut().find(|task| task.id == state.task_id) {
                task.follower_ids.clone_from(follower_ids);
                task.pull_requests.clone_from(pull_requests);
            }
            if let Some(task) = app.task_board.task_board_viewing_logs.as_mut().filter(|task| task.id == state.task_id) {
                task.follower_ids.clone_from(follower_ids);
                task.pull_requests.clone_from(pull_requests);
            }
            state.data = Some(data);
            if state.comment_editor_menu.as_ref().is_some_and(|(target, _)| {
                !state.comment_drafts.contains_key(target) || !state.comment_target_exists(target)
            }) {
                state.comment_editor_menu = None;
            }
            if operation == Operation::SaveFollowers {
                app.task_board.task_board_workflow_generation = next_agent_scheduler_status_generation();
                return Task::batch([poll_replies(state), sync_task_board_gateway_snapshot(state.project.clone())]);
            }
            if operation == Operation::SetSubtaskPhase {
                return Task::batch([poll_replies(state), sync_task_board_gateway_snapshot(state.project.clone())]);
            }
            if operation == Operation::SaveField {
                let board_field = relations_changed || matches!(
                    state.editor,
                    Some(Field::Assignee | Field::Priority | Field::StartDate | Field::DueDate)
                );
                state.editor = None;
                state.toolbar = None;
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
            let poll = poll_replies(state);
            let logs = if activity_changed || matches!(
                operation,
                Operation::SaveField | Operation::SaveTimeTracking | Operation::AddIssueLink
                    | Operation::RemoveIssueLink | Operation::Unlink | Operation::DeleteAttachment
                    | Operation::PostComment | Operation::EditComment | Operation::DeleteComment
                    | Operation::SetReaction | Operation::SetThreadResolved | Operation::SaveWorkLog
                    | Operation::DeleteWorkLog
            ) {
                super::sync_agent_scheduler_logs_for_project_path(
                    state.project.clone(),
                    state.task_id.clone(),
                )
            } else {
                Task::none()
            };
            let confirmation = match operation {
                Operation::EditComment => "评论已保存",
                Operation::DeleteComment => "评论已删除",
                Operation::AddIssueLink => "链接已添加",
                Operation::RemoveIssueLink => "链接已移除",
                Operation::SaveTimeTracking => "时间追踪已保存",
                Operation::SaveWorkLog => "工作日志已保存",
                Operation::DeleteWorkLog => "工时记录已删除",
                _ => return Task::batch([poll, logs, reveal_comment]),
            };
            return Task::batch([
                poll,
                logs,
                app.show_localized_toast(crate::app::state::ToastKind::Success, confirmation, vec![]),
            ]);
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
        Event::ExpandComment(target)
            if !task.archived && !task.deleted && state.comment_target_exists(&target) =>
        {
            state.thread_menu = None;
            state.comment_editor_menu = None;
            let editor_id = target.editor_id();
            comment_draft(app, target.clone());
            let focus = iced::widget::operation::focus(editor_id);
            return Task::batch([focus, reply::ensure_directory(app, target)]);
        }
        Event::CollapseComment(target) if state.can_collapse_comment(&target) => {
            state.comment_drafts.remove(&target);
            if state.reply_menu_target.as_ref() == Some(&target) {
                state.reply_menu_target = None;
            }
            if state.comment_editor_menu.as_ref().is_some_and(|(active, _)| active == &target) {
                state.comment_editor_menu = None;
            }
        }
        Event::EditComment(target, action)
            if !task.archived
                && !task.deleted
                && state.posting_comment.as_ref() != Some(&target) =>
        {
            if let Some(draft) = state.comment_drafts.get_mut(&target) {
                if action.is_edit() {
                    draft.comment_id = None;
                }
                draft.body.perform(action);
            }
        }
        Event::OpenCommentEditorMenu(target, point)
            if !task.archived
                && !task.deleted
                && state.posting_comment.as_ref() != Some(&target)
                && state.comment_target_exists(&target)
                && state.comment_drafts.contains_key(&target) =>
        {
            let editor_id = target.editor_id();
            state.reply_menu_target = None;
            state.comment_editor_menu = Some((target, point));
            return focus_editor_task(&editor_id);
        }
        Event::CommentEditorMenu(target, action)
            if state.comment_editor_menu.as_ref().is_some_and(|(active, _)| active == &target) =>
        {
            state.comment_editor_menu = None;
            if task.archived
                || task.deleted
                || state.posting_comment.as_ref() == Some(&target)
                || !state.comment_target_exists(&target)
            {
                return Task::none();
            }
            let Some(draft) = state.comment_drafts.get_mut(&target) else { return Task::none() };
            let editor_id = target.editor_id();
            let (outcome, task) = match action {
                CommentEditorMenuAction::Close => return Task::none(),
                CommentEditorMenuAction::Copy => selection_copy_task(&draft.body, &editor_id),
                CommentEditorMenuAction::Cut => selection_cut_task(&mut draft.body, &editor_id),
                CommentEditorMenuAction::Delete => selection_delete_task(&mut draft.body, &editor_id),
                CommentEditorMenuAction::Paste => {
                    return start_detail_paste(app, AttachmentPasteTarget::Comment(target));
                }
            };
            if matches!(outcome, SelectionActionOutcome::Cut | SelectionActionOutcome::Deleted) {
                draft.comment_id = None;
            }
            return task;
        }
        Event::PasteCommentText(target, request, text) => {
            let editable = !task.archived
                && !task.deleted
                && state.posting_comment.as_ref() != Some(&target)
                && state.comment_target_exists(&target);
            if let Some(draft) = state.comment_drafts.get_mut(&target)
                && draft.pending_paste == Some(request)
            {
                draft.pending_paste = None;
                if editable && !text.is_empty() {
                    draft.comment_id = None;
                    draft.body.perform(paste_action(text));
                }
            }
        }
        Event::RemoveCommentAttachment(target, file_id) if !state.write_pending() => {
            if let Some(draft) = state.comment_drafts.get_mut(&target)
                && let Some(index) = draft.file_ids.iter().position(|id| id == &file_id)
            {
                draft.file_ids.remove(index);
                draft.comment_id = None;
            }
        }
        Event::ReplyOptions(target, action) if !task.archived && !task.deleted => {
            return reply::update(app, target, action);
        }
        Event::ToggleReplyMenu(target)
            if !task.archived
                && !task.deleted
                && state.posting_comment.as_ref() != Some(&target)
                && state.comment_target_exists(&target)
                && state.comment_drafts.contains_key(&target) =>
        {
            state.comment_editor_menu = None;
            let open = state.reply_menu_target.as_ref() != Some(&target);
            state.close_reply_popups();
            if open {
                state.reply_menu_target = Some(target.clone());
                return reply::refresh_selected_session(app, target);
            }
        }
        Event::CloseReplyMenu => state.reply_menu_target = None,
        Event::SelectReplyMode(target, mode)
            if !task.archived
                && !task.deleted
                && state.reply_menu_target.as_ref() == Some(&target)
                && state.posting_comment.as_ref() != Some(&target)
                && state.comment_target_exists(&target) =>
        {
            let Some(draft) = state.comment_drafts.get(&target) else { return Task::none() };
            if mode.is_some_and(|mode| !state.reply_mode_allowed(draft, mode)) {
                return Task::none();
            }
            let delivery = match mode {
                None => CommentDelivery::CommentOnly,
                Some(AgentSchedulerTaskReplyMode::Restart) => {
                    let Some(id) = state.reply_session(draft).1 else { return Task::none() };
                    CommentDelivery::Restart(id.to_owned())
                }
                Some(_) => CommentDelivery::Agent,
            };
            state.reply_menu_target = None;
            if let Some(draft) = state.comment_drafts.get_mut(&target) {
                if delivery == CommentDelivery::CommentOnly {
                    draft.reply.close_popups();
                }
                if draft.delivery != delivery {
                    draft.comment_id = None;
                    draft.delivery = delivery;
                }
            }
            return app.remember_task_comment_delivery(mode.is_none());
        }
        Event::PostComment(target)
            if !task.archived
                && !task.deleted
                && state.comment_target_exists(&target)
                && state.comment_drafts.get(&target).is_some_and(|draft| state.can_post(draft)) =>
        {
            let draft = &state.comment_drafts[&target];
            let delivery = state.comment_delivery(draft);
            if delivery.is_some() && (draft.reply.session_id.is_some() || draft.reply.native_scope.is_some())
                && (draft.reply.native_scope.is_none() || draft.reply.native_scope != posting_scope)
            {
                return app.show_localized_toast(crate::app::state::ToastKind::Error,
                    "回复的智能体、模型或引用不可用。", vec![]);
            }
            if delivery.as_ref().is_some_and(|delivery| delivery.execution.is_some() || delivery.session_id.is_some())
                && draft.reply.scope.as_ref() != Some(&desktop_config::config_desktop::preferences_scope(
                    &crate::app::config::gateway_client_endpoint(),
                ))
            {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "回复的智能体、模型或引用不可用。",
                    vec![],
                );
            }
            let Some(draft) = state.comment_drafts.get_mut(&target) else { return Task::none() };
            let id = match &draft.comment_id {
                Some(id) => id.clone(),
                None => match ordered_id::ascending(ordered_id::Prefix::Message, None) {
                    Ok(id) => id,
                    Err(error) => return app.show_error_toast(error.to_string()),
                },
            };
            draft.comment_id = Some(id.clone());
            let change = Change::Comment {
                id,
                reply_to: match &target {
                    CommentTarget::Task => None,
                    CommentTarget::Reply(parent) => Some(parent.clone()),
                },
                body: draft.body.text(),
                attachments: Vec::new(),
                file_ids: draft.file_ids.clone(),
                delivery,
            };
            state.reply_menu_target = None;
            state.comment_editor_menu = None;
            state.posting_comment = Some(target);
            return request(app, Operation::PostComment, Some(change));
        }
        Event::EditField(None) if state.title_color_input.is_some() && !state.write_pending() => {
            return dismiss_title_color(state);
        }
        Event::EditField(None)
            if !state.write_pending()
                || matches!(state.editor, Some(Field::Sidebar | Field::Followers)) =>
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
            state.inline_title_original = None;
            state.sidebar_drag = None;
        }
        Event::EditField(Some(Field::Followers))
            if !state.write_pending() && !task.deleted && state.data.is_some() =>
        {
            state.editor = Some(Field::Followers);
            state.toolbar = None;
            state.input.clear();
            state.property_id = None;
            return iced::widget::operation::focus(PROPERTY_INPUT_ID);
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
        Event::SetTaskFlag(value) if !state.write_pending() && !task.deleted => {
            close_property_picker(state);
            let keep_workflow_menu = matches!(value, TaskFlagValue::Archive(_))
                && state.toolbar_anchor == ToolbarAnchor::Workflow
                && state.toolbar.is_some();
            state.toolbar = keep_workflow_menu.then_some(ToolbarPage::Actions);
            if value.field().value(task) == value {
                return Task::none();
            }
            let request = next_agent_scheduler_status_generation();
            state.request = Some((request, Operation::SaveTaskFlag));
            let project_path = state.project.clone();
            let reply_project = project_path.clone();
            let task_id = task.id.clone();
            return Task::perform(
                async move { persist_detail_task_flag_via_gateway(&project_path, &task_id, value).await },
                move |result| TaskBoardMessage::Detail(Event::TaskFlagSaved {
                    project_path: reply_project.clone(), request, value, result,
                }).into(),
            );
        }
        Event::EditField(Some(field @ (Field::Title | Field::InlineTitle)))
            if (!state.write_pending()
                || state.request.is_some_and(|(_, operation)| operation == Operation::Load))
                && !task.archived && !task.deleted =>
        {
            state.toolbar = None;
            state.editor = Some(field);
            state.input = if task.description.trim().is_empty() {
                desktop_task_board::board::task_title(task)
            } else {
                task.description.trim().to_owned()
            };
            state.inline_title_original = (field == Field::InlineTitle).then(|| state.input.clone());
            return iced::widget::operation::focus(TITLE_INPUT_ID)
                .chain(iced::widget::operation::select_all(TITLE_INPUT_ID));
        }
        Event::InlineTitleBlurred
            if state.editor == Some(Field::InlineTitle)
                && state.inline_title_original.as_ref() == Some(&state.input)
                && state.request.is_none_or(|(_, operation)| operation != Operation::Rename) =>
        {
            close_property_picker(state);
        }
        Event::EditField(Some(Field::Delete)) if !state.write_pending() && !task.deleted => {
            state.toolbar = None;
            state.title_color_input = None;
            state.editor = Some(Field::Delete);
        }
        Event::ShowTitleColor(true) if !state.write_pending() && !task.archived && !task.deleted => {
            state.toolbar = None;
            if !matches!(state.editor, Some(Field::Title | Field::InlineTitle)) {
                close_property_picker(state);
            }
            state.title_color_input = Some(
                crate::app::views::task_board::title_color::draft_value(task.title_color),
            );
        }
        Event::ShowTitleColor(false) if !state.write_pending() => {
            return dismiss_title_color(state);
        }
        Event::TitleColorInput(value) if !state.write_pending() => {
            if let Some(input) = state.title_color_input.as_mut() {
                *input = value;
            }
        }
        Event::SetTitleColor(color)
            if state.title_color_input.is_some()
                && !state.write_pending()
                && !task.archived
                && !task.deleted =>
        {
            if color.is_some() {
                state.title_color_input = Some(
                    crate::app::views::task_board::title_color::draft_value(color),
                );
            }
            return save_title_color(app, color);
        }
        Event::EditField(Some(field @ Field::Flag(_)))
            if !state.write_pending() && !task.deleted =>
        {
            state.toolbar = None;
            state.phase_picker_open = false;
            state.editor = Some(field);
            state.input.clear();
            state.property_id = None;
        }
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
            if let Some(Field::Versions(version_field)) = field {
                state.release_status = version_field.initial_status();
            }
            state.property_id = None;
            state.calendar_month = state.input.parse().ok();
            if matches!(
                field,
                Some(Field::TaskType | Field::Status | Field::Assignee | Field::Priority | Field::Labels | Field::Versions(_) | Field::Modules)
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
        Event::ClearModules
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && !task.module_ids.is_empty() =>
        {
            return save_modules(app, Vec::new(), None);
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
        Event::PickReleaseStatus(status) if matches!(state.editor, Some(Field::Versions(_))) => {
            state.release_status = status;
        }
        Event::CreateRelease
            if matches!(state.editor, Some(Field::Versions(_))) && !state.write_pending()
                && !task.archived && !task.deleted && app.task_board.task_release_save_in_progress.is_none() =>
        {
            use crate::app::components::system_settings::task_settings::releases;
            if releases::can_create(&app.task_board.task_releases, &state.input) {
                let name = state.input.trim().to_owned();
                let task_id = task.id.clone();
                let Some(Field::Versions(field)) = state.editor else { return Task::none() };
                state.editor = Some(Field::ReleaseDefinition(field));
                return releases::update(app, releases::Event::NewForTask { name, task_id });
            }
        }
        Event::ReleaseCreated { task_id, release_id, field } if task.id == task_id => {
            return update(app, Event::SetRelease { field, id: release_id, selected: true });
        }
        Event::SetRelease { field, id, selected }
            if !state.write_pending() && !task.archived && !task.deleted
                && task.version_ids(field).contains(&id) != selected =>
        {
            if selected && !app.task_board.task_releases.iter().any(|release| {
                release.definition.id == id && !release.definition.archived
            }) {
                return Task::none();
            }
            return save_releases(app, field, vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection::Set {
                release_id: id, selected,
            });
        }
        Event::ClearReleases(field) if !state.write_pending() && !task.archived && !task.deleted
            && !task.version_ids(field).is_empty() =>
        {
            return save_releases(app, field, vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection::Clear);
        }
        Event::CreateModule
            if state.editor == Some(Field::Modules)
                && !state.write_pending()
                && app.task_board.task_module_save_in_progress.is_none()
                && !task.archived
                && !task.deleted =>
        {
            use crate::app::components::system_settings::task_settings::modules;
            let name = state.input.trim().to_owned();
            if !name.is_empty() {
                let task_id = task.id.clone();
                state.editor = Some(Field::ModuleDefinition);
                return modules::update(app, modules::Event::NewForTask { name, task_id });
            }
        }
        Event::SetModule { id, selected }
            if !state.write_pending()
                && !task.archived
                && !task.deleted
                && task.module_ids.contains(&id) != selected =>
        {
            let mut module_ids = task.module_ids.clone();
            if selected {
                if !app.task_board.task_modules.iter().any(|module| module.definition.id == id && !module.definition.archived)
                {
                    return Task::none();
                }
                module_ids.push(id.clone());
            } else {
                module_ids.retain(|module_id| module_id != &id);
            }
            return save_modules(app, module_ids, Some((id, selected)));
        }
        Event::ModuleCreated { task_id, module_id }
            if state.editor == Some(Field::ModuleDefinition)
                && task.id == task_id
                && !task.archived
                && !task.deleted =>
        {
            state.editor = Some(Field::Modules);
            state.input.clear();
            let save = update(app, Event::SetModule { id: module_id, selected: true });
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
            shift_calendar(state, offset);
        }
        Event::SetTaskType(task_type)
            if state.editor == Some(Field::TaskType)
                && !state.write_pending()
                && !task.archived
                && !task.deleted =>
        {
            if state.data.as_ref().map_or(task.task_type, |detail| detail.task_type) == task_type {
                close_property_picker(state);
                state.toolbar = None;
                return Task::none();
            }
            return save_task_type(app, task_type);
        }
        Event::PickStatus(new_status)
            if !state.write_pending() && !task.archived && !task.deleted =>
        {
            let Some(workflow) = app.task_board.task_board_settings.workflow() else {
                return Task::none();
            };
            if !workflow.selectable_statuses().any(|definition| definition.status == new_status) {
                return Task::none();
            }
            close_property_picker(state);
            state.toolbar = None;
            if task.status == new_status {
                return Task::none();
            }
            let request = next_agent_scheduler_status_generation();
            state.request = Some((request, Operation::SaveTaskStatus));
            let path = state.project.clone();
            let reply_project = path.clone();
            let task_id = task.id.clone();
            let workflow_id = workflow.id().to_owned();
            return Task::perform(
                async move {
                    move_task_status_via_gateway(&path, &task_id, new_status, &workflow_id, None).await
                },
                move |result| TaskBoardMessage::Detail(Event::TaskStatusSaved {
                    project_path: reply_project.clone(), request, status: new_status, result,
                }).into(),
            );
        }
        Event::FieldInput(value)
            if !state.write_pending()
                && (state.editor.is_some()
                    || matches!(
                        state.toolbar,
                        Some(ToolbarPage::Parent | ToolbarPage::Child | ToolbarPage::Duplicate)
                    )) =>
        {
            state.input = value;
        }
        Event::SaveField | Event::ClearField | Event::PickField(_, _)
            if !state.write_pending()
                && state.title_color_input.is_none()
                && !task.archived
                && !task.deleted =>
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
                Some(Field::Title | Field::InlineTitle) if !clearing && !value.is_empty() => {
                    let title = value.to_owned();
                    return rename(app, title);
                }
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
                    Field::TaskType
                        | Field::Status
                        | Field::Assignee
                        | Field::Followers
                        | Field::Priority
                        | Field::StartDate
                        | Field::DueDate
                        | Field::Flag(_)
                        | Field::Labels
                        | Field::Versions(_)
                        | Field::Modules
                        | Field::Properties
                        | Field::Custom
                )
            );
            if picker_open && state.write_pending() {
                return Task::none();
            }
            state.properties_collapsed = !state.properties_collapsed;
            state.phase_picker_open = false;
            if state.properties_collapsed && picker_open {
                return update(app, Event::EditField(None));
            }
        }
        Event::ToggleQuickActions => {
            state.quick_actions_collapsed = !state.quick_actions_collapsed;
        }
        Event::ToggleDetails => state.details_collapsed = !state.details_collapsed,
        Event::SelectActivityTab(tab) => {
            if state.activity_tab != tab {
                state.activity_tab = tab;
                state.thread_menu = None;
                state.reaction_picker = None;
                state.attachment_menu = None;
                state.reply_menu_target = None;
            }
        }
        Event::SetActivityNewestFirst(newest_first) => {
            app.task_board.detail_activity_newest_first = newest_first;
            return app.save_desktop_preference(ACTIVITY_NEWEST_FIRST_PREF_KEY, newest_first.into());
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
    state.inline_title_original = None;
}

fn dismiss_title_color(state: &mut State) -> Task<Message> {
    if state.title_color_input.take().is_some()
        && matches!(state.editor, Some(Field::Title | Field::InlineTitle))
    {
        iced::widget::operation::focus(TITLE_INPUT_ID)
    } else {
        Task::none()
    }
}

fn persist_sidebar(app: &mut App) -> Task<Message> {
    app.save_desktop_preference(SIDEBAR_PREFS_KEY, serde_json::json!(app.task_board.detail_sidebar))
}

fn save_releases(
    app: &mut App,
    field: desktop_task_model::TaskVersionField,
    selection: vw_api_agent_scheduler::AgentSchedulerTaskReleaseSelection,
) -> Task<Message> {
    let board = &mut app.task_board;
    if board.task_release_save_in_progress.is_some() {
        return Task::none();
    }
    let project_path = board.detail.project.clone();
    let task_id = board.detail.task_id.clone();
    let generation = next_agent_scheduler_status_generation();
    board.task_release_save_in_progress = Some(generation);

    let result_path = project_path.clone();
    let result_task_id = task_id.clone();
    Task::perform(
        async move {
            persist_task_releases_via_gateway(&project_path, &task_id, field, selection).await
        },
        move |result| {
            TaskBoardMessage::EditingTaskReleasesSaved {
                field,
                project_path: result_path.clone(),
                task_id: result_task_id.clone(),
                generation,
                result,
            }
            .into()
        },
    )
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

fn save_modules(
    app: &mut App,
    module_ids: Vec<String>,
    change: Option<(String, bool)>,
) -> Task<Message> {
    use vw_api_agent_scheduler::AgentSchedulerTaskMetadataPatchDto;
    let board = &mut app.task_board;
    if board.task_module_save_in_progress.is_some() {
        return Task::none();
    }
    let project_path = board.detail.project.clone();
    let task_id = board.detail.task_id.clone();
    let generation = next_agent_scheduler_status_generation();
    let patch = match change {
        Some(change) => AgentSchedulerTaskMetadataPatchDto {
            module_changes: [change].into(),
            ..Default::default()
        },
        None => AgentSchedulerTaskMetadataPatchDto {
            module_ids: Some(Vec::new()),
            ..Default::default()
        },
    };
    board.task_board_draft.module_ids = Some(module_ids);
    board.task_module_save_in_progress = Some(generation);

    let result_path = project_path.clone();
    let result_task_id = task_id.clone();
    Task::perform(
        async move { persist_task_modules_via_gateway(&project_path, &task_id, patch).await },
        move |result| {
            TaskBoardMessage::EditingTaskModulesSaved {
                project_path: result_path.clone(),
                task_id: result_task_id.clone(),
                generation,
                result,
            }
            .into()
        },
    )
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

fn shift_calendar(state: &mut State, offset: i32) {
    use chrono::{Datelike, Local, Months};
    let date = state.calendar_month.unwrap_or_else(|| Local::now().date_naive());
    let month = date.with_day(1).unwrap_or(date);
    let step = Months::new(offset.unsigned_abs());
    state.calendar_month =
        if offset < 0 { month.checked_sub_months(step) } else { month.checked_add_months(step) }
            .or(Some(month));
}

fn request(app: &mut App, operation: Operation, change: Option<Change>) -> Task<Message> {
    request_to(app, operation, change, None)
}

fn request_to(
    app: &mut App,
    operation: Operation,
    change: Option<Change>,
    target: Option<String>,
) -> Task<Message> {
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
                    let id = target.as_deref().unwrap_or(&task_id);
                    let detail =
                        client.agent_scheduler_change_task_detail(&scope, id, &change).await?;
                    if target.is_some() {
                        client.agent_scheduler_task_detail(&scope, &task_id).await
                    } else {
                        Ok(detail)
                    }
                }
                None => client.agent_scheduler_task_detail(&scope, &task_id).await,
            }
        },
        move |result| TaskBoardMessage::Detail(Event::Loaded { request, result }).into(),
    )
}

fn save_prompt(app: &mut App, prompt: String) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let request = next_agent_scheduler_status_generation();
    state.request = Some((request, Operation::SavePrompt));
    let (path, task_id) = (state.project.clone(), state.task_id.clone());
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            let result = client
                .agent_scheduler_update_task_metadata(
                    &scope,
                    &task_id,
                    &AgentSchedulerTaskMetadataUpdateRequest {
                        patch: AgentSchedulerTaskMetadataPatchDto {
                            prompt: Some(prompt),
                            ..Default::default()
                        },
                        reason: None,
                    },
                )
                .await?;
            Ok(result.task.prompt)
        },
        move |result| TaskBoardMessage::Detail(Event::PromptSaved { request, result }).into(),
    )
}

fn copy_task(app: &mut App) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let request = next_agent_scheduler_status_generation();
    state.request = Some((request, Operation::CopyTask));
    state.toolbar = None;
    let request_id =
        state.copy_request_id.get_or_insert_with(|| desktop_task_model::Task::default().id).clone();
    let (path, task_id) = (state.project.clone(), state.task_id.clone());
    let project_path = path.clone();
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                .agent_scheduler_copy_task(
                    &scope,
                    &task_id,
                    &AgentSchedulerCopyTaskRequest { request_id },
                )
                .await
        },
        move |result| {
            TaskBoardMessage::Detail(Event::TaskCopied {
                project_path: project_path.clone(),
                request,
                result,
            })
            .into()
        },
    )
}

fn finish_copy(
    app: &mut App,
    project_path: String,
    request: u64,
    result: Result<AgentSchedulerCopyTaskResponse, String>,
) -> Task<Message> {
    if !super::task_board_project_matches(app, &project_path) {
        return Task::none();
    }
    let board = &mut app.task_board;
    let state = &mut board.detail;
    let current = state.request == Some((request, Operation::CopyTask));
    if current {
        state.request = None;
        state.reply_poll_generation = request;
    }
    let AgentSchedulerCopyTaskResponse { task_id, tasks } = match result {
        Ok(response) => response,
        Err(error) if current => {
            return Task::batch([poll_replies(state), app.show_error_toast(error)]);
        }
        Err(_) => return Task::none(),
    };
    board.task_board_workflow_generation = next_agent_scheduler_status_generation();
    let refresh = sync_task_board_gateway_snapshot(project_path.clone());
    if !current {
        return refresh;
    }
    for snapshot in tasks {
        let task =
            desktop_task_board::update::projection::task_from_agent_scheduler_snapshot(&snapshot);
        if board.task_board_tasks.iter().any(|existing| existing.id == task.id) {
            continue;
        }
        if let Some(parent) = snapshot.read_model.parent_task_id {
            board.task_parent_ids.insert(task.id.clone(), parent);
        }
        if let Some(phase) = snapshot.read_model.subtask_phase {
            board.task_subtask_phases.insert(task.id.clone(), phase);
        }
        board.task_board_tasks.push(task);
    }
    let open = super::update(app, TaskBoardMessage::OpenTaskDetail { project_path, task_id });
    Task::batch([open, refresh])
}

fn save_task_type(app: &mut App, task_type: desktop_task_model::TaskType) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let request = next_agent_scheduler_status_generation();
    state.request = Some((request, Operation::SaveTaskType));
    let (path, task_id) = (state.project.clone(), state.task_id.clone());
    let (project_path, reply_task_id) = (path.clone(), task_id.clone());
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            let result = client
                .agent_scheduler_update_task_metadata(
                    &scope,
                    &task_id,
                    &AgentSchedulerTaskMetadataUpdateRequest {
                        patch: AgentSchedulerTaskMetadataPatchDto {
                            task_type: Some(task_type),
                            ..Default::default()
                        },
                        reason: Some("更新任务类型".into()),
                    },
                )
                .await?;
            Ok(result.task.read_model.task_type)
        },
        move |result| {
            TaskBoardMessage::Detail(Event::TaskTypeSaved {
                project_path: project_path.clone(),
                task_id: reply_task_id.clone(),
                request,
                result,
            })
            .into()
        },
    )
}

fn rename(app: &mut App, title: String) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let request = next_agent_scheduler_status_generation();
    state.request = Some((request, Operation::Rename));
    let (path, task_id) = (state.project.clone(), state.task_id.clone());
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            let result = client
                .agent_scheduler_update_task_metadata(
                    &scope,
                    &task_id,
                    &AgentSchedulerTaskMetadataUpdateRequest {
                        patch: AgentSchedulerTaskMetadataPatchDto {
                            title: Some(title.clone()),
                            ..Default::default()
                        },
                        reason: None,
                    },
                )
                .await?;
            Ok(result.task.read_model.title.unwrap_or(title))
        },
        move |result| TaskBoardMessage::Detail(Event::Renamed { request, result }).into(),
    )
}

fn save_title_color(app: &mut App, color: Option<[u8; 3]>) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let request = next_agent_scheduler_status_generation();
    state.request = Some((request, Operation::SaveTitleColor));
    let (project_path, task_id) = (state.project.clone(), state.task_id.clone());
    let (reply_project, reply_task_id) = (project_path.clone(), task_id.clone());
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&project_path).await?;
            let client = crate::app::config::gateway_client()?;
            let result = client
                .agent_scheduler_update_task_metadata(
                    &scope,
                    &task_id,
                    &AgentSchedulerTaskMetadataUpdateRequest {
                        patch: AgentSchedulerTaskMetadataPatchDto {
                            title_color: Some(color.map_or(
                                AgentSchedulerTaskTitleColorChange::Clear,
                                AgentSchedulerTaskTitleColorChange::Set,
                            )),
                            ..Default::default()
                        },
                        reason: Some("更新任务标题颜色".into()),
                    },
                )
                .await?;
            Ok(result.task.read_model.title_color)
        },
        move |result| {
            TaskBoardMessage::Detail(Event::TitleColorSaved {
                project_path: reply_project.clone(),
                task_id: reply_task_id.clone(),
                request,
                result,
            })
            .into()
        },
    )
}

fn target_upload_routing(
    target: &AttachmentPasteTarget,
) -> (Option<CommentTarget>, Option<PromptInsertTarget>) {
    match target {
        AttachmentPasteTarget::TaskBody => (None, None),
        AttachmentPasteTarget::PromptModal => (None, Some(PromptInsertTarget::Modal)),
        AttachmentPasteTarget::FormPrompt => (None, Some(PromptInsertTarget::Form)),
        AttachmentPasteTarget::Comment(comment_target) => (Some(comment_target.clone()), None),
    }
}

fn focus_paste_target(app: &App, target: &AttachmentPasteTarget) -> Task<Message> {
    match target {
        AttachmentPasteTarget::TaskBody => Task::none(),
        AttachmentPasteTarget::PromptModal => {
            if app
                .task_board
                .detail
                .prompt_draft
                .as_ref()
                .is_some_and(|draft| draft.preview.is_none())
            {
                iced::widget::operation::focus(PROMPT_EDITOR_ID)
            } else {
                Task::none()
            }
        }
        AttachmentPasteTarget::FormPrompt => {
            if app.task_board.form_prompt.preview.is_none() {
                iced::widget::operation::focus(FORM_PROMPT_EDITOR_ID)
            } else {
                Task::none()
            }
        }
        AttachmentPasteTarget::Comment(comment_target) => {
            iced::widget::operation::focus(comment_target.editor_id())
        }
    }
}

fn detail_paste_target_allowed(app: &App, target: &AttachmentPasteTarget) -> bool {
    let board = &app.task_board;
    let state = &board.detail;
    let Some(task) = board.task_board_viewing_logs.as_ref().filter(|task| task.id == state.task_id)
    else {
        return false;
    };
    if task.archived || task.deleted || state.load_failed || state.data.is_none() {
        return false;
    }
    match target {
        AttachmentPasteTarget::TaskBody => true,
        AttachmentPasteTarget::PromptModal => state.prompt_draft.is_some(),
        AttachmentPasteTarget::FormPrompt => {
            !board.task_board_create_modal_open
                && board.task_board_editing_task_id.as_ref() == Some(&state.task_id)
                && app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(state.project.as_str())
        }
        AttachmentPasteTarget::Comment(comment_target) => {
            state.posting_comment.as_ref() != Some(comment_target)
                && state.comment_target_exists(comment_target)
        }
    }
}

fn queue_detail_drop(
    app: &mut App,
    target: AttachmentPasteTarget,
    path: std::path::PathBuf,
) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (app, target, path);
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !detail_paste_target_allowed(app, &target) {
            return Task::none();
        }
        let mut prepare = Task::none();
        if let AttachmentPasteTarget::Comment(ref comment_target) = target {
            if let CommentTarget::Reply(id) = comment_target {
                app.task_board.detail.collapsed_comment_threads.remove(id);
            }
            if !app.task_board.detail.comment_drafts.contains_key(comment_target) {
                let _ = comment_draft(app, comment_target.clone());
                prepare = reply::ensure_directory(app, comment_target.clone());
            }
        }
        let state = &mut app.task_board.detail;
        state.pending_dropped_uploads.push(PendingAttachmentUpload { target, path });
        if !state.drop_flush_scheduled && !state.write_pending() {
            state.drop_flush_scheduled = true;
            return Task::batch([
                prepare,
                Task::done(TaskBoardMessage::Detail(Event::FlushDroppedAttachments).into()),
            ]);
        }
        prepare
    }
}

fn flush_detail_dropped_uploads(app: &mut App) -> Task<Message> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        Task::none()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.task_board.detail.drop_flush_scheduled = false;
        if app.task_board.detail.write_pending()
            || app.task_board.detail.pending_dropped_uploads.is_empty()
        {
            return Task::none();
        }
        while let Some(first) = app.task_board.detail.pending_dropped_uploads.first() {
            if detail_paste_target_allowed(app, &first.target) {
                break;
            }
            app.task_board.detail.pending_dropped_uploads.remove(0);
        }
        let Some(first_target) =
            app.task_board.detail.pending_dropped_uploads.first().map(|item| item.target.clone())
        else {
            return Task::none();
        };
        let state = &mut app.task_board.detail;
        let split_at = state
            .pending_dropped_uploads
            .iter()
            .position(|item| item.target != first_target)
            .unwrap_or(state.pending_dropped_uploads.len());
        let paths: Vec<std::path::PathBuf> =
            state.pending_dropped_uploads.drain(..split_at).map(|item| item.path).collect();
        let remaining = state.data.as_ref().map_or(0, |detail| {
            vw_api_agent_scheduler::MAX_TASK_ATTACHMENTS.saturating_sub(detail.attachments.len())
        });
        if remaining == 0 {
            state.pending_dropped_uploads.clear();
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "每个任务最多添加 100 个附件",
                vec![],
            );
        }
        state.toolbar = None;
        state.reaction_picker = None;
        state.thread_menu = None;
        state.reply_menu_target = None;
        let (comment_target, prompt_insert) = target_upload_routing(&first_target);
        let request = next_agent_scheduler_status_generation();
        state.request = Some((request, Operation::UploadAttachment));
        let project = state.project.clone();
        let task_id = state.task_id.clone();
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        attachments::upload_paths(
            project,
            task_id,
            comment_target,
            prompt_insert,
            paths,
            remaining,
            request,
            i18n,
        )
    }
}

fn start_detail_paste(app: &mut App, target: AttachmentPasteTarget) -> Task<Message> {
    start_routed_paste(app, target.clone(), Some(target))
}

fn start_routed_paste(
    app: &mut App,
    target: AttachmentPasteTarget,
    editor: Option<AttachmentPasteTarget>,
) -> Task<Message> {
    if editor.as_ref().is_some_and(|target| !detail_paste_target_allowed(app, target))
        || app.task_board.detail.write_pending()
        || app.task_board.detail.pending_paste.is_some()
        || !detail_paste_target_allowed(app, &target)
    {
        return Task::none();
    }
    match &target {
        AttachmentPasteTarget::PromptModal => {
            if !app
                .task_board
                .detail
                .prompt_draft
                .as_ref()
                .is_some_and(|draft| draft.preview.is_none())
            {
                return Task::none();
            }
        }
        AttachmentPasteTarget::FormPrompt => {
            if app.task_board.form_prompt.preview.is_some() {
                return Task::none();
            }
        }
        AttachmentPasteTarget::TaskBody | AttachmentPasteTarget::Comment(_) => {}
    }

    let board = &mut app.task_board;
    board.detail.toolbar = None;
    board.detail.comment_editor_menu = None;
    board.detail.reply_menu_target = None;
    if let Some(draft) = board.detail.prompt_draft.as_mut() {
        draft.toolbar_menu = None;
        close_menu(&mut draft.context_menu.menu);
    }
    if matches!(&target, AttachmentPasteTarget::FormPrompt) {
        board.form_prompt.toolbar_menu = None;
        close_menu(&mut board.form_prompt.context_menu.menu);
    }
    let request = next_agent_scheduler_status_generation();
    board.detail.pending_paste = Some((request, target.clone()));
    if let AttachmentPasteTarget::Comment(ref comment_target) = target
        && let Some(draft) = board.detail.comment_drafts.get_mut(comment_target)
    {
        draft.pending_paste = Some(request);
    }

    #[cfg(target_arch = "wasm32")]
    {
        let paste_target = target.clone();
        if matches!(target, AttachmentPasteTarget::TaskBody) {
            board.detail.pending_paste = None;
            return Task::none();
        }
        iced::clipboard::read().map(move |content| {
            let outcome = match content {
                Some(text) if !text.is_empty() => {
                    desktop_task_board::creation::PasteOutcome::Text(text)
                }
                _ => desktop_task_board::creation::PasteOutcome::Empty,
            };
            TaskBoardMessage::Detail(Event::PasteResolved {
                request,
                target: paste_target.clone(),
                editor: editor.clone(),
                outcome,
            })
            .into()
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let existing_names: Vec<String> = board
            .detail
            .data
            .as_ref()
            .map(|detail| detail.attachments.iter().map(|item| item.name.clone()).collect())
            .unwrap_or_default();
        let remaining = board.detail.data.as_ref().map_or(0, |detail| {
            vw_api_agent_scheduler::MAX_TASK_ATTACHMENTS.saturating_sub(detail.attachments.len())
        });
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    super::creation::attachments::read_clipboard_for_attachments(
                        Vec::new(),
                        existing_names,
                        remaining,
                        i18n,
                    )
                })
                .await
                .unwrap_or_else(|_| {
                    desktop_task_board::creation::PasteOutcome::Error(
                        i18n.__("无法读取附件").to_owned(),
                    )
                })
            },
            move |outcome| {
                TaskBoardMessage::Detail(Event::PasteResolved {
                    request,
                    editor: editor.clone(),
                    target: target.clone(),
                    outcome,
                })
                .into()
            },
        )
    }
}

fn apply_detail_paste(
    app: &mut App,
    request: u64,
    target: AttachmentPasteTarget,
    editor: Option<AttachmentPasteTarget>,
    outcome: desktop_task_board::creation::PasteOutcome,
) -> Task<Message> {
    use desktop_task_board::creation::PasteOutcome;

    let matches_request = app.task_board.detail.pending_paste.as_ref().is_some_and(
        |(pending_req, pending_target)| *pending_req == request && pending_target == &target,
    );
    if !matches_request {
        return Task::none();
    }
    app.task_board.detail.pending_paste = None;
    if let AttachmentPasteTarget::Comment(ref comment_target) = target
        && let Some(draft) = app.task_board.detail.comment_drafts.get_mut(comment_target)
        && draft.pending_paste == Some(request)
    {
        draft.pending_paste = None;
    }

    // Files follow the drop zone under the pointer. Text stays in the focused editor.
    let target = if matches!(&outcome, PasteOutcome::Text(_)) {
        let Some(editor) = editor else { return Task::none() };
        editor
    } else {
        target
    };
    if app.task_board.detail.write_pending() || !detail_paste_target_allowed(app, &target) {
        return Task::none();
    }

    match outcome {
        PasteOutcome::Attachments { files, failures } => {
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (files, failures);
                Task::none()
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                if files.is_empty() {
                    let toast = match failures.first() {
                        Some(error) => app.show_error_toast(error.clone()),
                        None => app.show_localized_toast(
                            crate::app::state::ToastKind::Error,
                            "无法读取附件",
                            vec![],
                        ),
                    };
                    return Task::batch([toast, focus_paste_target(app, &target)]);
                }
                let mut prepare = Task::none();
                if let AttachmentPasteTarget::Comment(ref comment_target) = target {
                    if let CommentTarget::Reply(id) = comment_target {
                        app.task_board.detail.collapsed_comment_threads.remove(id);
                    }
                    if !app.task_board.detail.comment_drafts.contains_key(comment_target) {
                        let _ = comment_draft(app, comment_target.clone());
                        prepare = reply::ensure_directory(app, comment_target.clone());
                    }
                }
                let state = &mut app.task_board.detail;
                let remaining = state.data.as_ref().map_or(0, |detail| {
                    vw_api_agent_scheduler::MAX_TASK_ATTACHMENTS
                        .saturating_sub(detail.attachments.len())
                });
                if files.len() > remaining {
                    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
                    let error = if remaining == 0 {
                        i18n.__("每个任务最多添加 100 个附件").to_owned()
                    } else {
                        i18n.sprintf(
                            "此任务还可添加 %u 个附件，请减少选择数量。",
                            &[remaining.into()],
                        )
                    };
                    return Task::batch([
                        prepare,
                        app.show_error_toast(error),
                        focus_paste_target(app, &target),
                    ]);
                }
                let (comment_target, prompt_insert) = target_upload_routing(&target);
                let upload_request = next_agent_scheduler_status_generation();
                state.request = Some((upload_request, Operation::UploadAttachment));
                let project = state.project.clone();
                let task_id = state.task_id.clone();
                let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
                Task::batch([
                    prepare,
                    attachments::upload_drafts(
                        project,
                        task_id,
                        comment_target,
                        prompt_insert,
                        files,
                        failures,
                        remaining,
                        upload_request,
                        i18n,
                    ),
                ])
            }
        }
        PasteOutcome::Text(text) => {
            match &target {
                AttachmentPasteTarget::TaskBody => return Task::none(),
                AttachmentPasteTarget::PromptModal => {
                    if let Some(draft) = app
                        .task_board
                        .detail
                        .prompt_draft
                        .as_mut()
                        .filter(|draft| draft.preview.is_none())
                    {
                        super::form_prompt::edit(&mut draft.history, &mut draft.body, paste_action(text));
                    }
                }
                AttachmentPasteTarget::FormPrompt => {
                    let board = &mut app.task_board;
                    if board.form_prompt.preview.is_none() {
                        super::form_prompt::edit(
                            &mut board.form_prompt.history,
                            &mut board.task_board_prompt_editor,
                            paste_action(text),
                        );
                        board.task_board_draft.prompt = board.task_board_prompt_editor.text();
                    }
                }
                AttachmentPasteTarget::Comment(comment_target) => {
                    if let Some(draft) =
                        app.task_board.detail.comment_drafts.get_mut(comment_target)
                    {
                        draft.comment_id = None;
                        draft.body.perform(paste_action(text));
                    }
                }
            }
            focus_paste_target(app, &target)
        }
        PasteOutcome::Empty => Task::none(),
        PasteOutcome::Error(error) => {
            Task::batch([app.show_error_toast(error), focus_paste_target(app, &target)])
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "detail_attachments_tests.rs"]
mod detail_attachments_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "detail_prompt_tests.rs"]
mod detail_prompt_tests;
