use super::{App, Message, TaskBoardMessage, submit_agent_scheduler_bulk_command};
use desktop_session::message::chat::native::NativeScope;
use desktop_task_board::draft::{NativeEditor, independent_native_backend};
use desktop_task_model::{Task, TaskStatus};

fn scope(app: &App, task: &Task) -> Option<NativeScope> {
    if task.deleted
        || task.archived
        || matches!(task.status, TaskStatus::Running | TaskStatus::Pending)
    {
        return None;
    }
    let backend = independent_native_backend(task)?;
    let profile =
        crate::app::message::chat::input::task_mode::profile(app, backend, task.agent.as_deref())?;
    let mut scope = NativeScope::draft(
        &crate::app::config::gateway_client_endpoint(),
        app.main_window_id,
        task.id.clone(),
        None,
        Some(app.resource_tabs.boards.project(&app.navigation_tabs).clone()?),
        profile,
        backend.into(),
    );
    scope.account_generation = app.session_state.gateway_user_generation;
    Some(scope)
}

pub(super) fn editor(app: &App, task: &Task) -> Option<NativeEditor> {
    Some(NativeEditor::new(task, scope(app, task)?))
}

fn current(app: &App) -> Option<(&Task, NativeScope)> {
    let board = &app.task_board;
    let id = board.task_board_editing_task_id.as_ref()?;
    let task = board.task_board_tasks.iter().find(|task| &task.id == id)?;
    let scope = scope(app, task)?;
    let editor = board.native_editor.as_ref()?;
    (scope == editor.scope && editor.original == task.acp_native_selection).then_some((task, scope))
}

pub(super) fn prepare_save(app: &mut App) -> bool {
    let board = &mut app.task_board;
    board.task_board_draft.acp_native_selection = None;
    let Some(editor) = &board.native_editor else { return true };
    if editor.picker.native_pending() {
        return false;
    }
    let value = editor.picker.acp_native_selection().cloned();
    if value == editor.original {
        return true;
    }
    if !editor.picker.can_submit(NativeEditor::context(&editor.scope.backend))
        || current(app).is_none()
    {
        return false;
    }
    app.task_board.task_board_draft.acp_native_selection = Some(value);
    true
}

pub(super) fn update(app: &mut App, message: TaskBoardMessage) -> iced::Task<Message> {
    let Some((source, scope)) = current(app) else { return iced::Task::none() };
    let context = NativeEditor::context(&scope.backend);
    match message {
        TaskBoardMessage::EditNative(id, action) if id == source.id => {
            let Some(editor) = &mut app.task_board.native_editor else { return iced::Task::none() };
            let focus = editor.picker.update(context, "edit-task-native", action);
            let request = editor
                .picker
                .native_task(scope, crate::app::gateway_client())
                .map(|reply| Message::TaskBoard(Box::new(TaskBoardMessage::EditNativeLoaded(reply))));
            return iced::Task::batch([focus, request]);
        }
        TaskBoardMessage::EditNativeLoaded(reply) => {
            if let Some(editor) = &mut app.task_board.native_editor {
                editor.picker.finish_native(&scope, reply);
            }
        }
        TaskBoardMessage::ApplyNativeToSelected(id) if id == source.id => {
            let board = &app.task_board;
            let Some(editor) = &board.native_editor else { return iced::Task::none() };
            let selected = &board.task_board_selected_tasks;
            if !editor.picker.can_submit(context) || !selected.contains(&id) || selected.len() < 2 {
                return iced::Task::none();
            }
            let tasks = board
                .task_board_tasks
                .iter()
                .filter(|t| selected.contains(&t.id))
                .cloned()
                .collect::<Vec<_>>();
            let commands = desktop_task_board::bulk::native_selection_commands(
                &tasks,
                source,
                editor.picker.acp_native_selection().cloned(),
            );
            let Some(path) = scope.directory else { return iced::Task::none() };
            return iced::Task::perform(
                async move {
                    submit_agent_scheduler_bulk_command(&path, commands, "应用到已选的同执行者任务")
                        .await
                },
                |result| Message::TaskBoard(Box::new(TaskBoardMessage::BulkActionCompleted(result))),
            );
        }
        _ => {}
    }
    iced::Task::none()
}

pub(super) fn refresh(app: &mut App) {
    if current(app).is_some() {
        return;
    }
    let board = &app.task_board;
    let next = board
        .task_board_editing_task_id
        .as_ref()
        .and_then(|id| board.task_board_tasks.iter().find(|task| &task.id == id))
        .and_then(|task| editor(app, task));
    app.task_board.native_editor = next;
}
