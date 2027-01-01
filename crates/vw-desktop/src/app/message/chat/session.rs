use desktop_session::message::chat::request::MediaOperation;
use desktop_session::message::chat::session::{
    normalize_delegate_agent,
};

use super::ChatMessage;
use super::ForkSessionLoaded;
use super::ForkSessionTarget;

use crate::app::message::TaskBoardMessage;
use crate::app::message::chat::stream;
use crate::app::state::{MAIN_AGENT_KEY, QuickMessageGitCommitAction, SessionToolSelectorTab};
use crate::app::{App, Message, QueueItem, message, models};
use iced::Task;
use ordered_id as id;
use std::sync::Arc;
use std::time::Duration;
use vw_api_acp_model::acp_model_source::AcpModelSource;

pub use desktop_session::message::chat::session::PendingSessionSend;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn run_task_quick_action(
    app: &mut App,
    project_path: String,
    project: vw_api_project::ProjectDto,
    draft: String,
) -> Task<Message> {
    use crate::app::message::task_quick_actions::warning;

    if app.navigation_tabs.project_path.as_deref() != Some(project_path.as_str())
        || app.workspace_state.project_id.as_deref().is_some_and(|id| id != project.id.as_ref())
    {
        return warning(app, "项目已切换，未打开快捷操作草稿");
    }
    let blank = app.session_state.session_runtime_states.get(crate::app::session::EMPTY_SESSION_ID);
    if app.workspace_state.new_session_creating
        || blank.is_some_and(|runtime| {
            !runtime.input_editor.text().is_empty()
                || runtime.parked_input_files.as_ref().is_some_and(|files| !files.is_empty())
        })
        || !app.session_state.files.is_empty()
    {
        return warning(app, "请先处理已有的新会话草稿或附件，再打开任务快捷操作");
    }

    let open = crate::app::message::project::open_session_draft(
        app,
        project_path.clone(),
        project.directory.clone(),
    );
    let matches_project = app.session_state.active_session_id.is_none()
        && app.current_session_runtime_ref()
            .and_then(|runtime| runtime.draft.as_ref())
            .is_some_and(|draft| draft.project_path == project_path && draft.directory == project.directory);
    if !matches_project {
        return warning(app, "无法打开当前项目的会话草稿");
    }
    app.workspace_state.project_id = Some(project.id.as_ref().to_owned());
    app.resource_tabs.boards.workspace_mut(&mut app.task_board).show_task_board = false;
    app.navigation_tabs.screen = crate::app::Screen::Project;
    let fill = super::input::fill_new_chat_draft(app, draft);
    let send = send_current_session_input(app);
    Task::batch([open, fill, send])
}

fn clear_quick_message_handoff_for_request(app: &mut App, request_id: u64) {
    use desktop_session::message::chat::git_handoff::{GitHandoffEffect, clear_for_request};
    if matches!(
        clear_for_request(&mut app.session_state.quick_message_handoff, request_id),
        GitHandoffEffect::ClearCommitInProgress
    ) {
        app.git.git_commit_in_progress = false;
    }
}

fn current_session_directory(app: &App) -> Option<String> {
    app.session_state.active_session_id.as_deref().and_then(|id| app.known_session_directory(id))
}

fn base_tools_for_selection(app: &mut App) -> Vec<String> {
    let started = app.current_session_has_started();
    desktop_session::message::chat::preferences::prepare_tool_selection(
        app.current_session_runtime_mut(),
        started,
    );
    app.session_tool_inventory(&app.current_session_runtime()).base_tools
}

fn dispatch_queue_item(app: &mut App, item: QueueItem) -> Task<Message> {
    use desktop_session::message::chat::lifecycle::{DispatchEffect, dispatch};
    let active = app.session_state.active_session_id.is_some();
    match dispatch(app.current_session_runtime_mut(), item, active) {
        DispatchEffect::None => Task::none(),
        DispatchEffect::StopActive => {
            let Some(session_id) = app.session_state.active_session_id.clone() else {
                return Task::none();
            };
            if let Some(request_id) = app
                .get_session_runtime(&session_id)
                .request_lifecycle
                .active_agent_request
                .as_ref()
                .map(|request| request.id)
            {
                clear_quick_message_handoff_for_request(app, request_id);
            }
            stream::stop_agent_stream(app, &session_id)
        }
        DispatchEffect::Start { item, replaced_request, replace } => {
            if let Some(request_id) = replaced_request {
                clear_quick_message_handoff_for_request(app, request_id);
            }
            if replace {
                app.sync_task_pet_from_runtime();
                app.popover_visibility.send_mode = false;
            }
            start(app, item, false)
        }
    }
}

fn selection_message(
    app: &mut App,
    message: desktop_session::message::chat::selection::SelectionMessage,
    needs_inventory: bool,
) -> Task<Message> {
    use desktop_session::message::chat::selection::SelectionMessage;
    let manual = matches!(message, SelectionMessage::ManualTool(_) | SelectionMessage::Skill(_));
    let base_tools = if needs_inventory { base_tools_for_selection(app) } else { Vec::new() };
    if let Some(message) = desktop_session::message::chat::selection::update(
        &mut app.current_session_runtime_mut().tool_selector,
        &base_tools,
        message,
    ) {
        app.push_localized_notification(message, vec![]);
    } else if manual {
        app.current_session_runtime_mut().sync_context_positions();
    }
    Task::none()
}

fn persist_acp_history_preferences(
    app: &mut App,
    mode: crate::app::state::AcpHistoryReplayMode,
    recent_count: usize,
) -> Task<Message> {
    app.session_state.acp_history_mode = mode;
    app.session_state.acp_recent_count = recent_count.clamp(1, 20);

    app.save_desktop_preferences(
        desktop_session::message::chat::preferences::acp_history_preferences(
            mode,
            app.session_state.acp_recent_count,
        ),
    )
}

fn persist_session_reasoning_effort(app: &mut App) -> Task<Message> {
    let Some(session_id) = app.session_state.active_session_id.clone() else {
        return Task::none();
    };
    let effort = app.current_session_runtime().reasoning_effort;
    app.session_state.session_reasoning_efforts.insert(session_id.clone(), effort);
    app.save_desktop_preference(
        "session_reasoning_efforts",
        serde_json::json!({session_id: effort}),
    )
}

fn message_id_for_index(app: &App, msg_idx: usize) -> Option<String> {
    app.chat_view.chat_message_ids.get(msg_idx).cloned().flatten()
}

fn recover_reset_message_ids_task(
    session_id: String,
    directory: Option<String>,
    msg_idx: usize,
    seq_base: u64,
) -> Task<Message> {
    Task::perform(
        async move {
            let result = match crate::app::gateway_client() {
                Ok(client) => {
                    desktop_session::message::chat::session::recover_reset_message_ids(
                        client,
                        &session_id,
                        directory.as_deref(),
                        seq_base,
                    )
                    .await
                }
                Err(error) => Err(error),
            };
            ChatMessage::ResetMessageIdsRecovered { session_id, msg_idx, result }
        },
        |msg| Message::Chat(Box::new(msg)),
    )
}

fn reset_runtime_history_snapshots(
    app: &mut App,
    session_id: &str,
    retained_chat: &[models::ChatMessage],
) {
    let runtime = app.get_session_runtime_mut(session_id);
    runtime.collaboration_cards.reset();
    runtime.request_lifecycle.collaboration_runs.clear();
    if runtime
        .request_lifecycle
        .active_agent_request
        .as_ref()
        .is_some_and(|r| r.collaboration.is_some())
    {
        runtime.request_lifecycle.clear_request();
    }
    desktop_session::message::chat::request::reset_history_snapshots(
        &mut runtime.request_lifecycle.active_agent_request,
        &mut runtime.request_lifecycle.queue,
        retained_chat,
    );
}

fn reset_draft_locally(app: &mut App, session_id: String, msg_idx: usize) {
    let (retained_chat, retained_message_ids) =
        desktop_session::message::chat::lifecycle::retain_history(
            &app.chat_view.chat,
            &app.chat_view.chat_message_ids,
            msg_idx,
        );

    app.session_state.chat_reset_menu_idx = None;
    app.session_state.chat_fork_dialog = None;
    app.mark_session_acp_rebuild_required(&session_id);
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = retained_chat;
    app.chat_view.chat_message_ids = retained_message_ids;
    app.mark_session_history_reset_boundary(session_id.clone(), app.chat_view.chat_message_ids.clone());
    let retained_history = app.chat_view.chat.clone();
    reset_runtime_history_snapshots(app, &session_id, &retained_history);
    app.invalidate_chat_ui_state();
    app.sync_active_session_preferences();
    app.rebuild_active_session_message_meta();
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(app.chat_view.chat.clone()),
        app.chat_view.chat_message_ids.clone(),
    );
    app.sync_active_session_from_chat();
    let history_len = app.chat_view.chat.len();
    if let Some(draft) = app.get_session_runtime_mut(&session_id).draft.as_mut() {
        draft.history_len = draft.history_len.min(history_len);
    }
}

fn save_session_task(session: models::ChatSession, directory: Option<String>) -> Task<Message> {
    stream::save_session_task(session, directory)
}

