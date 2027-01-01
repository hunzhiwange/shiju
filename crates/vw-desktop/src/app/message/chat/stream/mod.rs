#[allow(dead_code)]
pub(crate) mod delta_scheduler;
pub(super) mod draft;
pub(crate) use draft::refresh_pending_publication;
pub(crate) mod changes;
mod permissions;
mod questions;
mod steps;
mod stream_events;
mod todos;


#[cfg(test)]
#[path = "permission_tests.rs"]
mod permission_tests;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

use super::ChatMessage;
use desktop_session::session_gateway;
use crate::app::{App, Message, models};
use iced::Task;
#[cfg(all(test, not(target_arch = "wasm32")))]
use std::cell::RefCell;
#[cfg(all(test, not(target_arch = "wasm32")))]
use std::sync::Arc;
#[cfg(all(test, not(target_arch = "wasm32")))]
use std::sync::Mutex;

#[cfg(all(test, not(target_arch = "wasm32")))]
type SaveSessionHook = Arc<
    Mutex<Box<dyn FnMut(&models::ChatSession, Option<&str>) -> Option<std::path::PathBuf> + Send>>,
>;

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    static SAVE_SESSION_HOOK: RefCell<Option<SaveSessionHook>> = RefCell::new(None);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
struct SaveSessionHookGuard;

