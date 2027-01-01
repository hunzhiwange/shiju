use super::{
    next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope_with_client,
    sync_task_board_gateway_snapshot,
};
use crate::app::{App, Message, message::TaskBoardMessage};
use desktop_i18n::I18n;
use desktop_task_board::import::{Catalog, requests};
use iced::{Task, futures::SinkExt, widget::text_editor};

fn error(app: &mut App, message: String) -> Task<Message> {
    app.task_board.import.feedback = Some(Err(message.clone()));
    app.push_notification(message.clone());
    app.show_error_toast(message)
}

pub(super) fn update(app: &mut App, message: TaskBoardMessage) -> Task<Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let board = &mut app.task_board;
    if !board.task_board_create_modal_open
        || !board.task_board_is_import_mode
        || board.import.pending.is_some()
    {
        return Task::none();
    }
    match message {
        TaskBoardMessage::ReloadImportCatalog => {
            if let Some(project) = board.create.project_path.clone()
                && board.create.candidates_error.is_some()
                && !board.create.candidates_loading
            {
                return super::creation::load_project(app, project);
            }
        }
        TaskBoardMessage::ImportExample(action) => {
            let empty = board.task_board_import_editor.is_empty();
            if board.import.update_example(action, empty) {
                let example = board.import.example(Catalog::for_board(board), i18n);
                board.task_board_import_editor = text_editor::Content::with_text(&example);
                board.import.generated = true;
                board.import.feedback = None;
            }
        }
        TaskBoardMessage::ImportEditorAction(action) => {
            if action.is_edit() {
                board.import.generated = false;
                board.import.feedback = None;
            }
            board.task_board_import_editor.perform(action);
        }
        TaskBoardMessage::ClearImportEditor => {
            board.import.retry = None;
            board.task_board_import_editor = text_editor::Content::new();
            board.import.generated = false;
            board.import.feedback = None;
        }
        TaskBoardMessage::ImportFileLoaded(result) => {
            let content = match result {
                Ok(content) => content,
                Err(reason) => return error(app, reason),
            };
            board.task_board_import_editor = text_editor::Content::with_text(&content);
            board.import.generated = false;
            board.import.feedback = None;
            return update(app, TaskBoardMessage::ValidateImport);
        }
        TaskBoardMessage::ValidateImport | TaskBoardMessage::ImportTasksSubmitted => {
            if Catalog::for_board(board).loading {
                return app.show_info_toast(i18n.__("正在加载项目，请稍后再试"));
            }
            if let Some(reason) = board.create.candidates_error.clone() {
                return error(app, reason);
            }
            let content = board.task_board_import_editor.text();
            let mut requests = match requests(&content, Catalog::for_board(board), i18n) {
                Ok(requests) => requests,
                Err(reason) => return error(app, reason),
            };
            let count = requests.len();
            if matches!(message, TaskBoardMessage::ValidateImport) {
                let summary = i18n.sprintf("格式检查通过，共 %u 项", &[count.into()]);
                board.import.feedback = Some(Ok(summary.clone()));
                return app.show_success_toast(summary);
            }
            let Some(project) = board
                .create
                .project_path
                .clone()
                .or_else(|| app.resource_tabs.boards.project(&app.navigation_tabs).clone())
            else {
                return error(app, i18n.__("请选择项目后创建任务").to_owned());
            };
            let generation = next_agent_scheduler_status_generation();
            board.import.pending = Some(generation);
            board.import.feedback = Some(Ok(i18n.sprintf("正在导入 %u 项", &[count.into()])));
            if let Some((path, previous)) = board.import.retry.take()
                && path == project
                && let Some(first) = requests.first_mut()
            {
                *first = super::creation::retry_request(first.clone(), Some(&previous));
            }
            return Task::run(
                iced::stream::channel(2, async move |mut output| {
                    let mut created = 0usize;
                    let mut pending = requests.into_iter().peekable();
                    let result: Result<(), String> = async {
                        let gateway = crate::app::config::gateway_client()?;
                        let scope =
                            resolve_task_board_scheduler_scope_with_client(&gateway, &project)
                                .await?;
                        let client = gateway_scheduler::GatewaySchedulerClient::new(
                            gateway.transport().clone(),
                        );
                        // Preserve input order so the remaining rows can be retried as a single batch.
                        while let Some(request) = pending.peek() {
                            client.agent_scheduler_create_task(&scope, request).await?;
                            let _ = pending.next();
                            created += 1;
                            if created < count {
                                let _ = output
                                    .send(TaskBoardMessage::ImportProgress {
                                        generation,
                                        created,
                                        total: count,
                                    })
                                    .await;
                            }
                        }
                        Ok(())
                    }
                    .await;
                    let _ = output
                        .send(TaskBoardMessage::ImportFinished {
                            generation,
                            project,
                            created,
                            error: result.err(),
                            retry: pending.next().map(Box::new),
                        })
                        .await;
                }),
                |msg| Message::TaskBoard(Box::new(msg)),
            );
        }
        _ => {}
    }
    Task::none()
}

pub(super) fn finish(
    app: &mut App,
    generation: u64,
    project: String,
    created: usize,
    reason: Option<String>,
    retry: Option<Box<vw_api_agent_scheduler::AgentSchedulerCreateTaskRequest>>,
) -> Task<Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let current = app.board_project().as_ref() == Some(&project);
    let board = &mut app.task_board;
    if board.import.pending != Some(generation) {
        return Task::none();
    }
    board.import.pending = None;
    board.import.retry = retry.map(|request| (project.clone(), request));
    let refresh = if current && created > 0 {
        sync_task_board_gateway_snapshot(project)
    } else {
        Task::none()
    };
    let feedback = if let Some(reason) = reason {
        let failure = desktop_task_model::import_item_error(i18n, created + 1, &reason);
        let message = if created > 0
            && let Some(remaining) = desktop_task_model::remaining_import(
                &board.task_board_import_editor.text(),
                created,
            ) {
            board.task_board_import_editor = text_editor::Content::with_text(&remaining);
            board.import.generated = false;
            i18n.sprintf("已导入 %u 项，仅保留未完成项。%s", &[created.into(), failure.into()])
        } else {
            failure
        };
        error(app, message)
    } else {
        board.task_board_import_editor = text_editor::Content::new();
        board.import.generated = false;
        board.import.feedback = None;
        if board.task_board_close_after_create {
            board.task_board_create_modal_open = false;
            board.task_board_is_import_mode = false;
            board.create = Default::default();
        }
        app.show_success_toast(i18n.sprintf("已导入 %u 项任务", &[created.into()]))
    };
    Task::batch([refresh, feedback])
}