fn restore_cached_chat_for_session(app: &mut App, session_id: &str) {
    let cached = app.cached_chat_messages(session_id).map(|chat| chat.to_vec());
    let cached_ids = app.cached_chat_message_ids(session_id);
    desktop_session::message::chat::lifecycle::restore_cached_chat(
        &mut app.chat_view.chat,
        &mut app.chat_view.chat_message_ids,
        cached.as_deref(),
        cached_ids,
    );
}

fn send_to_existing_session(app: &mut App, session_id: String, input: String) -> Task<Message> {
    let input = input.trim().to_string();
    if input.is_empty() {
        return Task::none();
    }

    if app.session_state.active_session_id.as_deref() != Some(session_id.as_str())
        && app.cached_chat_messages(&session_id).is_none()
    {
        let Some(directory) = app.known_session_directory(&session_id) else {
            return app.show_localized_toast(crate::app::state::ToastKind::Error, "无法确定会话目录，未发送消息", vec![]);
        };
        return Task::perform(
            async move {
                let result = match crate::app::gateway_client() {
                    Ok(client) => {
                        desktop_session::message::chat::lifecycle::load_send_history(
                            client,
                            &session_id,
                            &directory,
                        )
                        .await
                    }
                    Err(error) => Err(error),
                };
                ChatMessage::SessionSendHistoryLoaded { session_id, input, result }
            },
            |msg| Message::Chat(Box::new(msg)),
        );
    }

    if app.session_state.active_session_id.as_deref() == Some(session_id.as_str()) {
        let runtime = app.get_session_runtime_mut(&session_id);
        runtime.clear_input();
        runtime.input_editor = iced::widget::text_editor::Content::with_text(&input);
        runtime.sync_collaboration();
        return send_current_session_text_only(app);
    }

    let previous_session_id = app.session_state.active_session_id.clone();
    let previous_chat = app.chat_view.chat.clone();
    let previous_message_ids = app.chat_view.chat_message_ids.clone();
    if let Some(previous_id) = previous_session_id.clone() {
        app.store_session_chat_snapshot(
            previous_id,
            crate::app::session::shared_chat_messages(previous_chat.clone()),
            previous_message_ids.clone(),
        );
    }

    app.session_state.active_session_id = Some(session_id.clone());
    restore_cached_chat_for_session(app, &session_id);
    app.invalidate_chat_ui_state();
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.clear_input();
    runtime.input_editor = iced::widget::text_editor::Content::with_text(&input);
    runtime.sync_collaboration();

    let task = send_background_session_text_only(app);
    app.store_session_chat_snapshot(
        session_id,
        crate::app::session::shared_chat_messages(app.chat_view.chat.clone()),
        app.chat_view.chat_message_ids.clone(),
    );

    app.session_state.active_session_id = previous_session_id;
    app.chat_view.chat = previous_chat;
    app.chat_view.chat_message_ids = previous_message_ids;
    if let Some(previous_id) = app.session_state.active_session_id.clone() {
        app.store_session_chat_snapshot(
            previous_id,
            crate::app::session::shared_chat_messages(app.chat_view.chat.clone()),
            app.chat_view.chat_message_ids.clone(),
        );
    }
    app.invalidate_chat_ui_state();
    app.sync_active_session_from_chat();

    task
}

fn send_current_session_text_only(app: &mut App) -> Task<Message> {
    let previous_files = std::mem::take(&mut app.session_state.files);
    let task = send_current_session_input(app);
    app.session_state.files = previous_files;
    task
}

fn send_background_session_text_only(app: &mut App) -> Task<Message> {
    let previous_files = std::mem::take(&mut app.session_state.files);
    let task = send_background_session_input(app);
    app.session_state.files = previous_files;
    task
}

fn send_background_session_input(app: &mut App) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    if crate::app::digital_employees::chat_picker::is_open(app) {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "请先选择要对话的数字员工", vec![]);
    }
    let runtime = app.current_session_runtime();
    if let Some(backend) = runtime.acp_agent.as_deref().filter(|_| !runtime.is_employee_chat())
        && app.acp_settings.installed.get(backend) == Some(&false)
    {
        return app.show_localized_toast(
            crate::app::state::ToastKind::Warning,
            "CLI 未安装，请通过输入区的安装 / 运行设置安装",
            vec![],
        );
    }
    send_current_session_input_checked(app)
}

fn session_info_is_compacting(app: &App, session_id: &str) -> bool {
    desktop_session::message::chat::session::session_info_is_compacting(
        app.session_state.sessions.iter().chain(app.workspace_state.project_sessions.values().flatten()),
        session_id,
    )
}

fn set_session_compacting(app: &mut App, session_id: &str, compacting: Option<u64>) {
    desktop_session::message::chat::session::set_session_compacting(
        app.session_state.sessions.iter_mut().chain(app.workspace_state.project_sessions.values_mut().flatten()),
        session_id,
        compacting,
    );
}

fn request_session_compaction_confirmation(
    app: &mut App,
    session_id: String,
    project_path: String,
) -> Task<Message> {
    use desktop_session::message::chat::session::{CompactionGate, compaction_gate};
    let feedback = match compaction_gate(
        &session_id,
        app.session_is_requesting(&session_id),
        session_info_is_compacting(app, &session_id),
        true,
    ) {
        CompactionGate::Ready => None,
        CompactionGate::NoSession => {
            Some((crate::app::state::ToastKind::Warning, "当前没有可压缩的会话"))
        }
        CompactionGate::Requesting => {
            Some((crate::app::state::ToastKind::Warning, "请等待当前回复完成后再压缩会话"))
        }
        CompactionGate::Compacting => {
            Some((crate::app::state::ToastKind::Info, "会话压缩正在进行中"))
        }
    };
    if let Some((kind, message)) = feedback {
        return app.show_localized_toast(kind, message, vec![]);
    }

    app.popover_visibility.session_actions = false;
    app.workspace_state.session_menu_id = None;
    app.workspace_state.session_menu_anchor = None;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    Task::perform(
        async move {
            let result =
                rfd::AsyncMessageDialog::new()
                    .set_level(rfd::MessageLevel::Warning)
                    .set_title(i18n.__("压缩当前会话"))
                    .set_description(i18n.__(
                        "压缩会生成摘要检查点以缩短模型上下文，原始聊天记录保持完整。确认继续吗？",
                    ))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    .await;
            (session_id, project_path, matches!(result, rfd::MessageDialogResult::Yes))
        },
        |(session_id, project_path, confirmed)| {
            Message::Chat(Box::new(ChatMessage::CompactSessionConfirmationResolved {
                session_id,
                project_path,
                confirmed,
            }))
        },
    )
}

fn compact_session(
    app: &mut App,
    session_id: String,
    project_path: String,
    confirmed: bool,
) -> Task<Message> {
    if !confirmed {
        return Task::none();
    }
    use desktop_session::message::chat::session::{CompactionGate, compaction_gate};
    let feedback = match compaction_gate(
        &session_id,
        app.session_is_requesting(&session_id),
        session_info_is_compacting(app, &session_id),
        false,
    ) {
        CompactionGate::Ready => None,
        CompactionGate::NoSession => {
            Some((crate::app::state::ToastKind::Warning, "当前没有可压缩的会话"))
        }
        CompactionGate::Requesting => {
            Some((crate::app::state::ToastKind::Warning, "请等待当前回复完成后再压缩会话"))
        }
        CompactionGate::Compacting => {
            Some((crate::app::state::ToastKind::Info, "会话压缩正在进行中"))
        }
    };
    if let Some((kind, message)) = feedback {
        return app.show_localized_toast(kind, message, vec![]);
    }

    set_session_compacting(app, &session_id, Some(crate::app::time::now_ms()));
    Task::perform(
        async move {
            let result = match crate::app::gateway_client() {
                Ok(client) => {
                    desktop_session::message::chat::session::summarize_session(
                        client,
                        &session_id,
                        &project_path,
                    )
                    .await
                }
                Err(error) => Err(error),
            };
            (session_id, project_path, result)
        },
        |(session_id, project_path, result)| {
            Message::Chat(Box::new(ChatMessage::CompactSessionFinished { session_id, project_path, result }))
        },
    )
}

fn finish_session_compaction(
    app: &mut App,
    session_id: String,
    _project_path: String,
    result: Result<bool, String>,
) -> Task<Message> {
    set_session_compacting(app, &session_id, None);
    match result {
        Ok(true) => {
            app.show_localized_toast(crate::app::state::ToastKind::Success, "会话压缩完成", vec![])
        }
        Ok(false) => app.show_localized_toast(
            crate::app::state::ToastKind::Info,
            "当前会话没有需要压缩的较早历史",
            vec![],
        ),
        Err(error) => app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "会话压缩失败：%s",
            vec![format!("{}", error).into()],
        ),
    }
}