#[cfg(all(test, not(target_arch = "wasm32")))]
impl Drop for SaveSessionHookGuard {
    fn drop(&mut self) {
        SAVE_SESSION_HOOK.with(|hook| {
            *hook.borrow_mut() = None;
        });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn with_save_session_hook<R>(
    hook: impl FnMut(&models::ChatSession, Option<&str>) -> Option<std::path::PathBuf> + Send + 'static,
    f: impl FnOnce() -> R,
) -> R {
    SAVE_SESSION_HOOK.with(|slot| {
        *slot.borrow_mut() = Some(Arc::new(Mutex::new(Box::new(hook))));
    });
    let _guard = SaveSessionHookGuard;
    f()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn call_save_session_hook(
    session: &models::ChatSession,
    directory: Option<&str>,
) -> Option<Option<std::path::PathBuf>> {
    SAVE_SESSION_HOOK.with(|hook| {
        hook.borrow().as_ref().map(|hook| {
            let mut hook = hook.lock().expect("save session hook lock");
            hook(session, directory)
        })
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn gateway_save_session_for_stream(
    session: &models::ChatSession,
    directory: Option<&str>,
) -> Result<Option<std::path::PathBuf>, String> {
    #[cfg(test)]
    if let Some(result) = call_save_session_hook(session, directory) {
        return Ok(result);
    }

    session_gateway::gateway_save_session_result(crate::app::config::gateway_client_endpoint(), session, directory)
}

#[cfg(not(target_arch = "wasm32"))]
use desktop_session::message::chat::stream::snapshot_save::{
    STREAM_SESSION_SAVE_COORDINATOR, StreamSessionSaveResult,
};

#[cfg(not(target_arch = "wasm32"))]
fn stream_session_save_message(completed: Option<StreamSessionSaveResult>) -> Message {
    use desktop_session::message::chat::stream::snapshot_save::{
        SaveNotification, save_notification,
    };
    match save_notification(completed) {
        SaveNotification::Ack => Message::Chat(Box::new(ChatMessage::SessionSaveAck)),
        SaveNotification::None => Message::None,
        SaveNotification::Failed(error) => Message::Chat(Box::new(ChatMessage::SessionSaveFailed(error))),
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn save_session_task(
    session: models::ChatSession,
    directory: Option<String>,
) -> Task<Message> {
    Task::perform(
        async move { session_gateway::gateway_save_session_async(crate::app::config::gateway_client_endpoint(), &session, directory.as_deref()).await },
        |result| match result {
            Ok(_) => Message::Chat(Box::new(ChatMessage::SessionSaveAck)),
            Err(error) => {
                tracing::warn!(target: "vw_desktop", error = %error, "failed to save session");
                Message::Chat(Box::new(ChatMessage::SessionSaveFailed(error)))
            }
        },
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn save_session_task(
    session: models::ChatSession,
    directory: Option<String>,
) -> Task<Message> {
    #[cfg(test)]
    let save_hook = SAVE_SESSION_HOOK.with(|hook| hook.borrow().clone());
    Task::perform(
        async move {
            crate::app::message::spawn_blocking_opt(move || {
                let result = STREAM_SESSION_SAVE_COORDINATOR.save(
                    session,
                    directory,
                    |session, directory| {
                        #[cfg(test)]
                        if let Some(hook) = save_hook.as_ref() {
                            let mut hook = hook.lock().expect("save session hook lock");
                            return Ok(hook(session, directory));
                        }
                        let result = gateway_save_session_for_stream(session, directory);
                        if let Err(error) = &result {
                            tracing::warn!(
                                target: "vw_desktop",
                                session_id = %session.id,
                                directory = ?directory,
                                error = %error,
                                "failed to save stream session"
                            );
                        }
                        result
                    },
                );
                Some(result)
            })
            .await
        },
        stream_session_save_message,
    )
}

pub(super) fn session_directory_for_save(app: &App, session_id: &str) -> Option<String> {
    desktop_session::message::chat::stream::projection::directory_for_save(
        app.known_session_directory(session_id),
        app.navigation_tabs.project_path.as_deref(),
    )
}

pub(super) fn now_ms() -> u64 {
    crate::app::time::now_ms()
}

pub(super) fn load_session_or_default(app: &App, id: String) -> models::ChatSession {
    use desktop_session::message::chat::stream::projection::{ActiveSnapshot, load_snapshot};
    let active = (app.session_state.active_session_id.as_deref() == Some(id.as_str())).then(|| ActiveSnapshot {
        messages: &app.chat_view.chat,
        message_ids: &app.chat_view.chat_message_ids,
        calls: &app.chat_view.active_session_view_state.calls,
        steps: &app.chat_view.active_session_view_state.steps,
    });
    let cached = if active.is_none() {
        app.cached_chat_messages(&id)
            .map(|messages| (messages.iter().cloned().collect(), app.cached_chat_message_ids(&id)))
    } else {
        None
    };
    let info = app.session_state.sessions.iter().find(|session| session.id == id);
    let now = if info.is_none() { now_ms() } else { 0 };
    load_snapshot(id, info, active, cached, now)
}

pub(super) fn register_stream_session_messages(
    app: &mut App,
    session_id: &str,
    start: usize,
    end: usize,
    updated_ms: u64,
    flush_now: bool,
) -> Task<Message> {
    for index in start..end {
        stream_events::mark_agent_stream_session_dirty(app, session_id, index, updated_ms, None);
    }
    if flush_now {
        stream_events::save_latest_agent_stream_session(app, session_id)
    } else {
        stream_events::schedule_agent_stream_session_save(app, session_id)
    }
}

pub(crate) fn start_next(app: &mut App, session_id: &str) -> Task<Message> {
    let active = app.session_state.active_session_id.as_deref() == Some(session_id);
    let runtime = app.get_session_runtime_mut(session_id);
    if !runtime.stream_save.dirty_records.is_empty() {
        return Task::none();
    }
    let Some(item) = desktop_session::message::chat::stream::projection::take_ready_request(
        runtime,
        active,
    ) else {
        return Task::none();
    };
    super::session::start(app, item, true)
}

pub(super) use stream_events::save_latest_agent_stream_session as flush_workflow_history;

fn is_question_tool_name(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.eq_ignore_ascii_case("question")
        || trimmed.eq_ignore_ascii_case("askuserquestion")
        || trimmed.eq_ignore_ascii_case("ask_user_question")
}

pub(crate) fn confirmation_session_ids(app: &App) -> std::collections::BTreeSet<String> {
    let mut ids = std::collections::BTreeSet::new();
    for (session_id, calls) in &app.session_state.pending_question_tool_calls {
        if !calls.is_empty() && !session_id.is_empty() {
            ids.insert(session_id.clone());
        }
    }
    for req in &app.session_state.question_modal_requests {
        if !req.session_id.is_empty() {
            ids.insert(req.session_id.clone());
        }
    }
    if let Some(req) = app.session_state.question_modal_request.as_ref()
        && !req.session_id.is_empty()
    {
        ids.insert(req.session_id.clone());
    }
    for req in &app.session_state.permission_modal_requests {
        if !req.session_id.is_empty() {
            ids.insert(req.session_id.clone());
        }
    }
    if let Some(req) = app.session_state.permission_modal_request.as_ref()
        && !req.session_id.is_empty()
    {
        ids.insert(req.session_id.clone());
    }
    ids
}

pub(crate) fn sync_confirmation_sidebar<T>(
    app: &mut App,
    mutate: impl FnOnce(&mut App) -> T,
) -> T {
    let before = confirmation_session_ids(app);
    let out = mutate(app);
    if confirmation_session_ids(app) != before {
        app.session_ui_projection.sidebar.get_mut().take();
        app.main_windows.request_all_redraws();
    }
    out
}

pub(crate) fn clear_session_question_tool_call(
    app: &mut App,
    session_id: &str,
    call_id: Option<&str>,
) {
    let Some(call_id) = call_id.filter(|value| !value.trim().is_empty()) else {
        app.session_state.pending_question_tool_calls.remove(session_id);
        return;
    };
    let should_remove = if let Some(calls) =
        app.session_state.pending_question_tool_calls.get_mut(session_id)
    {
        calls.remove(call_id);
        calls.is_empty()
    } else {
        false
    };
    if should_remove {
        app.session_state.pending_question_tool_calls.remove(session_id);
    }
}

fn clear_request_question_tool_calls(app: &mut App, request_id: u64) {
    if let Some(session_id) = app.find_session_by_request_id(request_id) {
        sync_confirmation_sidebar(app, |app| {
            app.session_state.pending_question_tool_calls.remove(&session_id);
        });
    }
}

pub(crate) fn focus_pending_confirmation_for_session(app: &mut App, session_id: &str) {
    questions::focus_session_question(app, session_id);
    permissions::focus_session_permission(app, session_id);
}

pub fn update(app: &mut App, message: ChatMessage) -> Task<Message> {
    match message {
        ChatMessage::AgentStreamDelta(id, delta) => {
            stream_events::queue_agent_stream_delta(app, id, delta)
        }
        ChatMessage::McpAppPanelTick => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let mut failed = false;
                for runtime in app.session_state.session_runtime_states.values_mut() {
                    runtime.mcp_app_panels.retain(|panel| {
                        failed |= panel.failed();
                        !panel.finished()
                    });
                }
                if failed {
                    app.request_window_redraw();
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "MCP 应用加载或通信失败，请重试",
                        vec![],
                    );
                }
            }
            Task::none()
        }
        ChatMessage::AgentCollaboration(id, snapshot) => {
            stream_events::handle_collaboration(app, id, snapshot)
        }
        ChatMessage::AgentKnowledge(id, event) => {
            crate::app::message::knowledge_tool::stream(app, id, event)
        }
        ChatMessage::KnowledgeDisplay(action) => {
            crate::app::message::knowledge_tool::display(app, action)
        }
        ChatMessage::AgentToolLifecycle(id, event) => {
            let question_task = if is_question_tool_name(&event.name)
                && let Some(session_id) = app.find_session_by_request_id(id)
            {
                match event.kind {
                    gateway_chat_stream::GatewayChatToolEventKind::Start
                    | gateway_chat_stream::GatewayChatToolEventKind::Update
                        if matches!(
                            event.status,
                            gateway_chat_stream::GatewayChatToolStatus::Running
                                | gateway_chat_stream::GatewayChatToolStatus::Waiting
                        ) =>
                    {
                        sync_confirmation_sidebar(app, |app| {
                            app.session_state
                                .pending_question_tool_calls
                                .entry(session_id)
                                .or_default()
                                .insert(event.call_id.clone());
                        });
                        questions::poll_question_list_soon()
                    }
                    gateway_chat_stream::GatewayChatToolEventKind::Complete => {
                        sync_confirmation_sidebar(app, |app| {
                            clear_session_question_tool_call(
                                app,
                                &session_id,
                                Some(&event.call_id),
                            );
                        });
                        questions::handle_question_poll_tick()
                    }
                    _ => Task::none(),
                }
            } else {
                Task::none()
            };
            #[cfg(not(target_arch = "wasm32"))]
            let media_task = super::media_jobs::track_tool_job(app, id, &event);
            #[cfg(target_arch = "wasm32")]
            let media_task = Task::none();
            let knowledge_task = crate::app::message::knowledge_tool::tool(app, id, &event);
            let note_task = if event.kind == gateway_chat_stream::GatewayChatToolEventKind::Complete
                && event.status == gateway_chat_stream::GatewayChatToolStatus::Completed
                && app.find_session_by_request_id(id).is_some()
                && let Some(output) = event.payload.get("output").and_then(|v| v.as_str())
            {
                match event.name.as_str() {
                    config_tools::MEMO_CREATE_TOOL_ID => serde_json::from_str(output)
                        .map(crate::app::resource_tabs::memos::apply_remote_created)
                        .unwrap_or_else(|_| Task::none()),
                    config_tools::STICKY_CREATE_TOOL_ID => serde_json::from_str(output)
                        .map(crate::app::resource_tabs::stickies::apply_remote_created)
                        .unwrap_or_else(|_| Task::none()),
                    _ => Task::none(),
                }
            } else {
                Task::none()
            };
            let mut app_task = Task::none();
            #[cfg(not(target_arch = "wasm32"))]
            if event.kind == gateway_chat_stream::GatewayChatToolEventKind::Complete
                && event.status == gateway_chat_stream::GatewayChatToolStatus::Completed
                && let Some(session) = app.find_session_by_request_id(id)
                && let Some(data) = event
                    .payload
                    .get("result")
                    .and_then(|v| v.get("data"))
                    .or_else(|| event.payload.get("data"))
                && let Some(resource) = data.get("mcp_app")
            {
                let launch = crate::app::gateway_client().and_then(|client| {
                    let helper = crate::app::webview_runtime::webview_helper_candidates()
                        .into_iter()
                        .find(|path| path.is_file())
                        .ok_or_else(|| "MCP app helper unavailable".to_string())?;
                    crate::app::components::mcp_app_panel::McpAppPanel::launch(app.general_settings.desktop_locale,
                        &helper,
                        session.clone(),
                        resource,
                        event
                            .payload
                            .get("input")
                            .and_then(|value| {
                                value
                                    .as_str()
                                    .and_then(|text| serde_json::from_str(text).ok())
                                    .or_else(|| value.is_object().then(|| value.clone()))
                            })
                            .unwrap_or_else(|| serde_json::json!({})),
                        serde_json::json!({"content":data["content"],"structuredContent":data["structured_content"],"isError":data["is_error"]}),
                        client,
                    )
                    .map_err(|error| error.to_string())
                });
                match launch {
                    Ok(panel) => app.get_session_runtime_mut(&session).mcp_app_panels.push(panel),
                    Err(error) => {
                        app_task = app.show_localized_toast(
                            crate::app::state::ToastKind::Error,
                            "MCP 应用加载失败: %s",
                            vec![format!("{}", error).into()],
                        );
                    }
                }
            }
            let timing_task = steps::handle_agent_tool_lifecycle(app, id, &event);
            let delta_task = stream_events::queue_agent_tool_delta(app, id, event.legacy_delta());
            let refresh_task = session_tool_created_session(&event)
                .map(|(session_id, directory)| {
                    Task::perform(
                        async move {
                            let client = crate::app::gateway_client()?;
                            gateway_session::GatewaySessionClient::new(client.transport().clone())
                                .session_get::<session_info::Info>(
                                    &session_id,
                                    directory.as_deref(),
                                )
                                .await
                        },
                        |result| Message::Chat(Box::new(ChatMessage::VisibleTaskSessionLoaded(result))),
                    )
                })
                .unwrap_or_else(Task::none);
            Task::batch([
                timing_task,
                delta_task,
                refresh_task,
                app_task,
                media_task,
                knowledge_task,
                note_task,
                question_task,
            ])
        }
        ChatMessage::AgentModelRecovery(id, event) => {
            stream_events::handle_agent_model_recovery(app, id, event)
        }
        ChatMessage::AgentTodoContinuation(id) => {
            stream_events::handle_agent_todo_continuation(app, id)
        }
        ChatMessage::AgentCompactionStatus(id, completed) => {
            stream_events::handle_agent_compaction_status(app, id, completed)
        }
        ChatMessage::VisibleTaskSessionLoaded(result) => {
            match result {
                Ok(info) if info.is_visible_task() => {
                    crate::app::message::project::cache_external_session(app, info);
                }
                Ok(info) => tracing::warn!(
                    target: "vw_desktop",
                    session_id = %info.id,
                    "ignored SessionTool refresh for a non-visible session"
                ),
                Err(error) => tracing::warn!(
                    target: "vw_desktop",
                    error = %error,
                    "failed to refresh SessionTool-created session"
                ),
            }
            Task::none()
        }
        ChatMessage::AgentStreamDeltaFlush(session_id) => {
            stream_events::flush_agent_stream_delta(app, session_id)
        }
        ChatMessage::AgentStreamSessionSaveFlush(session_id) => {
            stream_events::flush_agent_stream_session_save(app, session_id)
        }
        ChatMessage::AgentStreamSessionDeltaSaved {
            session_id,
            generation,
            revision,
            updated_ms,
            result,
        } => stream_events::handle_agent_stream_session_delta_saved(
            app, session_id, generation, revision, updated_ms, result,
        ),
        ChatMessage::AgentContextLoaded(id, paths) => {
            stream_events::handle_agent_context_loaded(app, id, paths)
        }
        ChatMessage::AgentWorkflowNodeUpdate(id, raw_tool_block) => {
            stream_events::handle_agent_workflow_node_update(app, id, raw_tool_block)
        }
        ChatMessage::PlanRunSessionStarted {
            title_feedback,
            parent_request_id,
            parent_session_id,
            session_id,
            title,
            directory,
            query,
        } => {
            if let Some(feedback) = title_feedback {
                app.input_feedback.generated_session_titles.insert(session_id.clone(), feedback);
            }
            stream_events::handle_plan_run_session_started(
                app,
                parent_request_id,
                parent_session_id,
                session_id,
                title,
                directory,
                query,
            )
        }
        ChatMessage::PlanRunSessionDelta { session_id, delta } => {
            stream_events::queue_agent_session_delta(app, session_id, delta)
        }
        ChatMessage::PlanRunSessionWaiting(session_id) => {
            handle_plan_run_session_waiting(app, session_id)
        }
        ChatMessage::PlanRunSessionFinished(session_id) => {
            sync_confirmation_sidebar(app, |app| {
                app.session_state.pending_question_tool_calls.remove(&session_id);
            });
            stream_events::handle_plan_run_session_finished(app, session_id)
        }
        ChatMessage::PlanRunSessionCancelled(session_id) => {
            sync_confirmation_sidebar(app, |app| {
                app.session_state.pending_question_tool_calls.remove(&session_id);
            });
            stream_events::handle_plan_run_session_finished(app, session_id)
        }
        ChatMessage::AgentStepStart(id, session_id, step_index, created_ms, model) => {
            let delta_task = stream_events::flush_agent_stream_delta_for_request(app, id);
            Task::batch([
                delta_task,
                steps::handle_agent_step_start(app, id, session_id, step_index, created_ms, model),
            ])
        }
        ChatMessage::AgentStepFinish(
            id,
            session_id,
            step_index,
            finished_ms,
            usage,
            finish_reason,
            model,
        ) => {
            let delta_task = stream_events::flush_agent_stream_delta_for_request(app, id);
            Task::batch([
                delta_task,
                steps::handle_agent_step_finish(
                    app,
                    id,
                    session_id,
                    step_index,
                    finished_ms,
                    usage,
                    finish_reason,
                    model,
                ),
            ])
        }
        ChatMessage::SessionSaveAck => Task::none(),
        ChatMessage::SessionSaveFailed(error) if error.contains("session history conflict") => {
            app.show_localized_toast(
                crate::app::state::ToastKind::Info,
                "会话保存冲突，已保留现有历史",
                vec![],
            )
        }
        ChatMessage::SessionSaveFailed(_) => app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "会话保存失败，请稍后重试",
            vec![],
        ),
        ChatMessage::AgentStepCostLoaded(_id, session_id, step_index, resolved_model, cost) => {
            steps::handle_agent_step_cost_loaded(app, session_id, step_index, resolved_model, cost)
        }
        ChatMessage::AgentPostToolRound(id, session_id, step_index) => {
            stream_events::handle_agent_post_tool_round(app, id, session_id, step_index)
        }
        ChatMessage::SessionSummaryReloaded(result) => {
            match result {
                Ok(info) => {
                    draft::apply_published_title(app, &info);
                    desktop_session::message::chat::stream::projection::apply_summary(
                        app.session_state.sessions.iter_mut().chain(app.workspace_state.project_sessions.values_mut().flatten()),
                        &info,
                    );
                }
                Err(error) => tracing::warn!(%error, "failed to reload session summary"),
            }
            Task::none()
        }
        ChatMessage::AgentChangesUpdated(id, event) => {
            changes::on_stream(app, id, &event.session_id, Some(&event))
        }
        ChatMessage::AgentChangesReconnected(id, session) => {
            changes::on_stream(app, id, &session, None)
        }
        ChatMessage::ChangeCard(action) => changes::on_card(app, action),
        ChatMessage::SessionChangesLoaded(reply) => {
            let turn = reply.summary_turn().map(str::to_owned);
            if let Some(ctx) = changes::context(app)
                && app.session_state.changes.apply(&ctx, reply)
            {
                let sync = crate::app::message::git::diff::sync(app, &ctx);
                return match turn {
                    Some(turn) => Task::batch([sync, changes::refresh_card(app, &turn)]),
                    None => sync,
                };
            }
            Task::none()
        }
        ChatMessage::AgentSessionDiffSummary(id, session_id, summary) => {
            let active_request = app.session_state.session_runtime_states
                .get(&session_id)
                .and_then(|runtime| runtime.request_lifecycle.active_agent_request.as_ref());
            desktop_session::message::chat::stream::projection::apply_diff_summary(
                app.session_state.sessions.iter_mut().chain(app.workspace_state.project_sessions.values_mut().flatten()),
                &session_id,
                &summary,
                id,
                active_request.map(|request| request.id),
            );
            Task::none()
        }
        ChatMessage::AgentStreamDone(id, usage, assistant_message_id, parent_message_id) => {
            clear_request_question_tool_calls(app, id);
            crate::app::message::knowledge_tool::finish(app, id, assistant_message_id.as_deref());
            stream_events::handle_agent_stream_done(
                app,
                id,
                usage,
                assistant_message_id,
                parent_message_id,
            )
        }
        ChatMessage::DraftResponseReloaded {
            id,
            usage,
            assistant_message_id,
            parent_message_id,
            publication,
        } => stream_events::complete_agent_stream(
            app,
            id,
            usage,
            assistant_message_id,
            parent_message_id,
            publication.map(|value| *value),
        ),
        ChatMessage::DraftPublicationRefreshed { gateway_user_generation, session_id, publication } => {
            if gateway_user_generation != app.session_state.gateway_user_generation
                || !app.session_state.session_runtime_states.get(&session_id).is_some_and(|runtime| {
                    runtime.draft_publication_pending && !runtime.request_lifecycle.is_requesting
                })
            {
                return Task::none();
            }
            draft::publish(app, &session_id, *publication)
        }
        ChatMessage::PublishedSessionTitleLoaded(info) => {
            draft::apply_published_title(app, &info);
            Task::none()
        }
        ChatMessage::AgentStreamCancelled(id, message_ids) => {
            clear_request_question_tool_calls(app, id);
            crate::app::message::knowledge_tool::finish(app, id, message_ids.as_ref().map(|ids| ids.0.as_str()));
            handle_agent_stream_cancelled(app, id, message_ids)
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::AgentStreamStopFinished(id, _)
        | ChatMessage::AgentStreamError(id, _)
        | ChatMessage::AgentStreamTurnFailed { id, .. }
            if crate::app::digital_employees::chat::request_is_retired(app, id) => Task::none(),
        ChatMessage::AgentStreamStopFinished(id, Ok(false))
            if app.find_session_by_request_id(id)
                .is_some_and(|session| {
                    let runtime = app.get_session_runtime(&session);
                    runtime.is_employee_chat()
                        || runtime.request_lifecycle.pending_collaboration_stop == Some(id)
                }) =>
        {
            app.show_localized_toast(crate::app::state::ToastKind::Warning, "网关尚未确认停止，请稍后重试", vec![])
        }
        ChatMessage::AgentStreamStopFinished(_, result) => match result {
            Ok(_) => Task::none(),
            Err(error) => app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "停止后台请求失败：%s",
                vec![format!("{}", error).into()],
            ),
        },
        ChatMessage::AgentStreamError(id, err) => {
            if err.starts_with("gateway stream failed: 410 ")
                && let Some(session_id) = app.find_session_by_request_id(id)
                && let Some(runtime) = app.session_state.session_runtime_states.get(&session_id)
                && let (Some(draft), Some(request)) =
                    (&runtime.draft, &runtime.request_lifecycle.active_agent_request)
            {
                return draft::recover_expired_replay(
                    id,
                    err,
                    session_id,
                    draft.directory.clone(),
                    request.query.clone(),
                );
            }
            clear_request_question_tool_calls(app, id);
            crate::app::message::knowledge_tool::finish(app, id, None);
            stream_events::handle_agent_stream_error(app, id, err)
        }
        ChatMessage::AgentStreamTurnFailed { id, error, assistant_id, user_id } => {
            clear_request_question_tool_calls(app, id);
            crate::app::message::knowledge_tool::finish(app, id, Some(&assistant_id));
            stream_events::settle_agent_stream_error(app, id, error, Some((assistant_id, user_id)))
        }
        ChatMessage::DraftReplayChecked { id, error, recovered } => match recovered {
            Some(recovered) => draft::complete_recovered(app, id, *recovered),
            None => stream_events::handle_agent_stream_error(app, id, error),
        },
        ChatMessage::QuestionPollTick => questions::handle_question_poll_tick(),
        ChatMessage::PermissionPollTick => permissions::handle_permission_poll_tick(app),
        ChatMessage::LoadInputPanelTodos => todos::handle_load_input_panel_todos(app),
        ChatMessage::TodoPollTick => todos::handle_todo_poll_tick(app),
        ChatMessage::QuestionListLoaded(res) => {
            let task = questions::handle_question_list_loaded(app, res);
            Task::batch([task, crate::app::session_actions::reconcile(app)])
        }
        ChatMessage::PermissionListLoaded(res) => {
            let task = permissions::handle_permission_list_loaded(app, res);
            Task::batch([task, crate::app::session_actions::reconcile(app)])
        }
        ChatMessage::InputPanelTodosLoaded(session_id, res) => {
            todos::handle_input_panel_todos_loaded(app, session_id, res)
        }
        ChatMessage::QuestionOptionToggled(q_idx, label) => {
            questions::handle_question_option_toggled(app, q_idx, label)
        }
        ChatMessage::QuestionCustomChanged(q_idx, value) => {
            questions::handle_question_custom_changed(app, q_idx, value)
        }
        ChatMessage::QuestionSubmit => questions::handle_question_submit(app),
        ChatMessage::QuestionReject => questions::handle_question_reject(app),
        ChatMessage::QuestionReplySubmitted(res) => questions::handle_question_reply_submitted(res),
        ChatMessage::QuestionRejected(res) => questions::handle_question_rejected(res),
        ChatMessage::PermissionApproveOnce => permissions::handle_permission_approve_once(app),
        ChatMessage::PermissionApproveAlways => permissions::handle_permission_approve_always(app),
        ChatMessage::PermissionApproveAllAlways => {
            permissions::handle_permission_approve_all_always(app)
        }
        ChatMessage::PermissionReject => permissions::handle_permission_reject(app),
        ChatMessage::PermissionSelectRequest(request_id) => {
            permissions::handle_permission_select_request(app, request_id)
        }
        ChatMessage::ToggleFullAccessPermission => {
            permissions::handle_toggle_full_access_permission(app)
        }
        ChatMessage::SessionFullAccessLoaded { session_id, full_access } => {
            if app.session_state.active_session_id.as_deref() == Some(session_id.as_str()) {
                app.restore_session_full_access(&session_id, full_access);
            }
            Task::none()
        }
        ChatMessage::SessionFullAccessSaved { session_id, previous, result } => {
            permissions::handle_full_access_saved(app, &session_id, previous, result)
        }
        ChatMessage::PermissionReplySubmitted(res) => {
            permissions::handle_permission_reply_submitted(app, res)
        }
        _ => Task::none(),
    }
}

pub(crate) use desktop_session::message::chat::stream::tool_session::session_tool_created_session;

fn handle_plan_run_session_waiting(app: &mut App, session_id: String) -> Task<Message> {
    let session_id = session_id.trim();
    if session_id.is_empty() || !app.session_state.sessions.iter().any(|session| session.id == session_id) {
        return Task::none();
    }

    let flush_task = stream_events::flush_agent_stream_delta(app, session_id.to_string());
    app.get_session_runtime_mut(session_id).request_lifecycle.is_requesting = true;
    app.sync_task_pet_from_runtime();
    Task::batch([
        flush_task,
        questions::handle_question_poll_tick(),
        permissions::handle_permission_poll_tick(app),
    ])
}

fn handle_agent_stream_cancelled(
    app: &mut App,
    id: u64,
    message_ids: Option<(String, String)>,
) -> Task<Message> {
    use desktop_session::message::chat::stream::stream_events::{
        begin_terminal, complete_terminal_messages, continuation_item, leading_guide_count,
    };

    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    stream_events::clear_model_recovery(app, &session_id);
    stream_events::settle_interrupted_compaction(
        app,
        &session_id,
        crate::app::components::chat_panel::message_view::COMPACTION_CANCELLED_TEXT,
    );
    let _ = stream_events::flush_agent_stream_delta(app, session_id.clone());
    let is_active_session = app.session_state.active_session_id.as_ref() == Some(&session_id);
    let has_committed_turn = message_ids.is_some();
    let (terminal, guide_request) = {
        let runtime = app.get_session_runtime_mut(&session_id);
        let lifecycle = &mut runtime.request_lifecycle;
        let guide_request = if std::mem::take(&mut lifecycle.guide_yield_requested)
            && has_committed_turn
        {
            lifecycle.active_agent_request.clone()
        } else {
            None
        };
        (begin_terminal(runtime), guide_request)
    };
    let completed_ms = now_ms();
    let chat = if is_active_session {
        Some(std::mem::take(&mut app.chat_view.chat))
    } else {
        app.cached_chat_messages(&session_id).map(|messages| messages.to_vec())
    };
    let mut tail_idx = None;
    if let Some(mut chat) = chat {
        tail_idx = chat.iter().rposition(|message| message.role == models::ChatRole::Assistant);
        if let Some(index) = tail_idx {
            complete_terminal_messages(&mut chat[..=index], &terminal, completed_ms);
        }
        if let Some(request) = guide_request {
            let item = continuation_item(&request, chat.clone(), completed_ms);
            let queue = &mut app.get_session_runtime_mut(&session_id).request_lifecycle.queue;
            queue.insert(leading_guide_count(queue), item);
        }
        let ids = if is_active_session {
            app.chat_view.chat = chat.clone();
            app.chat_view.chat_message_ids.clone()
        } else {
            app.cached_chat_message_ids(&session_id).unwrap_or_else(|| vec![None; chat.len()])
        };
        app.store_session_chat_snapshot(
            session_id.clone(),
            crate::app::session::shared_chat_messages(chat),
            ids,
        );
    }
    if let Some((assistant_id, user_id)) = message_ids {
        stream_events::confirm_cancelled_turn_ids(app, &session_id, id, assistant_id, user_id);
    }
    if let Some(index) = tail_idx {
        stream_events::mark_agent_stream_session_dirty(app, &session_id, index, completed_ms, None);
    }
    let save_task = stream_events::force_save_agent_stream_session(app, &session_id);
    crate::app::state::clear_pending_guide_handoff(id);
    desktop_session::message::chat::stream::projection::cancel_runtime(
        app.get_session_runtime_mut(&session_id),
    );
    app.sync_task_pet_from_runtime();
    if is_active_session {
        app.popover_visibility.send_mode = false;
        app.finalize_stream_text();
        app.sync_active_session_from_chat();
    }
    let refresh = if has_committed_turn {
        stream_events::refresh_committed_chat(app, &session_id)
    } else {
        Task::none()
    };
    save_task.chain(refresh).chain(start_next(app, &session_id))
}

pub(in crate::app) fn stop_agent_stream(app: &mut App, session_id: &str) -> Task<Message> {
    stream_events::clear_model_recovery(app, session_id);
    let Some(request) =
        app.get_session_runtime(session_id).request_lifecycle.active_agent_request.clone()
    else {
        return Task::none();
    };
    let collaboration = if request.collaboration.is_some() {
        let lifecycle = &mut app.get_session_runtime_mut(session_id).request_lifecycle;
        // Keep the versioned stop queued if acceptance races the pending stop.
        let run = lifecycle.collaboration_runs.get(&request.id).map(|s| s.run.clone());
        if run.is_none() {
            lifecycle.pending_collaboration_stop = Some(request.id);
        }
        run
    } else {
        None
    };
    if let Some(run) = &collaboration
        && let Some(task) = crate::app::subagents::collaboration::stop_active(
            app, session_id, &run.parent_message_id,
        )
    {
        return task;
    }
    let request_id = crate::app::impls::desktop_stream_request_id(&request);
    let workflow = crate::app::impls::task_plan_run_active(
        request.workflow_mode_enabled,
        request.resume_history_only,
    );
    let id = request.id;
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            let client = vw_gateway_client::GatewayClient::new(endpoint)?;
            if let Some(run) = collaboration {
                return gateway_session::GatewaySessionClient::new(client.transport().clone())
                    .stop_collaboration(
                        &run.parent_session_id,
                        &run.run_id,
                        request.root.as_deref(),
                        run.seq,
                    )
                    .await
                    .map(|_| true)
                    .map_err(|error| error.to_string());
            }
            if let Some(send) = &request.collaboration {
                let parent = (!send.new_parent).then_some(request.session.as_str());
                return gateway_session::GatewaySessionClient::new(client.transport().clone())
                    .stop_pending_collaboration(&request_id, request.root.as_deref(), parent)
                    .await;
            }
            desktop_session::message::chat::stream::projection::stop_stream(
                &client,
                &request_id,
                workflow,
            )
            .await
        },
        move |result| Message::Chat(Box::new(ChatMessage::AgentStreamStopFinished(id, result))),
    )
}