fn generate_git_commit_message(
    app: &mut App,
    project_path: String,
    action: QuickMessageGitCommitAction,
) -> Task<Message> {
    use desktop_session::message::chat::git_handoff::{GitCommitPreparation, prepare_git_commit};
    let prepared = prepare_git_commit(
        &project_path,
        &action,
        app.git.git_commit_in_progress,
        app.current_session_is_requesting(),
        app.session_state.quick_message_handoff.is_some(),
        app.current_session_runtime().task_mode_enabled,
        &app.git.staged_files_selected,
        &app.git.staged_hunks_selected,
        &app.git.staged_lines_selected,
        &app.git.staged_old_lines_selected,
    );
    let prompt = match prepared {
        GitCommitPreparation::Warning(message) => {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Warning,
                message,
                vec![],
            );
        }
        GitCommitPreparation::Send(prompt) => prompt,
    };
    app.current_session_runtime_mut().clear_input();
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text(&prompt);
    app.current_session_runtime_mut().sync_collaboration();
    let task = send_current_session_text_only(app);
    let Some(source_session_id) = app.session_state.active_session_id.clone() else {
        return task;
    };
    let request_id = app
        .get_session_runtime(&source_session_id)
        .request_lifecycle
        .active_agent_request
        .as_ref()
        .map(|request| request.id);
    use desktop_session::message::chat::git_handoff::{GitHandoffEffect, begin_handoff};
    if let GitHandoffEffect::Waiting(state) =
        begin_handoff(request_id, source_session_id, project_path, action)
    {
        app.session_state.quick_message_handoff = Some(state);
        app.git.git_commit_in_progress = true;
    }
    task
}

fn active_session_is_plan_run_child(app: &App) -> bool {
    desktop_session::message::chat::preferences::is_plan_run_child(
        app.session_state.active_session_id.as_deref(),
        app.current_session_runtime_ref().is_some_and(|runtime| runtime.is_plan_run_session),
        app.session_state.sessions.iter().chain(app.workspace_state.project_sessions.values().flatten()),
    )
}

fn check_agent_installation(app: &App, backend: String, query: Option<String>) -> Task<Message> {
    let session_id = app.session_state.active_session_id.clone();
    let agent = app.current_session_runtime().agent.clone();
    Task::perform(
        async {
            gateway_config::GatewayConfigClient::new(
                crate::app::gateway_client()?.transport().clone(),
            )
            .global_acp_installed_get()
            .await
        },
        move |result| {
            Message::Chat(Box::new(ChatMessage::AgentInstallationChecked {
                session_id: session_id.clone(),
                agent: agent.clone(),
                backend: backend.clone(),
                query: query.clone(),
                result,
            }))
        },
    )
}

fn send_current_session_input(app: &mut App) -> Task<Message> {
    let child = active_session_is_plan_run_child(app);
    let runtime = app.current_session_runtime_mut();
    runtime.sync_collaboration();
    if let Err(code) =
        desktop_session::message::chat::send_input::collaboration_mode(runtime, child)
    {
        return collaboration_warning(app, code);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if crate::app::digital_employees::chat_picker::is_open(app) {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "请先选择要对话的数字员工", vec![]);
    }
    let runtime = app.current_session_runtime();
    if let Some(backend) = runtime.acp_agent.clone().filter(|_| !runtime.is_employee_chat() && !runtime.task_mode_enabled) {
        return check_agent_installation(app, backend, Some(runtime.input_editor.text()));
    }
    send_current_session_input_checked(app)
}

fn collaboration_warning(app: &mut App, code: &str) -> Task<Message> {
    app.show_message_toast(
        crate::app::state::ToastKind::Warning,
        desktop_i18n::input::collaboration_error(code).expect("known collaboration error"),
    )
}

fn send_current_session_input_checked(app: &mut App) -> Task<Message> {
    use desktop_session::message::chat::send_input::collaboration_mode;
    let child = active_session_is_plan_run_child(app);
    let runtime = app.current_session_runtime_mut();
    runtime.sync_collaboration();
    let mode = match collaboration_mode(runtime, child) {
        Ok(None) => return send_validated_input(app, None),
        Ok(Some(mode)) => mode,
        Err(code) => return collaboration_warning(app, code),
    };
    let draft = runtime.collaboration.snapshot();
    let explicit = desktop_session::message::chat::input::slash_palette::collaboration_command(
        &draft.body,
    );
    if !explicit && !config_agent::can_delegate_from_agent(
        runtime.agent.as_deref().unwrap_or(MAIN_AGENT_KEY),
    ) {
        return collaboration_warning(app, "denied");
    }
    let sequence = runtime.collaboration.begin_send_check();
    let scope = super::input::file_search::scope(app, sequence);
    if scope.directory.is_empty() {
        return collaboration_warning(app, "missing_project");
    }
    let files = app.session_state.files.clone();
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            use gateway_session::{CollaborationClientError as Error, GatewaySessionClient};
            use vw_api_session::CollaborationError;
            let result = async {
                let client = client.map_err(|_| "insufficient_capability")?;
                #[cfg(not(target_arch = "wasm32"))]
                if !draft.workbench.is_empty() {
                    super::input::file_search::workbench::validate(&client, &scope.directory, &draft)
                        .await?;
                    if draft.mentions.len() == draft.workbench.len() {
                        return Ok(());
                    }
                }
                let catalog = GatewaySessionClient::new(client.transport().clone())
                    .collaboration_agents(Some(&scope.directory))
                    .await
                    .map_err(|e| match e {
                        Error::Http(401 | 403) | Error::Business(CollaborationError::Denied) => {
                            "denied"
                        }
                        Error::Business(CollaborationError::NoCandidates) => "no_candidates",
                        Error::Business(CollaborationError::MissingProject) => "missing_project",
                        _ => "insufficient_capability",
                    })?;
                if explicit && !catalog.modes.contains(&mode) {
                    return Err("insufficient_capability");
                }
                if catalog.agents.iter().all(|a| a.unavailable_reason.is_some()) {
                    return Err("no_candidates");
                }
                let roles = session_ui_types::CollaborationDraft::restore(draft.clone())
                    .map_err(|_| "invalid_input")?;
                if explicit {
                    roles.intent(mode, &catalog.agents).map_err(|_| "identity_conflict")?;
                } else {
                    roles.validate_roles(&catalog.agents).map_err(|_| "identity_conflict")?;
                }
                Ok(())
            }
            .await;
            ChatMessage::CollaborationChecked { scope, draft, files, result }
        },
        |msg| Message::Chat(Box::new(msg)),
    )
}

fn send_validated_input(app: &mut App, directory: Option<String>) -> Task<Message> {
    if !app.current_session_runtime_ref().is_some_and(|r| r.task_mode_enabled) && !super::acp_options::ensure_scope(app) {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "原生选项目录已过期", vec![]);
    }
    if let Some(message) = desktop_session::message::chat::lifecycle::send_gate(
        app.current_session_runtime_ref(),
        app.session_state.active_session_id.is_some(),
        app.chat_view.active_session_view_state.ui_preparing,
        app.chat_view.active_session_view_state.base_ready,
    ) {
        return app.show_message_toast(crate::app::state::ToastKind::Error, desktop_i18n::input::feedback(&(message)));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if app.current_session_runtime_ref().is_some_and(|runtime| runtime.is_employee_chat()) {
        if crate::app::digital_employees::chat::credential(app, &crate::app::config::gateway_client_endpoint()).is_none() {
            return app.show_localized_toast(crate::app::state::ToastKind::Error, "请登录识矩并连接本机网关后重试", vec![]);
        }
        if !app.session_state.files.is_empty() {
            return app.show_localized_toast(crate::app::state::ToastKind::Error, "数字员工聊天支持纯文本，请移除附件后重试", vec![]);
        }
    }
    use desktop_session::message::chat::send_input::{SendInputEffect, prepare_send_input};
    let root = directory
        .or_else(|| current_session_directory(app))
        .or_else(|| app.navigation_tabs.project_path.clone());
    let request_runtime = app.current_session_runtime();
    #[cfg(not(target_arch = "wasm32"))]
    if request_runtime.acp_agent.is_none()
        && !request_runtime.is_employee_chat()
        && let Some(pending) = &request_runtime.pending_media_model
    {
        use desktop_session::message::chat::{
            request::MediaModelChoice, session::is_supported_image_attachment,
        };
        let edit_image_count = if pending.selection.operation() == MediaOperation::ImageEdit {
            super::media_jobs::local_edit_images(&app.session_state.files).count()
        } else {
            0
        };

        let warning = match pending.selection.operation() {
            MediaOperation::ImageGenerate if !app.session_state.files.is_empty() => {
                Some("文生图仅支持文本，请移除附件后重试。")
            }
            MediaOperation::ImageEdit if matches!(&pending.selection, MediaModelChoice::EditImage(_))
                && !app.session_state.files.is_empty() => {
                Some("请移除其他附件，仅保留改图的参考图。")
            }
            MediaOperation::ImageEdit if !matches!(&pending.selection, MediaModelChoice::EditImage(_))
                && edit_image_count == 0 => {
                Some("请添加一张要修改的图片。")
            }
            MediaOperation::ImageEdit if edit_image_count > 1 => {
                Some("请只保留一张要修改的图片。")
            }
            _ if pending
                .generation_prompt(&request_runtime.input_editor.text(), !app.session_state.files.is_empty())
                .is_some_and(|prompt| prompt.is_empty()) => Some("请输入媒体任务提示词"),
            MediaOperation::ImageUnderstand if app.session_state.files.is_empty()
                || !app.session_state.files.iter().all(|path| {
                    desktop_session::message::chat::session::is_supported_image_attachment(path)
                }) => Some("请添加要分析的图片，并移除其他类型的附件。"),
            _ => None,
        };
        if let Some(warning) = warning {
            return app.show_localized_toast(crate::app::state::ToastKind::Warning, warning, vec![]);
        }
    }
    let model = app.chat_model_for_send(&request_runtime);
    if request_runtime.task_mode_enabled && request_runtime.pending_media_model.is_none()
        && !crate::app::message::task_board::accepts_task_mode_selection(app)
        && desktop_session::message::chat::session::parse_inline_mode_command(
            &request_runtime.input_editor.text(),
        ).is_none()
    {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning,
            "该任务由工作流接管，请在阶段交接中修改原生选项。", vec![]);
    }
    let task_model = (request_runtime.task_mode_enabled && super::input::task_mode::ready(app))
        .then(|| app.task_model_for_send(&request_runtime.task_mode_model).map(str::to_owned))
        .flatten();
    let local_model = request_runtime.is_employee_chat()
        || (request_runtime.acp_agent.is_some()
            && request_runtime.acp_model_source == AcpModelSource::CliLocal);
    let has_model = if request_runtime.task_mode_enabled { task_model.is_some() }
        else { local_model || model.is_some() };
    if !has_model
        && request_runtime.pending_media_model.as_ref().is_none_or(|pending| {
            pending.selection.operation().runs_in_chat_workflow()
        })
        && desktop_session::message::chat::session::parse_inline_mode_command(
            &request_runtime.input_editor.text(),
        ).is_none()
    {
        return app.show_localized_toast(
            crate::app::state::ToastKind::Warning, "选择模型", vec![],
        );
    }
    let allowed_tools = app.session_allowed_tools_for_request(&request_runtime);
    let plan_run_child = active_session_is_plan_run_child(app);
    let behavior = app.session_state.chat_send_behavior;
    let mut files = std::mem::take(&mut app.session_state.files);
    let effect = prepare_send_input(
        app.current_session_runtime_mut(),
        &mut files,
        root,
        allowed_tools,
        plan_run_child,
        behavior,
        crate::app::time::now_ms(),
    );
    app.session_state.files = files;
    match effect {
        SendInputEffect::Rejected(code) => collaboration_warning(app, code),
        SendInputEffect::None => Task::none(),
        SendInputEffect::InlineMode => {
            if app.session_state.active_session_id.is_none() {
                app.session_state.input_editor = app.current_session_runtime().input_editor;
            }
            Task::none()
        }
        SendInputEffect::AddTask {
            content,
            priority,
            model,
            reasoning_effort,
        } => crate::app::message::task_board::update(app, TaskBoardMessage::AddTaskFromInputWithOptions {
            content,
            priority,
            model: task_model.unwrap_or(model),
            reasoning_effort,
        }),
        SendInputEffect::Send(mut item) => {
            match item.media_model.as_ref().map(|pending| pending.selection.operation()) {
                None if local_model => item.model = None,
                None => item.model = model,
                Some(MediaOperation::VideoUnderstand | MediaOperation::AudioTranscribe) => {
                    item.model = if request_runtime.restore_model_from_history { None } else { model };
                }
                _ => {}
            }
            dispatch_queue_item(app, item)
        }
    }
}

pub fn update(app: &mut App, message: ChatMessage) -> Task<Message> {
    if matches!(
        message,
        ChatMessage::ModelSelected(_)
            | ChatMessage::ModelInputChanged(_)
            | ChatMessage::AcpModelSourceSelected(_)
    ) {
        let locked = if app.current_session_has_started() {
            Some("会话开始后不能切换模型")
        } else if app.forced_draft_model().is_some() {
            Some("当前模型由智能体配置固定")
        } else {
            None
        };
        if let Some(message) = locked {
            return app.show_localized_toast(crate::app::state::ToastKind::Warning, message, vec![]);
        }
    }
    match message {
        ChatMessage::CollaborationChecked { scope, draft, files, result } => {
            if scope != super::input::file_search::scope(app, scope.sequence)
                || app.session_state.files != files
            {
                return Task::none();
            }
            let runtime = app.current_session_runtime_mut();
            runtime.sync_collaboration();
            if !runtime.collaboration.accept_send_check(scope.sequence, &draft) {
                return Task::none();
            }
            match result {
                Ok(()) => send_validated_input(app, Some(scope.directory)),
                Err(code) => collaboration_warning(app, code),
            }
        }
        ChatMessage::SendPressed => {
            if app.current_session_runtime().acp_options_state.source_pending.is_some()
                || app.current_session_runtime().acp_options_state.pending
            {
                return app.show_localized_toast(crate::app::state::ToastKind::Error, "模型来源正在保存，请稍后发送", vec![]);
            }
            send_current_session_input(app)
        }
        ChatMessage::NewSessionProjectResolved { project_path, stream_id, pending, result } => {
            use desktop_session::message::chat::lifecycle::{
                ProjectResolutionEffect, pending_project_is_current, resolve_pending_send,
            };
            let current = pending_project_is_current(
                app.navigation_tabs.project_path.as_deref(),
                &project_path,
                app.session_state.agent_stream_id,
                stream_id,
                app.session_state.active_session_id.as_deref(),
            );
            match resolve_pending_send(current, *pending, result) {
                ProjectResolutionEffect::Ignore => Task::none(),
                ProjectResolutionEffect::Resume { project_id, pending } => {
                    app.workspace_state.project_id = Some(project_id);
                    start(app, pending.item, pending.keep)
                }
                ProjectResolutionEffect::Failed { attachments, error } => {
                    app.session_state.files.extend(attachments);
                    app.push_localized_notification(
                        "解析项目失败，无法创建会话: %s",
                        vec![error.into()],
                    );
                    Task::none()
                }
            }
        }
        ChatMessage::SendToSession { session_id, input } => {
            send_to_existing_session(app, session_id, input)
        }
        ChatMessage::SessionSendHistoryLoaded { session_id, input, result } => {
            use desktop_session::message::chat::lifecycle::{
                HistoryLoadEffect, resolve_history_load,
            };
            let effect = resolve_history_load(
                &session_id,
                app.cached_chat_messages(&session_id).is_some(),
                app.session_is_requesting(&session_id),
                result,
            );
            let loaded = match effect {
                HistoryLoadEffect::Error(error) => return app.show_message_toast(crate::app::state::ToastKind::Error, desktop_i18n::input::feedback(&(error))),
                HistoryLoadEffect::UseCached => None,
                HistoryLoadEffect::Store(loaded) => Some(loaded),
            };
            if let Some(loaded) = loaded {
                let runtime = app.get_session_runtime_mut(&session_id);
                runtime.stream_save.seq_base = 0;
                runtime.stream_save.expected_updated_ms = loaded.updated_ms;
                if app.session_state.active_session_id.as_deref() == Some(session_id.as_str()) {
                    app.chat_view.chat = loaded.messages.clone();
                    app.chat_view.chat_message_ids = loaded.message_ids.clone();
                    app.invalidate_chat_ui_state();
                }
                app.store_session_chat_snapshot(
                    session_id.clone(),
                    crate::app::session::shared_chat_messages(loaded.messages),
                    loaded.message_ids,
                );
            }
            send_to_existing_session(app, session_id, input)
        }
        ChatMessage::CompactSessionRequested { session_id, project_path } => {
            request_session_compaction_confirmation(app, session_id, project_path)
        }
        ChatMessage::CompactSessionConfirmationResolved { session_id, project_path, confirmed } => {
            compact_session(app, session_id, project_path, confirmed)
        }
        ChatMessage::CompactSessionFinished { session_id, project_path, result } => {
            finish_session_compaction(app, session_id, project_path, result)
        }
        ChatMessage::GenerateGitCommitMessage { project_path, action } => {
            generate_git_commit_message(app, project_path, action)
        }
        ChatMessage::CancelPressed => {
            let session_id = match &app.session_state.active_session_id {
                Some(id) => id.clone(),
                None => return Task::none(),
            };

            let is_requesting = app.current_session_is_requesting();
            if !is_requesting {
                return Task::none();
            }

            let request_id = app
                .get_session_runtime(&session_id)
                .request_lifecycle
                .active_agent_request
                .as_ref()
                .map(|request| request.id);
            if let Some(request_id) = request_id {
                crate::app::state::clear_pending_guide_handoff(request_id);
                clear_quick_message_handoff_for_request(app, request_id);
            }
            app.popover_visibility.send_mode = false;
            stream::stop_agent_stream(app, &session_id)
        }

        ChatMessage::AcpModelSourceSelected(source) => {
            super::acp_options::select_source(app, source, None)
        }
        ChatMessage::ReasoningEffortSelected(reasoning_effort) => {
            let runtime = app.current_session_runtime();
            if runtime.acp_agent.is_some() {
                use crate::app::components::input_panel::reasoning_selector::session_reasoning;
                if runtime.acp_options_state.source_pending.is_some()
                    || !app.chat_model_for_send(&runtime)
                        .and_then(|model| session_reasoning(app, &model))
                        .is_some_and(|state| state.options.contains(&reasoning_effort))
                {
                    return Task::none();
                }
            }
            app.current_session_runtime_mut().reasoning_effort = reasoning_effort;
            app.session_state.reasoning_effort = reasoning_effort;
            persist_session_reasoning_effort(app)
        }
        ChatMessage::AgentInstallationStatusesLoaded(result) => {
            if let Ok(statuses) = result {
                app.acp_settings.installed = statuses;
            }
            Task::none()
        }
        ChatMessage::AgentInstallationChecked { session_id, agent, backend, query, result } => {
            use desktop_session::message::chat::lifecycle::{
                InstallationEffect, resolve_installation,
            };
            let runtime = app.current_session_runtime();
            match resolve_installation(
                app.session_state.active_session_id.as_deref(),
                session_id.as_deref(),
                &runtime,
                agent.as_deref(),
                &backend,
                query,
                result,
            ) {
                InstallationEffect::Ignore => Task::none(),
                InstallationEffect::Error(error) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "检测运行环境失败：%s",
                    vec![error.into()],
                ),
                InstallationEffect::Checked { statuses, warning, send } => {
                    app.acp_settings.installed = statuses;
                    if let Some(message) = warning {
                        app.show_localized_toast(
                            crate::app::state::ToastKind::Warning,
                            message,
                            vec![],
                        )
                    } else if send {
                        send_current_session_input_checked(app)
                    } else {
                        Task::none()
                    }
                }
            }
        }
        ChatMessage::AgentRecommendedPromptSelected(index) => {
            let runtime = app.current_session_runtime();
            let key = runtime.agent.as_deref().unwrap_or(MAIN_AGENT_KEY);
            let prompt = app
                .agents_settings
                .entries
                .iter()
                .find(|entry| entry.key == key)
                .and_then(|entry| entry.recommended_prompts.get(index))
                .cloned();
            super::input::fill_recommended_prompt(app, prompt.as_deref())
        }
        ChatMessage::ComposerSceneSelected(scene) => {
            let popovers = &mut app.session_state.input_popovers;
            if popovers.scene != scene {
                popovers.scene = scene;
                popovers.category = None;
            }
            popovers.close_recommendation_menus();
            Task::none()
        }
        ChatMessage::ComposerCategoryMenuChanged(open) => {
            app.session_state.input_popovers.set_category_menu(open);
            Task::none()
        }
        ChatMessage::ComposerCategorySelected(scene, category) => {
            let popovers = &mut app.session_state.input_popovers;
            if popovers.scene == scene
                && desktop_chat_input::input_panel::starter::category_available(scene, category)
            {
                popovers.category = category;
                popovers.close_recommendation_menus();
            }
            Task::none()
        }
        ChatMessage::ComposerPromptSelected(scene, category, index) => {
            let popovers = &app.session_state.input_popovers;
            if (popovers.scene, popovers.category) != (scene, category) {
                return Task::none();
            }
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let prompt =
                desktop_chat_input::input_panel::starter::prompt_draft(i18n, scene, category, index);
            super::input::fill_recommended_prompt(app, prompt)
        }
        ChatMessage::SessionAgentSelected(agent) => {
            app.session_state.input_popovers.close_recommendation_menus();
            #[cfg(not(target_arch = "wasm32"))]
            if crate::app::digital_employees::chat_picker::employee_locked(app) {
                return app.show_localized_toast(crate::app::state::ToastKind::Warning, "会话开始后不能更换数字员工", vec![]);
            }
            if app.current_session_has_started() {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Warning,
                    "会话开始后不能切换智能体",
                    vec![],
                );
            }
            let normalized_agent = normalize_delegate_agent(agent);
            let key = normalized_agent.as_deref().unwrap_or(MAIN_AGENT_KEY);
            let Some(entry) = app
                .agents_settings
                .entries
                .iter()
                .find(|entry| entry.key == key && entry.can_start_session())
            else {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Warning,
                    "智能体未启用或不支持当前入口",
                    vec![],
                );
            };
            #[cfg(not(target_arch = "wasm32"))]
            if key == desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE {
                return crate::app::digital_employees::chat_picker::open(app);
            }
            let full_access = match &entry.runtime {
                config_agent_profile::AgentRuntime::Native => {
                    app.session_state.last_llm_full_access.unwrap_or(entry.defaults.full_access)
                }
                config_agent_profile::AgentRuntime::Acp { .. } => entry.defaults.full_access,
            };
            let agent_label = Some(entry.label.clone());
            let acp_agent = match &entry.runtime {
                config_agent_profile::AgentRuntime::Native => None,
                config_agent_profile::AgentRuntime::Acp { backend } => Some(backend.clone()),
            };
            let default_model = match (&acp_agent, &entry.defaults.model) {
                (Some(_), config_agent_profile::AgentDefault::Fixed(model)) => {
                    Some(format!("{}/{}", model.provider, model.model))
                }
                _ => None,
            };
            let runtime = app.current_session_runtime_mut();
            runtime.clear_employee_chat();
            desktop_session::message::chat::preferences::select_agent(
                runtime,
                normalized_agent,
                agent_label,
                acp_agent.clone(),
                full_access,
            );
            if let Some(model) = default_model {
                runtime.model = model;
            }
            app.invalidate_project_chat_preferences_read();
            app.session_state.acp_agent = acp_agent.clone();
            app.popover_visibility.acp = false;
            app.popover_visibility.session_tool_selector = false;
            if let Some(backend) = acp_agent {
                Task::batch([
                    check_agent_installation(app, backend, None),
                    super::acp_options::update(app, ChatMessage::AcpSourceRefresh),
                ])
            } else {
                Task::none()
            }
        }
        ChatMessage::AcpHistoryModeSelected(mode) => {
            let recent_count = {
                let runtime = app.current_session_runtime_mut();
                runtime.acp_history_mode = mode;
                runtime.acp_recent_count.clamp(1, 20)
            };
            persist_acp_history_preferences(app, mode, recent_count)
        }
        ChatMessage::AcpHistoryRecentCountChanged(raw) => {
            let parsed = desktop_session::message::chat::session::history_recent_count(&raw);
            {
                let runtime = app.current_session_runtime_mut();
                runtime.acp_recent_count = parsed;
            }
            let mode = app.current_session_runtime().acp_history_mode;
            persist_acp_history_preferences(app, mode, parsed)
        }
        ChatMessage::ModelSelected(m) => {
            if app.current_session_runtime().acp_agent.is_some() {
                return super::acp_options::select_source(
                    app,
                    AcpModelSource::SessionModel,
                    Some(m),
                );
            }
            if let Some(session_id) = app.session_state.active_session_id.clone() {
                app.cancel_session_model_history_restore(&session_id);
            }
            let model = {
                let runtime = app.current_session_runtime_mut();
                desktop_session::message::chat::preferences::select_model(runtime, &m)
            };
            let options = crate::app::components::input_panel::reasoning_selector::model_reasoning_effort_options(app, &model);
            let runtime = app.current_session_runtime_mut();
            let reset_effort = desktop_session::message::chat::session::reconcile_reasoning_effort(
                &mut runtime.reasoning_effort,
                &mut runtime.task_mode_reasoning_effort,
                runtime.task_mode_executor.is_some() || runtime.task_picker.edited || runtime.task_mode_enabled,
                &options,
            );
            app.session_state.model = model.clone();
            app.popover_visibility.model = false;
            app.popover_visibility.mode = false;
            app.session_state.reasoning_effort = app.current_session_runtime().reasoning_effort;
            let reasoning_task =
                if reset_effort { persist_session_reasoning_effort(app) } else { Task::none() };
            Task::batch([reasoning_task, app.save_chat_model_preferences(model)])
        }
        ChatMessage::ModelInputChanged(m) => {
            if app.current_session_runtime().acp_agent.is_some() {
                return super::acp_options::select_source(
                    app,
                    AcpModelSource::SessionModel,
                    Some(m),
                );
            }
            if let Some(session_id) = app.session_state.active_session_id.clone() {
                app.cancel_session_model_history_restore(&session_id);
            }
            let model = {
                let runtime = app.current_session_runtime_mut();
                desktop_session::message::chat::preferences::select_model(runtime, &m)
            };
            let options = crate::app::components::input_panel::reasoning_selector::model_reasoning_effort_options(app, &model);
            let runtime = app.current_session_runtime_mut();
            let reset_effort = desktop_session::message::chat::session::reconcile_reasoning_effort(
                &mut runtime.reasoning_effort,
                &mut runtime.task_mode_reasoning_effort,
                runtime.task_mode_executor.is_some() || runtime.task_picker.edited || runtime.task_mode_enabled,
                &options,
            );
            app.session_state.model = model.clone();
            app.session_state.reasoning_effort = app.current_session_runtime().reasoning_effort;
            let reasoning_task =
                if reset_effort { persist_session_reasoning_effort(app) } else { Task::none() };
            Task::batch([reasoning_task, app.save_chat_model_preferences(model)])
        }
        ChatMessage::SessionToolBucketToggled(bucket) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Bucket(bucket),
            true,
        ),
        ChatMessage::SessionToolSelectorTabSelected(tab) => {
            {
                let runtime = app.current_session_runtime_mut();
                runtime.tool_selector.select_tab(tab);
            }
            if tab == SessionToolSelectorTab::Tools {
                let runtime = app.current_session_runtime();
                let Some(scope) = app.session_mcp_tools_query(&runtime) else {
                    return Task::none();
                };
                let cached = runtime.session_mcp_tools
                    .filter(|(previous, _)| previous.as_ref() == &scope)
                    .map(|(_, tools)| tools)
                    .unwrap_or_default();
                let scope = Arc::new(scope);
                app.current_session_runtime_mut().session_mcp_tools = Some((scope.clone(), cached));
                let request = scope.clone();
                return Task::perform(
                    async move {
                        gateway_interaction::GatewayInteractionClient::new(
                            crate::app::gateway_client()?.transport().clone(),
                        )
                        .session_mcp_tools(&request)
                        .await
                    },
                    move |result| Message::Chat(Box::new(ChatMessage::SessionMcpToolsLoaded(scope.clone(), result))),
                );
            }
            if tab == SessionToolSelectorTab::Agent {
                let status = Task::perform(
                    async {
                        gateway_config::GatewayConfigClient::new(
                            crate::app::gateway_client()?.transport().clone(),
                        )
                        .global_acp_installed_get()
                        .await
                    },
                    |result| Message::Chat(Box::new(ChatMessage::AgentInstallationStatusesLoaded(result))),
                );
                let profiles = if !app.agents_settings.dirty && !app.agents_settings.save_in_flight
                {
                    crate::app::message::settings::update(
                        app,
                        message::SettingsMessage::Agents(message::settings::AgentsMessage::Refresh),
                    )
                } else {
                    Task::none()
                };
                return Task::batch([status, profiles]);
            }
            if tab == SessionToolSelectorTab::Skills
                && app.skills_settings.catalog.is_empty()
                && !app.skills_settings.loading
            {
                Task::done(Message::Settings(Box::new(message::SettingsMessage::SkillsRefresh)))
            } else {
                Task::none()
            }
        }
        ChatMessage::SessionMcpToolsLoaded(scope, result) => {
            if app.session_mcp_tools_query(&app.current_session_runtime()).as_ref() != Some(scope.as_ref()) {
                return Task::none();
            }
            let runtime = app.current_session_runtime_mut();
            let Some((_, tools)) = runtime.session_mcp_tools.as_mut()
                .filter(|(current, _)| Arc::ptr_eq(current, &scope))
            else {
                return Task::none();
            };
            match result {
                Ok(items) => *tools = items.into(),
                Err(error) => {
                    *tools = Arc::default();
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "加载工具列表失败：%s",
                        vec![error.into()],
                    );
                }
            }
            Task::none()
        }
        ChatMessage::OpenSessionToolSelectorTab(tab) => {
            use desktop_chat_input::popovers::{Popover, close, toggle};

            let runtime = app.current_session_runtime();
            if tab == SessionToolSelectorTab::Tools && runtime.acp_agent.is_some() {
                return Task::none();
            }
            let same_tab_open = app.popover_visibility.session_tool_selector
                && runtime.visible_session_tool_selector_tab() == tab;
            let visibility = close(app.popover_visibility, Popover::SessionToolSelector);
            if same_tab_open {
                app.popover_visibility = visibility;
                return Task::none();
            }

            app.popover_visibility = toggle(visibility, Popover::SessionToolSelector);
            let selector = &mut app.current_session_runtime_mut().tool_selector;
            selector.set_query(String::new());
            if tab == SessionToolSelectorTab::Skills {
                selector.select_skill_directory_scope(desktop_settings_skills::types::SkillsDirectoryScope::All);
            }
            update(app, ChatMessage::SessionToolSelectorTabSelected(tab))
        }
        ChatMessage::SessionToolSelectorSearchChanged(query) if app.popover_visibility.model => {
            app.current_session_runtime_mut().tool_selector.set_query(query);
            iced::widget::operation::snap_to(
                desktop_chat_input::input_panel::execution_model_picker::control_id(
                    "chat", "agents",
                ),
                iced::widget::operation::RelativeOffset::START,
            )
        }
        ChatMessage::SessionToolSelectorSearchChanged(query) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Search(query),
            false,
        ),
        ChatMessage::SessionToolSelectorSkillDirectoryScopeChanged(scope) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Scope(scope),
            false,
        ),
        ChatMessage::SessionToolGroupCollapsedToggled(group) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Collapse(group),
            false,
        ),
        ChatMessage::SessionToolGroupToolsToggled(group) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Group(group),
            true,
        ),
        ChatMessage::SessionToolSelectorSelectAll => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::All,
            true,
        ),
        ChatMessage::SessionToolSelectorInvert => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Invert,
            true,
        ),
        ChatMessage::SessionToolToggled(tool_id) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Tool(tool_id),
            true,
        ),
        ChatMessage::SessionManualToolSelected(tool_id) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::ManualTool(tool_id),
            false,
        ),
        ChatMessage::SessionSkillSelected(skill_id) => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::Skill(skill_id),
            false,
        ),
        ChatMessage::SessionManualContextRemoved(item) => {
            app.current_session_runtime_mut().tool_selector.remove_manual_context_item(item);
            Task::none()
        }
        ChatMessage::SessionManualContextCleared => selection_message(
            app,
            desktop_session::message::chat::selection::SelectionMessage::ClearManualContext,
            false,
        ),
        ChatMessage::SessionKnowledge(message) => super::knowledge::update(app, message),
        ChatMessage::SessionToolSelectorReset => Task::batch([
            super::knowledge::update(app, desktop_session::message::chat::selection::KnowledgeMessage::Clear),
            selection_message(app, desktop_session::message::chat::selection::SelectionMessage::Reset, true),
        ]),
        message @ (ChatMessage::QueueRemove(_)
        | ChatMessage::QueueEdit(_)
        | ChatMessage::QueueGuide(_)
        | ChatMessage::QueueUp(_)
        | ChatMessage::QueueDown(_)
        | ChatMessage::QueueCopy(_)) => {
            use desktop_session::message::chat::request::{QueueAction, QueueEffect, update_queue};
            let action = match message {
                ChatMessage::QueueRemove(i) => QueueAction::Remove(i),
                ChatMessage::QueueEdit(i) => QueueAction::Edit(i),
                ChatMessage::QueueGuide(i) => QueueAction::Guide(i),
                ChatMessage::QueueUp(i) => QueueAction::Up(i),
                ChatMessage::QueueDown(i) => QueueAction::Down(i),
                ChatMessage::QueueCopy(i) => QueueAction::Copy(i),
                _ => unreachable!(),
            };
            let effect = update_queue(
                &mut app.current_session_runtime_mut().request_lifecycle.queue,
                action,
            );
            match effect {
                QueueEffect::None => Task::none(),
                QueueEffect::Send(item) => dispatch_queue_item(app, item),
                QueueEffect::Copy(query) => Task::done(Message::CopyCode(query)),
                QueueEffect::Edit(item) => {
                    let QueueItem {
                        query, media_model, attachments, collaboration, knowledge, ..
                    } = item;
                    for path in attachments {
                        if !app.session_state.files.contains(&path) {
                            app.session_state.files.push(path);
                        }
                    }
                    let runtime = app.current_session_runtime_mut();
                    runtime.clear_input();
                    runtime.input_editor = iced::widget::text_editor::Content::with_text(&query);
                    if let Some(send) = collaboration {
                        runtime.collaboration =
                            session_ui_types::CollaborationDraft::restore(send.draft)
                                .expect("queued draft was validated");
                        runtime.tool_selector.clear_manual_context_selection();
                        for tool in send.tools {
                            runtime.tool_selector.toggle_manual_tool(&tool);
                        }
                        for skill in send.skills {
                            runtime.tool_selector.select_manual_skill(&skill);
                        }
                        for skill in send.shiju_skills {
                            runtime.tool_selector.toggle_shiju_skill(skill);
                        }
                        if let Some(snapshot) = knowledge {
                            let _ = runtime.tool_selector.knowledge.confirm_draft(snapshot, query);
                        }
                    }
                    runtime.sync_collaboration();
                    runtime.pending_media_model = media_model;
                    if app.session_state.active_session_id.is_none() {
                        app.session_state.input_editor = app.current_session_runtime().input_editor;
                    }
                    iced::widget::operation::focus(app.session_state.input_editor_id.clone())
                }
            }
        }
        ChatMessage::SubmitTick => {
            let is_requesting = app.current_session_is_requesting();
            if !app.current_session_runtime_mut().request_lifecycle.submit_tick(is_requesting) {
                return Task::none();
            }
            message::after(Duration::from_millis(200), Message::Chat(Box::new(ChatMessage::SubmitTick)))
        }
        ChatMessage::ForkSessionAt { anchor, target } => {
            if !crate::app::message::chat::fork_session_anchor_is_current(&anchor, app) {
                return Task::none();
            }
            let Some(dialog) = app.session_state.chat_fork_dialog
                .as_mut()
                .filter(|dialog| !dialog.in_progress && dialog.anchor == anchor)
            else {
                return Task::none();
            };
            dialog.in_progress = true;
            let show_reasoning_summary = app.general_settings.dialogue_flow_show_reasoning_summary;
            Task::perform(
                async move {
                    let result = async {
                        let client = crate::app::gateway_client()?;
                        let info = desktop_session::message::chat::fork::fork_session(
                            &client, &anchor, target,
                        )
                        .await?;
                        let project_path =
                            crate::app::message::project::helpers::gateway_session_project_path(
                                &client, &info,
                            )
                            .await?;
                        let prepared =
                            crate::app::message::project::helpers::prepare_gateway_session_open(
                                &client,
                                &info.id,
                                &info.directory,
                                show_reasoning_summary,
                            )
                            .await?;
                        Ok(Box::new(ForkSessionLoaded { info, project_path, prepared }))
                    }
                    .await;
                    ChatMessage::ForkSessionFinished { anchor, target, result }
                },
                |msg| Message::Chat(Box::new(msg)),
            )
        }
        ChatMessage::ForkSessionFinished { anchor, target, result } => {
            let Some(dialog) = app.session_state.chat_fork_dialog
                .take_if(|dialog| dialog.in_progress && dialog.anchor == anchor)
            else {
                return Task::none();
            };
            if !crate::app::message::chat::fork_session_anchor_is_current(&anchor, app) {
                return Task::none();
            }
            use crate::app::state::ToastKind;
            let ForkSessionLoaded { info, project_path, prepared } = match result {
                Ok(loaded) => *loaded,
                Err(error) => {
                    return app.show_localized_toast(
                        ToastKind::Error,
                        "分叉会话失败: %s",
                        vec![error.into()],
                    );
                }
            };
            let id = info.id.clone();
            let project_path = app
                .navigation_tabs
                .project_path
                .clone()
                .filter(|_| app.workspace_state.project_id.as_deref() == Some(info.project_id.as_str()))
                .unwrap_or(project_path);
            let open = crate::app::message::project::open_project_session(
                app,
                project_path,
                id,
                Some(info),
                Some(prepared),
            );
            app.current_session_runtime_mut().clear_input();
            app.current_session_runtime_mut().input_editor =
                iced::widget::text_editor::Content::with_text(&dialog.prompt);
            app.current_session_runtime_mut().sync_collaboration();
            app.session_state.input_text = dialog.prompt;
            let toast = app.show_localized_toast(
                ToastKind::Success,
                match target {
                    ForkSessionTarget::Local => "已分叉到新会话",
                    ForkSessionTarget::NewWorktree => "已分叉到新工作树会话",
                },
                vec![],
            );
            Task::batch([open, toast, iced::widget::operation::focus(app.session_state.input_editor_id.clone())])
        }
        ChatMessage::ResetMessageIdsRecovered { session_id, msg_idx, result } => {
            if app.session_state.active_session_id.as_deref() != Some(session_id.as_str()) {
                return Task::none();
            }
            if let Ok(ids) = &result
                && ids.len() == app.chat_view.chat.len()
                && ids.get(msg_idx).is_some_and(Option::is_some)
            {
                app.chat_view.chat_message_ids.clone_from(ids);
                app.store_session_chat_snapshot(
                    session_id,
                    crate::app::session::shared_chat_messages(app.chat_view.chat.clone()),
                    app.chat_view.chat_message_ids.clone(),
                );
                return Task::done(Message::Chat(Box::new(ChatMessage::ResetSessionToMessage { msg_idx })));
            }
            app.push_localized_notification(
                "重置会话失败: %s",
                vec![result.err().unwrap_or_else(|| "会话历史已变化，请重新加载后重置".into()).into()],
            );
            Task::none()
        }
        ChatMessage::ResetSessionToMessage { msg_idx } => {
            let Some(session_id) = app.session_state.active_session_id.clone() else {
                return Task::none();
            };
            let runtime = app.current_session_runtime();
            if runtime.request_lifecycle.is_requesting || runtime.history_reset_pending {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Warning,
                    "请先完成或停止当前聊天请求及排队消息。",
                    vec![],
                );
            }
            if runtime.draft.is_some() {
                reset_draft_locally(app, session_id, msg_idx);
                return Task::none();
            }
            let root =
                current_session_directory(app).or_else(|| app.navigation_tabs.project_path.clone());
            let Some(message_id) = message_id_for_index(app, msg_idx) else {
                return recover_reset_message_ids_task(
                    session_id, root, msg_idx, runtime.stream_save.seq_base,
                );
            };
            let (retained_chat, retained_message_ids) =
                desktop_session::message::chat::lifecycle::retain_history(
                    &app.chat_view.chat,
                    &app.chat_view.chat_message_ids,
                    msg_idx,
                );
            app.session_state.chat_reset_menu_idx = None;
            let endpoint = crate::app::config::gateway_client_endpoint();
            let gateway_user_generation = app.session_state.gateway_user_generation;
            let runtime = app.get_session_runtime_mut(&session_id);
            runtime.history_reset_pending = true;
            let seq_base = runtime.stream_save.seq_base;
            runtime.stream_save.flush_scheduled = false;
            runtime.stream_save.in_flight = None;
            Task::perform(
                async move {
                    let result = match vw_gateway_client::GatewayClient::new(endpoint) {
                        Ok(client) => {
                            desktop_session::message::chat::session::reset_session(
                                client,
                                &session_id,
                                root.as_deref(),
                                message_id,
                            )
                            .await
                        }
                        Err(err) => Err(err),
                    };
                    ChatMessage::ResetSessionFinished {
                        result,
                        session_id,
                        retained_chat,
                        retained_message_ids,
                        seq_base,
                        gateway_user_generation,
                    }
                },
                |msg| Message::Chat(Box::new(msg)),
            )
        }
        ChatMessage::ResetSessionFinished {
            result,
            session_id,
            retained_chat,
            retained_message_ids,
            seq_base,
            gateway_user_generation,
        } => {
            if gateway_user_generation != app.session_state.gateway_user_generation {
                return Task::none();
            }
            app.get_session_runtime_mut(&session_id).history_reset_pending = false;
            match result {
                Ok(info) => {
                    if let Some(existing) =
                        app.session_state.sessions.iter_mut().find(|session| session.id == info.id)
                    {
                        *existing = info.clone();
                    }
                    for sessions in app.workspace_state.project_sessions.values_mut() {
                        if let Some(existing) =
                            sessions.iter_mut().find(|session| session.id == info.id)
                        {
                            *existing = info.clone();
                        }
                    }
                    app.mark_session_acp_rebuild_required(&session_id);
                    reset_runtime_history_snapshots(app, &session_id, &retained_chat);
                    let stream_save = &mut app.get_session_runtime_mut(&session_id).stream_save;
                    let generation = stream_save.generation.wrapping_add(1);
                    *stream_save = Default::default();
                    stream_save.seq_base = seq_base;
                    stream_save.generation = generation;
                    stream_save.expected_updated_ms = info.time.updated;
                    app.mark_session_history_reset_boundary(
                        session_id.clone(), retained_message_ids.clone(),
                    );
                    if app.session_state.active_session_id.as_deref() == Some(session_id.as_str()) {
                        app.chat_view.chat.clone_from(&retained_chat);
                        app.chat_view.chat_message_ids.clone_from(&retained_message_ids);
                        app.chat_view.active_session_view_state.updated_ms = info.time.updated;
                        app.invalidate_chat_ui_state();
                        app.sync_active_session_preferences();
                        app.rebuild_active_session_message_meta();
                        app.sync_active_session_from_chat();
                    }
                    app.store_session_chat_snapshot(
                        session_id.clone(),
                        crate::app::session::shared_chat_messages(retained_chat),
                        retained_message_ids,
                    );
                    let history = stream::changes::context(app)
                        .filter(|ctx| ctx.session_id == session_id)
                        .map_or_else(Task::none, |ctx| crate::app::subagents::collaboration::history(app, ctx));
                    Task::batch([history, stream::start_next(app, &session_id)])
                }
                Err(error) => {
                    app.push_localized_notification(
                        "重置会话失败: %s",
                        vec![format!("{}", error).into()],
                    );
                    stream::start_next(app, &session_id)
                }
            }
        }
        _ => Task::none(),
    }
}

pub(super) fn start(app: &mut App, mut item: QueueItem, keep: bool) -> Task<Message> {
    use desktop_session::message::chat::lifecycle::{StartGate, gate_start};
    #[cfg(not(target_arch = "wasm32"))]
    if crate::app::digital_employees::chat_picker::is_open(app) {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "请先选择要对话的数字员工", vec![]);
    }
    let employee_chat = app.current_session_runtime_ref().is_some_and(|runtime| runtime.is_employee_chat());
    #[cfg(not(target_arch = "wasm32"))]
    if employee_chat && app.current_session_runtime_ref().is_some_and(|runtime| {
        runtime.employee_target.is_none()
            && (app.session_state.active_session_id.is_none() || runtime.draft.is_some())
    }) {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "请先选择要对话的数字员工", vec![]);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if employee_chat && crate::app::digital_employees::chat::credential(app, &crate::app::config::gateway_client_endpoint()).is_none() {
        return app.show_localized_toast(crate::app::state::ToastKind::Error, "当前识矩账号无法访问该数字员工会话", vec![]);
    }
    if item.media_model.is_none()
        && let Some(model) = app.forced_draft_model()
    {
        if item.acp_agent.is_none() {
            let options = crate::app::components::input_panel::reasoning_selector::model_reasoning_effort_options(app, &model);
            item.reasoning_effort = item.reasoning_effort.filter(|effort| options.contains(&Some(*effort)));
        }
        item.model = Some(model);
        item.acp_model_source = AcpModelSource::SessionModel;
        item.acp_native_selection = None;
    }
    let active = app.session_state.active_session_id.is_some();
    let preparing = app.chat_view.active_session_view_state.ui_preparing;
    let base_ready = app.chat_view.active_session_view_state.base_ready;
    let item = match gate_start(
        app.current_session_runtime_mut(),
        item,
        keep,
        active,
        preparing,
        base_ready,
    ) {
        Ok(item) => item,
        Err(StartGate::HistoryQueued) => {
            return app.show_localized_toast(crate::app::state::ToastKind::Error, "会话历史正在加载，消息已保留在队列中", vec![]);
        }
        Err(StartGate::PermissionQueued) => return Task::none(),
    };
    if let Some(session_id) = app.session_state.active_session_id.clone() {
        let runtime = app.get_session_runtime_mut(&session_id);
        if !runtime.stream_save.dirty_records.is_empty() {
            runtime.request_lifecycle.queue.insert(0, item);
            if !keep {
                runtime.clear_input();
            }
            runtime.stream_save.failures = 0;
            return stream::flush_workflow_history(app, &session_id);
        }
    }
    app.session_state.agent_stream_id = app.session_state.agent_stream_id.wrapping_add(1);
    let stream_id = app.session_state.agent_stream_id;
    let mut save_tasks = Vec::new();
    let mut initial_save = Task::none();
    app.cache_active_session_chat();

    if app.session_state.active_session_id.is_none() {
        app.invalidate_project_chat_preferences_read();
        let id = id::descending(id::Prefix::Session, None)
            .unwrap_or_else(|_| format!("ses_{}", stream_id));
        let project_path = app.navigation_tabs.project_path.clone().unwrap_or_default();
        let inferred_project_id = desktop_session::message::chat::lifecycle::inferred_project_id(
            app.workspace_state.project_id.as_deref(),
            &project_path,
            app.workspace_state.project_sessions.get(&project_path).into_iter().flatten(),
            app.session_state.sessions.iter(),
        );
        if inferred_project_id.is_none() {
            if project_path.trim().is_empty() {
                app.set_localized_input_error(
                    crate::app::i18n::input::ErrorField::General,
                    "未选择项目，无法创建会话",
                    vec![],
                );
                return Task::none();
            }
            let directory = project_path.clone();
            return Task::perform(
                async move {
                    crate::app::message::project::helpers::resolve_gateway_project_id(&directory)
                        .await
                },
                move |result| {
                    Message::Chat(Box::new(ChatMessage::NewSessionProjectResolved {
                        project_path: project_path.clone(),
                        stream_id,
                        pending: Box::new(PendingSessionSend { item: item.clone(), keep }),
                        result,
                    }))
                },
            );
        }
        let resolved_project_id = inferred_project_id.unwrap_or_default();
        if let Some(placement) = app.navigation_sidebar.pending_new_session_placement.take() {
            save_tasks.push(crate::app::message::project::apply_new_session_placement(
                app,
                resolved_project_id,
                &id,
                placement,
            ));
        }
        let mut runtime = app.current_session_runtime();
        desktop_session::message::chat::lifecycle::initialize_draft(
            &mut runtime,
            project_path,
            app.chat_view.chat.len(),
        );
        if let Some(scope) = &mut runtime.acp_options_state.native_scope {
            scope.form = id.clone();
            scope.project = app.workspace_state.project_id.clone();
        }
        app.current_session_runtime_mut().acp_options_state.clear_native();
        app.current_session_runtime_mut().clear_input();
        app.session_state.input_editor = Default::default();
        app.session_state.input_text.clear();
        app.session_state.session_runtime_states.insert(id.clone(), runtime);
        if employee_chat {
            app.current_session_runtime_mut().clear_employee_chat();
        }
        app.reset_draft_full_access();
        app.session_state.active_session_id = Some(id);
        save_tasks.push(persist_session_reasoning_effort(app));
    }

    // Keep the editable bindings while queued. Only the main turn consumes them.
    let item = super::input::orchestration::main_turn(app, item);
    let request_started_ms = crate::app::time::now_ms();
    let mut chat = std::mem::take(&mut app.chat_view.chat);
    let mut message_ids = std::mem::take(&mut app.chat_view.chat_message_ids);
    let prepared = desktop_session::message::chat::lifecycle::prepare_request(
        app.current_session_runtime_mut(),
        item,
        &mut chat,
        &mut message_ids,
        request_started_ms,
    );
    app.chat_view.chat = chat;
    app.chat_view.chat_message_ids = message_ids;
    let desktop_session::message::chat::lifecycle::PreparedRequest {
        item,
        is_draft,
        request_history,
        request_query,
        appended_start_idx,
        appended_user_idx,
    } = prepared;
    let workflow_run = crate::app::impls::task_plan_run_active(
        item.workflow_mode_enabled,
        item.resume_history_only,
    );
    app.invalidate_chat_ui_for_message_idx(
        appended_start_idx.min(app.chat_view.chat.len().saturating_sub(1)),
    );
    if let Some(last_idx) = app.chat_view.chat.len().checked_sub(1) {
        app.invalidate_chat_ui_for_message_idx(last_idx);
    }
    app.sync_chat_message_estimated_heights_len();
    app.refine_chat_message_estimated_heights(appended_start_idx, app.chat_view.chat.len());
    app.chat_view.active_session_view_state.updated_ms = item.created_ms;
    app.rebuild_active_session_message_meta();
    if let Some(session_id) = app.session_state.active_session_id.clone() {
        app.store_session_chat_snapshot(
            session_id,
            crate::app::session::shared_chat_messages(app.chat_view.chat.clone()),
            app.chat_view.chat_message_ids.clone(),
        );
    }
    if !keep {
        app.current_session_runtime_mut().clear_input();
    }

    if let Some(session_id) = app.session_state.active_session_id.clone() {
        if let Some(wake) = crate::app::session_actions::wake_for_message(app, &session_id) {
            save_tasks.push(wake);
        }
        {
            let runtime = app.get_session_runtime_mut(&session_id);
            runtime.stream_save.generation = stream_id;
            desktop_session::message::chat::lifecycle::begin_request(
                runtime,
                item,
                stream_id,
                session_id.clone(),
                request_query,
                request_history,
                is_draft,
                request_started_ms,
                keep,
            );
        }
        app.sync_task_pet_from_runtime();

        if workflow_run && !employee_chat {
            let now = crate::app::time::now_ms();
            let save_draft_snapshot = is_draft
                && app.get_session_runtime(&session_id).stream_save.seq_base == 0
                && !app.chat_view.chat_message_ids.iter().any(Option::is_some);
            if save_draft_snapshot {
                let title = app.session_state.sessions
                    .iter()
                    .find(|s| s.id == session_id)
                    .map(|s| s.title.clone())
                    .unwrap_or_else(|| "新会话".to_string());
                let local = desktop_session::message::chat::lifecycle::session_snapshot(
                    session_id.clone(),
                    title,
                    app.chat_view.chat.clone(),
                    app.chat_view.chat_message_ids.clone(),
                    now,
                );
                let session_directory = current_session_directory(app)
                    .or_else(|| app.navigation_tabs.project_path.clone());
                initial_save = save_session_task(local, session_directory);
            }
            app.get_session_runtime_mut(&session_id).stream_save.failures = 0;
            save_tasks.push(stream::register_stream_session_messages(
                app,
                &session_id,
                appended_start_idx,
                app.chat_view.chat.len(),
                now,
                !save_draft_snapshot,
            ));
        }
    }

    app.sync_active_session_from_chat();
    let submit = message::after(Duration::from_millis(200), Message::Chat(Box::new(ChatMessage::SubmitTick)));
    save_tasks.push(submit);
    save_tasks.push(Task::done(Message::Chat(Box::new(ChatMessage::LoadInputPanelTodos))));
    if let Some(user_idx) = appended_user_idx {
        if user_idx == 0 {
            super::focus_chat_on_turn(app, user_idx);
        } else {
            save_tasks.push(super::scroll_chat_to_turn_top_task(app, user_idx));
        }
    } else if app.chat_view.chat_auto_scroll {
        save_tasks.push(super::scroll_chat_to_bottom_task(app));
    }
    initial_save.chain(Task::batch(save_tasks))
}
#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;
