use desktop_session::message::chat::stream::stream_events::{
    self as domain, TerminalTailCalibration,
};
use desktop_session::message::chat::stream::stream_events::{
    append_stream_delta_to_tail, apply_stream_done_message_ids, leading_guide_count,
    message_ids_tail,
};

use super::{now_ms, session_directory_for_save, start_next};
use crate::app::message::ProjectMessage;
use crate::app::message::chat::scroll_chat_to_bottom_task;
use crate::app::state::{QuickMessageGitCommitAction, QuickMessageHandoffState};
use crate::app::ui::chat;
use crate::app::{App, Message, models};
use iced::Task;
use session_info;
use std::time::Duration;
use tracing::info;

pub(super) fn handle_collaboration(
    app: &mut App,
    id: u64,
    snapshot: std::sync::Arc<vw_api_session::CollaborationSnapshot>,
) -> Task<Message> {
    let Some(local) = app.find_session_by_request_id(id) else { return Task::none() };
    let state = &mut app.session_state;
    let Some(runtime) = state.session_runtime_states.get(&local) else { return Task::none() };
    let lifecycle = &runtime.request_lifecycle;
    let Some(request) = lifecycle.active_agent_request.as_ref() else { return Task::none() };
    let Some(send) = &request.collaboration else { return Task::none() };
    let run = &snapshot.run;
    let parent = &run.parent_session_id;
    if run.request_id != crate::app::impls::desktop_stream_request_id(request)
        || lifecycle.collaboration_runs.get(&id).is_some_and(|old| {
            old.run.run_id != run.run_id
                || old.run.parent_message_id != run.parent_message_id
                || old.run.parent_session_id != *parent
                || old.run.seq >= run.seq
        })
    {
        return Task::none();
    }
    // A first collaboration gets a server-assigned parent. Keep the original
    // subscription unchanged so reconnects replay the same request fingerprint.
    if local != *parent {
        if !send.new_parent
            || runtime.draft.is_none()
            || request.session != local
            || state.session_runtime_states.contains_key(parent)
        {
            return Task::none();
        }
        let runtime = state.session_runtime_states.remove(&local).expect("active draft");
        state.session_runtime_states.insert(parent.clone(), runtime);
        if let Some(chat) = state.session_chat_cache.remove(&local) {
            state.session_chat_cache.insert(parent.clone(), chat);
        }
        if let Some(ids) = state.session_chat_message_id_cache.remove(&local) {
            state.session_chat_message_id_cache.insert(parent.clone(), ids);
        }
        if let Some(effort) = state.session_reasoning_efforts.remove(&local) {
            state.session_reasoning_efforts.insert(parent.clone(), effort);
        }
        if state.active_session_id.as_ref() == Some(&local) {
            state.active_session_id = Some(parent.clone());
        }
    }
    let parent = parent.clone();
    let lifecycle = &mut app.get_session_runtime_mut(&parent).request_lifecycle;
    lifecycle.collaboration_runs.insert(id, snapshot.clone());
    let stop = lifecycle.pending_collaboration_stop.take() == Some(id);
    let refresh = crate::app::subagents::collaboration::stream(app, &parent, snapshot);
    if stop {
        return Task::batch([refresh, super::stop_agent_stream(app, &parent)]);
    }
    refresh
}

pub(super) fn stream_delta_flush_interval(app: &App, session_id: &str) -> Duration {
    desktop_session::message::chat::stream::stream_events::stream_delta_flush_interval(
        app.session_state.active_session_id.as_deref(),
        session_id,
    )
}

fn calibrate_stream_tail_at_terminal(
    app: &mut App,
    session_id: &str,
    chat: &mut [models::ChatMessage],
    now: u64,
) -> Option<TerminalTailCalibration> {
    let message_idx = app
        .get_session_runtime(session_id)
        .stream_tail_state
        .message_idx()
        .filter(|idx| {
            chat.get(*idx).is_some_and(|message| message.role == models::ChatRole::Assistant)
        })
        .or_else(|| chat.iter().rposition(|message| message.role == models::ChatRole::Assistant))?;
    let message = &mut chat[message_idx];
    let (thinks, _visible, thinking_open) = chat::split_think(&message.content);
    let estimated_height =
        crate::app::components::chat_panel::message_view::estimate_message_height_rough(
            &message.content,
        );
    desktop_session::message::chat::stream::stream_events::calibrate_terminal_tail(
        &mut app.get_session_runtime_mut(session_id).stream_tail_state,
        message,
        message_idx,
        thinks.len(),
        thinking_open,
        estimated_height,
        now,
    )
}

fn apply_active_terminal_tail_calibration(app: &mut App, calibration: TerminalTailCalibration) {
    app.chat_interaction.chat_stream_think_msg_idx = Some(calibration.message_idx);
    app.chat_interaction.chat_stream_think_count = calibration.think_count;
    app.chat_interaction.chat_stream_think_open_idx = calibration
        .thinking_open
        .then(|| calibration.think_count.saturating_sub(1))
        .filter(|_| calibration.think_count > 0);
    app.apply_stream_tail_estimated_height(calibration.message_idx, calibration.estimated_height);
}

fn completed_handoff_prompt(chat: &[models::ChatMessage]) -> Option<String> {
    chat.iter()
        .rev()
        .find(|message| matches!(message.role, models::ChatRole::Assistant))
        .map(|message| chat::split_think(&message.content).1)
        .map(|content| content.trim().to_string())
        .filter(|content| !content.is_empty())
}

fn complete_quick_message_handoff(
    app: &mut App,
    request_id: u64,
    session_id: &str,
    chat: &[models::ChatMessage],
) -> Option<Task<Message>> {
    let current_project = crate::app::components::git_panel::git_repo_path_for_app(app)
        .or_else(|| app.navigation_tabs.project_path.clone());
    let prompt = completed_handoff_prompt(chat);
    match domain::complete_commit_handoff(
        app.session_state.quick_message_handoff.as_ref(),
        request_id,
        session_id,
        prompt.as_deref(),
        current_project.as_deref(),
    ) {
        domain::CommitHandoff::Unrelated => None,
        domain::CommitHandoff::Warning(message) => {
            app.session_state.quick_message_handoff = None;
            app.git.git_commit_in_progress = false;
            Some(app.show_localized_toast(crate::app::state::ToastKind::Warning, message, vec![]))
        }
        domain::CommitHandoff::Commit { title, summary, action } => {
            app.git.git_commit_type = None;
            app.git.git_commit_scope.clear();
            app.git.git_commit_message = title;
            app.git.git_commit_description = summary;
            app.git.git_commit_description_editor =
                iced::widget::text_editor::Content::with_text(&app.git.git_commit_description);
            app.session_state.quick_message_handoff = None;
            app.git.git_commit_in_progress = false;
            let message = match action {
                QuickMessageGitCommitAction::StageAllAndCommit => {
                    crate::app::message::GitMessage::CommitAll
                }
                QuickMessageGitCommitAction::CommitSelected => {
                    crate::app::message::GitMessage::CommitSelected
                }
            };
            Some(Task::done(Message::Git(Box::new(message))))
        }
    }
}

fn prepare_scroll_for_active_stream_growth(app: &mut App) {
    if app.chat_view.chat_auto_scroll {
        app.chat_view.chat_virtualizer.snap_to_tail();
    } else {
        app.chat_view.chat_virtualizer.preserve_current_anchor_around();
    }
    app.sync_chat_scroll_compat_fields();
}

fn finish_active_stream_tail_update(
    app: &mut App,
    session_id: String,
    changed_idx: usize,
    now: u64,
    previous_content_len: Option<usize>,
) -> Task<Message> {
    let stream_render_state =
        std::mem::take(&mut app.get_session_runtime_mut(&session_id).stream_render_state);
    app.update_streaming_render_cache(changed_idx, &stream_render_state);
    app.get_session_runtime_mut(&session_id).stream_render_state = stream_render_state;
    if let Some(entry) = app.chat_view.chat_render_cache.get(&changed_idx) {
        if let Some(streaming) = entry.streaming.as_ref() {
            if app.chat_view.chat_visible_text_cache.len() <= changed_idx {
                app.chat_view.chat_visible_text_cache.resize(changed_idx + 1, None);
            }
            app.chat_view.chat_visible_text_cache[changed_idx] =
                Some(streaming.visible_text.clone());
        } else if let Some(visible_text) =
            app.chat_view.chat_visible_text_cache.get_mut(changed_idx)
        {
            *visible_text = None;
        }
        if let Some(copy_hash) = entry.copy_content_hash {
            if app.chat_view.chat_copy_hash_cache.len() <= changed_idx {
                app.chat_view.chat_copy_hash_cache.resize(changed_idx + 1, None);
            }
            app.chat_view.chat_copy_hash_cache[changed_idx] = Some(copy_hash);
        } else if let Some(copy_hash) = app.chat_view.chat_copy_hash_cache.get_mut(changed_idx) {
            *copy_hash = None;
        }
    } else {
        if let Some(visible_text) = app.chat_view.chat_visible_text_cache.get_mut(changed_idx) {
            *visible_text = None;
        }
        if let Some(copy_hash) = app.chat_view.chat_copy_hash_cache.get_mut(changed_idx) {
            *copy_hash = None;
        }
    }
    app.session_state.session_chat_cache.remove(&session_id);
    app.session_state.session_chat_message_id_cache.remove(&session_id);
    prepare_scroll_for_active_stream_growth(app);
    app.sync_task_pet_from_runtime();
    let (estimated_height, stream_generation) = {
        let tail_state = &mut app.get_session_runtime_mut(&session_id).stream_tail_state;
        tail_state.advance_ui_generation();
        (tail_state.estimated_height(), tail_state.begin_ui_preparation())
    };
    app.apply_stream_tail_estimated_height(changed_idx, estimated_height);

    if let Some(stream_generation) = stream_generation {
        app.get_session_runtime_mut(&session_id)
            .stream_tail_state
            .finish_ui_preparation(stream_generation);
    }

    app.chat_view.active_session_view_state.updated_ms = now;
    app.refresh_active_session_tail_message_meta(changed_idx);

    mark_agent_stream_session_dirty(app, &session_id, changed_idx, now, previous_content_len);
    let save_task = schedule_agent_stream_session_save(app, &session_id);

    if app.chat_view.chat_virtualizer.focused_turn_overflows() {
        Task::batch([scroll_chat_to_bottom_task(app), save_task])
    } else if app.chat_view.chat_virtualizer.should_follow_tail_after_growth()
        && let Some(scroll) = super::super::throttled_stream_autoscroll_task(app)
    {
        Task::batch([scroll, save_task])
    } else {
        save_task
    }
}

fn refresh_stream_replacement_projection(app: &mut App, session_id: &str, message_idx: usize) {
    let generation = app
        .session_state
        .session_runtime_states
        .get(session_id)
        .and_then(|runtime| runtime.request_lifecycle.active_agent_request.as_ref())
        .map_or(0, |request| request.id);
    let mut render =
        std::mem::take(&mut app.get_session_runtime_mut(session_id).stream_render_state);
    if let Some(content) =
        app.chat_view.chat.get(message_idx).map(|message| message.content.as_str())
    {
        render.begin(session_id, generation, message_idx, content);
        let _ = render.replace_from_stable_boundary(session_id, generation, message_idx, content);
    }
    app.get_session_runtime_mut(session_id).stream_render_state = render;
}

pub(super) fn schedule_agent_stream_session_save(app: &mut App, session_id: &str) -> Task<Message> {
    let runtime = app.get_session_runtime_mut(session_id);
    if runtime.stream_save.dirty_records.is_empty() {
        return Task::none();
    }
    let delay = runtime.stream_save.schedule(runtime.is_plan_run_session);
    if let Some(delay) = delay {
        crate::app::message::after(
            delay,
            Message::Chat(Box::new(super::ChatMessage::AgentStreamSessionSaveFlush(
                session_id.into(),
            ))),
        )
    } else {
        Task::none()
    }
}

pub(super) fn mark_agent_stream_session_dirty(
    app: &mut App,
    session_id: &str,
    index: usize,
    updated_ms: u64,
    previous_content_len: Option<usize>,
) {
    let writes_workflow_parent =
        app.session_state.session_runtime_states.get(session_id).is_some_and(|runtime| {
            !runtime.is_plan_run_session
                && !runtime.is_employee_chat()
                && runtime.request_lifecycle.active_agent_request.as_ref().is_some_and(|request| {
                    crate::app::impls::task_plan_run_active(
                        request.workflow_mode_enabled,
                        request.resume_history_only,
                    )
                })
        });
    if !writes_workflow_parent {
        return;
    }
    let is_active = app.session_state.active_session_id.as_deref() == Some(session_id);
    let seq_no = app
        .session_state
        .session_runtime_states
        .get(session_id)
        .map_or(0, |runtime| runtime.stream_save.seq_base)
        + index as u64;
    let message = if is_active {
        app.chat_view.chat.get(index).map(|source| {
            let (message, _cloned) = app
                .session_state
                .session_runtime_states
                .get_mut(session_id)
                .map(|runtime| runtime.stream_save.snapshot(source, seq_no, previous_content_len))
                .unwrap_or_else(|| (source.clone(), true));
            #[cfg(test)]
            if _cloned {
                crate::app::components::chat_panel::performance::record_chat_message_clone(
                    source.content.len(),
                );
            }
            message
        })
    } else {
        app.cached_chat_messages(session_id).and_then(|messages| messages.get(index).cloned())
    };
    let Some(message) = message else {
        return;
    };
    let message_id = if is_active {
        app.chat_view.chat_message_ids.get(index).cloned().flatten()
    } else {
        app.session_state
            .session_chat_message_id_cache
            .get(session_id)
            .and_then(|ids| ids.get(index))
            .cloned()
            .flatten()
    };
    let base_updated_ms = app
        .session_state
        .sessions
        .iter()
        .find(|session| session.id == session_id)
        .map_or(0, |session| session.time.updated);
    let request_generation = app
        .session_state
        .session_runtime_states
        .get(session_id)
        .and_then(|runtime| runtime.request_lifecycle.active_agent_request.as_ref())
        .map(|request| request.id);
    let runtime = app.get_session_runtime_mut(session_id);
    runtime.stream_save.mark(
        session_ui_types::SessionMessageRecord { seq_no, message_id, message },
        base_updated_ms,
        request_generation,
    );
    app.chat_view.active_session_view_state.updated_ms = updated_ms;
}

pub(super) fn flush_agent_stream_session_save(app: &mut App, session_id: String) -> Task<Message> {
    let should_save = {
        let runtime = app.get_session_runtime_mut(&session_id);
        std::mem::take(&mut runtime.stream_save.flush_scheduled)
    };
    if !should_save {
        return Task::none();
    }

    save_latest_agent_stream_session(app, &session_id)
}

fn clear_agent_stream_session_save_flush(app: &mut App, session_id: &str) {
    app.get_session_runtime_mut(session_id).stream_save.flush_scheduled = false;
}

pub(in crate::app::message::chat) fn save_latest_agent_stream_session(
    app: &mut App,
    session_id: &str,
) -> Task<Message> {
    let directory = session_directory_for_save(app, session_id);
    let runtime = app.get_session_runtime_mut(session_id);
    let Some((generation, revision, delta)) =
        runtime.stream_save.prepare(session_id, runtime.is_plan_run_session, now_ms())
    else {
        return Task::none();
    };
    let updated_ms = delta.updated_ms;
    let saved_session_id = session_id.to_string();
    let result_session_id = session_id.to_string();
    Task::perform(
        async move {
            desktop_session::session_gateway::gateway_session_message_delta_async(
                crate::app::config::gateway_client_endpoint(),
                &saved_session_id,
                directory.as_deref(),
                &delta,
            )
            .await
            .map(|_| ())
        },
        move |result| {
            Message::Chat(Box::new(super::ChatMessage::AgentStreamSessionDeltaSaved {
                session_id: result_session_id.clone(),
                generation,
                revision,
                updated_ms,
                result,
            }))
        },
    )
}

pub(super) fn handle_agent_stream_session_delta_saved(
    app: &mut App,
    session_id: String,
    generation: u64,
    revision: u64,
    updated_ms: u64,
    result: Result<(), desktop_session::session_gateway::SessionMessageDeltaSaveError>,
) -> Task<Message> {
    use desktop_session::message::chat::stream::save::{SaveOutcome, SessionMessageDeltaSaveError};
    let runtime = app.get_session_runtime_mut(&session_id);
    let is_plan_run = runtime.is_plan_run_session;
    let request_generation =
        runtime.request_lifecycle.active_agent_request.as_ref().map(|request| request.id);
    let mut save = std::mem::take(&mut runtime.stream_save);
    let is_active = app.session_state.active_session_id.as_deref() == Some(session_id.as_str());
    let base_updated_ms = app
        .session_state
        .sessions
        .iter()
        .find(|session| session.id == session_id)
        .map_or(0, |session| session.time.updated);
    let (outcome, repaired) = save.acknowledge(
        generation,
        revision,
        updated_ms,
        &result,
        base_updated_ms,
        request_generation,
        |index| {
            if is_plan_run {
                return None;
            }
            let message = if is_active {
                app.chat_view.chat.get(index).map(|source| {
                    #[cfg(test)]
                    crate::app::components::chat_panel::performance::record_chat_message_clone(
                        source.content.len(),
                    );
                    source.clone()
                })
            } else {
                app.cached_chat_messages(&session_id)
                    .and_then(|messages| messages.get(index).cloned())
            }?;
            let message_id = if is_active {
                app.chat_view.chat_message_ids.get(index).cloned().flatten()
            } else {
                app.cached_chat_message_ids(&session_id)
                    .and_then(|ids| ids.get(index).cloned())
                    .flatten()
            };
            Some((message, message_id))
        },
    );
    let runtime = app.get_session_runtime_mut(&session_id);
    let waiting_for_handoff_ids = request_generation == Some(generation)
        && matches!(&result, Err(SessionMessageDeltaSaveError::HistoryConflict(_)))
        && save.dirty_records.iter().any(|record| record.message_id.is_none())
        && runtime.request_lifecycle.queue.first().is_some_and(|item| {
            item.send_behavior == crate::app::state::ChatSendBehavior::StopAndSend
        });
    runtime.stream_save = save;
    if repaired {
        app.chat_view.active_session_view_state.updated_ms = updated_ms;
    }
    match outcome {
        SaveOutcome::Ignored => Task::none(),
        SaveOutcome::Settled => start_next(app, &session_id),
        SaveOutcome::Save => save_latest_agent_stream_session(app, &session_id),
        SaveOutcome::Retry => {
            if let Err(error) = &result {
                tracing::debug!(target: "vw_desktop", session_id = %session_id, error = %error, "retrying stream message save");
            }
            schedule_agent_stream_session_save(app, &session_id)
        }
        SaveOutcome::Stopped => {
            if waiting_for_handoff_ids {
                return Task::none();
            }
            let Err(error) = &result else {
                return Task::none();
            };
            tracing::warn!(target: "vw_desktop", session_id = %session_id, error = %error, "stream message save stopped; keeping unsaved records");
            app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "会话消息保存失败，内容仍保留在当前窗口",
                vec![],
            )
        }
    }
}

pub(super) fn confirm_cancelled_turn_ids(
    app: &mut App,
    session_id: &str,
    generation: u64,
    assistant_id: String,
    user_id: String,
) {
    let is_active = app.session_state.active_session_id.as_deref() == Some(session_id);
    let chat = if is_active {
        crate::app::session::shared_chat_messages(app.chat_view.chat.clone())
    } else if let Some(chat) = app.cached_chat_messages(session_id) {
        chat
    } else {
        return;
    };
    let mut ids = if is_active {
        app.chat_view.chat_message_ids.clone()
    } else {
        app.cached_chat_message_ids(session_id).unwrap_or_default()
    };
    apply_stream_done_message_ids(
        &chat,
        &mut ids,
        Some(assistant_id.clone()),
        Some(user_id.clone()),
    );
    app.get_session_runtime_mut(session_id).stream_save.confirm_terminal_ids(
        generation,
        &chat,
        &ids,
        Some(&user_id),
        Some(&assistant_id),
    );
    if is_active {
        app.chat_view.chat_message_ids = ids.clone();
    }
    app.store_session_chat_snapshot(session_id.to_owned(), chat, ids);
}

pub(super) fn force_save_agent_stream_session(app: &mut App, session_id: &str) -> Task<Message> {
    clear_agent_stream_session_save_flush(app, session_id);
    let now = now_ms();
    if app.session_state.active_session_id.as_deref() == Some(session_id) {
        let mut chat = std::mem::take(&mut app.chat_view.chat);
        let calibration = calibrate_stream_tail_at_terminal(app, session_id, &mut chat, now);
        app.chat_view.chat = chat;
        if let Some(calibration) = calibration {
            apply_active_terminal_tail_calibration(app, calibration);
        }
    } else if let Some(cached) = app.session_state.session_chat_cache.get(session_id).cloned() {
        let mut chat = cached.iter().cloned().collect::<Vec<_>>();
        let calibration = calibrate_stream_tail_at_terminal(app, session_id, &mut chat, now);
        if calibration.is_some() {
            let message_ids = app
                .session_state
                .session_chat_message_id_cache
                .get(session_id)
                .cloned()
                .unwrap_or_else(|| vec![None; chat.len()]);
            app.store_session_chat_snapshot(
                session_id.to_string(),
                crate::app::session::shared_chat_messages(chat),
                message_ids,
            );
        }
    }
    save_latest_agent_stream_session(app, session_id)
}

pub(super) fn queue_agent_stream_delta(app: &mut App, id: u64, delta: String) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };

    queue_agent_session_delta(app, session_id, delta)
}

pub(super) fn queue_agent_tool_delta(app: &mut App, id: u64, delta: String) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    let pending = &mut app.get_session_runtime_mut(&session_id).pending_stream_delta;
    desktop_session::message::chat::stream::stream_events::prepare_buffered_tool_line(pending);
    queue_agent_session_delta(app, session_id, delta)
}

pub(super) fn settle_interrupted_compaction(app: &mut App, session_id: &str, content: &str) {
    let is_active = app.session_state.active_session_id.as_deref() == Some(session_id);
    let mut chat = if is_active {
        app.chat_view.chat.clone()
    } else {
        app.session_state
            .session_chat_cache
            .get(session_id)
            .map(|chat| chat.iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let Some(index) = desktop_session::message::chat::stream::stream_events::settle_compaction(
        &mut chat,
        &mut app.get_session_runtime_mut(session_id).pending_compaction_status_index,
        crate::app::components::chat_panel::message_view::COMPACTION_STARTED_TEXT,
        content,
    ) else {
        return;
    };
    let changed = [index];
    let ids = if is_active {
        app.chat_view.chat_message_ids.clone()
    } else {
        app.session_state
            .session_chat_message_id_cache
            .get(session_id)
            .cloned()
            .unwrap_or_else(|| vec![None; chat.len()])
    };
    app.store_session_chat_snapshot(
        session_id.to_string(),
        crate::app::session::shared_chat_messages(chat.clone()),
        ids,
    );
    if is_active {
        app.chat_view.chat = chat;
        for index in &changed {
            app.chat_view.chat_render_cache.remove(index);
        }
        app.sync_active_session_from_chat();
    }
    for index in changed {
        mark_agent_stream_session_dirty(app, session_id, index, now_ms(), None);
    }
}

pub(super) fn handle_agent_todo_continuation(app: &mut App, id: u64) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    let delta_task = flush_agent_stream_delta(app, session_id.clone());
    let is_active = app.session_state.active_session_id.as_deref() == Some(session_id.as_str());
    if is_active
        && app
            .chat_view
            .chat
            .last()
            .is_some_and(|message| message.role == models::ChatRole::Assistant)
    {
        app.finalize_stream_text();
    }
    let mut chat = if is_active {
        app.chat_view.chat.clone()
    } else {
        app.session_state
            .session_chat_cache
            .get(&session_id)
            .map(|messages| messages.iter().cloned().collect())
            .unwrap_or_default()
    };
    let mut message_ids = if is_active {
        app.chat_view.chat_message_ids.clone()
    } else {
        app.session_state
            .session_chat_message_id_cache
            .get(&session_id)
            .cloned()
            .unwrap_or_default()
    };
    let changed_idx = desktop_session::message::chat::stream::stream_events::append_system_notice(
        &mut chat,
        &mut message_ids,
        crate::app::components::chat_panel::message_view::TODO_CONTINUATION_TEXT.into(),
    );
    app.get_session_runtime_mut(&session_id).stream_tail_state.clear_tail();
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(chat.clone()),
        message_ids.clone(),
    );
    if is_active {
        app.chat_view.chat = chat;
        app.chat_view.chat_message_ids = message_ids;
        app.chat_view.chat_render_cache.remove(&changed_idx);
        app.sync_active_session_from_chat();
    }
    mark_agent_stream_session_dirty(app, &session_id, changed_idx, now_ms(), None);
    let save_task = schedule_agent_stream_session_save(app, &session_id);
    if is_active {
        Task::batch([delta_task, scroll_chat_to_bottom_task(app), save_task])
    } else {
        Task::batch([delta_task, save_task])
    }
}

pub(super) fn handle_agent_compaction_status(
    app: &mut App,
    id: u64,
    completed: bool,
) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    let is_active = app.session_state.active_session_id.as_deref() == Some(session_id.as_str());
    let mut chat = if is_active {
        std::mem::take(&mut app.chat_view.chat)
    } else {
        app.session_state
            .session_chat_cache
            .get(&session_id)
            .map(|messages| messages.iter().cloned().collect())
            .unwrap_or_default()
    };
    let mut ids = if is_active {
        std::mem::take(&mut app.chat_view.chat_message_ids)
    } else {
        app.session_state
            .session_chat_message_id_cache
            .get(&session_id)
            .cloned()
            .unwrap_or_else(|| vec![None; chat.len()])
    };
    let changed_idx = domain::apply_runtime_compaction(
        app.get_session_runtime_mut(&session_id),
        &mut chat,
        &mut ids,
        completed,
        crate::app::components::chat_panel::message_view::COMPACTION_STARTED_TEXT,
        crate::app::components::chat_panel::message_view::COMPACTION_COMPLETED_TEXT,
    );
    if is_active {
        app.chat_view.chat = chat;
        app.chat_view.chat_message_ids = ids;
        app.chat_view.chat_render_cache.remove(&changed_idx);
        app.session_state.session_chat_cache.remove(&session_id);
        app.session_state.session_chat_message_id_cache.remove(&session_id);
        app.sync_active_session_from_chat();
    } else {
        app.store_session_chat_snapshot(
            session_id.clone(),
            crate::app::session::shared_chat_messages(chat),
            ids,
        );
    }
    mark_agent_stream_session_dirty(app, &session_id, changed_idx, now_ms(), None);
    let save = schedule_agent_stream_session_save(app, &session_id);
    if is_active { Task::batch([scroll_chat_to_bottom_task(app), save]) } else { save }
}

pub(super) fn queue_agent_session_delta(
    app: &mut App,
    session_id: String,
    delta: String,
) -> Task<Message> {
    if delta.is_empty() {
        return Task::none();
    }

    use desktop_session::message::chat::stream::stream_events::DeltaEffect;
    let is_active = app.session_state.active_session_id.as_deref() == Some(session_id.as_str());
    let interval = stream_delta_flush_interval(app, &session_id);
    let runtime = app.get_session_runtime_mut(&session_id);
    match domain::queue_runtime_delta(runtime, is_active, delta) {
        DeltaEffect::Immediate(delta) => apply_agent_session_delta(app, session_id, delta),
        DeltaEffect::Schedule => crate::app::message::after(
            interval,
            Message::Chat(Box::new(super::ChatMessage::AgentStreamDeltaFlush(session_id))),
        ),
        DeltaEffect::Buffered => Task::none(),
    }
}

pub(super) fn flush_agent_stream_delta(app: &mut App, session_id: String) -> Task<Message> {
    let delta = {
        let runtime = app.get_session_runtime_mut(&session_id);
        domain::flush_runtime_delta(runtime)
    };
    apply_agent_session_delta(app, session_id, delta)
}

pub(super) fn flush_agent_stream_delta_for_request(app: &mut App, id: u64) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    flush_agent_stream_delta(app, session_id)
}

#[cfg(test)]
pub(super) fn handle_agent_stream_delta(app: &mut App, id: u64, delta: String) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };

    handle_agent_session_delta(app, session_id, delta)
}

#[cfg(test)]
pub(super) fn handle_agent_session_delta(
    app: &mut App,
    session_id: String,
    delta: String,
) -> Task<Message> {
    apply_agent_session_delta(app, session_id, delta)
}

fn apply_agent_session_delta(app: &mut App, session_id: String, delta: String) -> Task<Message> {
    if delta.is_empty() {
        return Task::none();
    }
    app.request_session_redraw(&session_id);
    app.session_ui_projection.agent_sessions.get_mut().take();
    let now = now_ms();
    let is_active = app.session_state.active_session_id.as_ref() == Some(&session_id);
    let mut tail_state = {
        let runtime = app.get_session_runtime_mut(&session_id);
        std::mem::take(&mut runtime.stream_tail_state)
    };
    if is_active {
        let changed_idx = domain::tail_target(&app.chat_view.chat);
        let generation = app
            .session_state
            .session_runtime_states
            .get(&session_id)
            .and_then(|runtime| runtime.request_lifecycle.active_agent_request.as_ref())
            .map_or(0, |request| request.id);
        {
            let existing_content = app
                .chat_view
                .chat
                .get(changed_idx)
                .filter(|message| message.role == models::ChatRole::Assistant)
                .map_or("", |message| message.content.as_str());
            if let Some(runtime) = app.session_state.session_runtime_states.get_mut(&session_id) {
                let render = &mut runtime.stream_render_state;
                render.begin(&session_id, generation, changed_idx, existing_content);
                let _ = render.append_delta(&session_id, generation, changed_idx, &delta);
            }
        }
        let applied = domain::apply_delta(
            &mut app.chat_view.chat,
            &mut app.chat_view.chat_message_ids,
            &mut tail_state,
            delta,
            now,
        );
        let changed_idx = applied.changed_index;
        if applied.boundary_changed {
            app.sync_completed_stream_text(changed_idx);
        }
        app.get_session_runtime_mut(&session_id).stream_tail_state = tail_state;
        return finish_active_stream_tail_update(
            app,
            session_id,
            changed_idx,
            now,
            applied.previous_content_len,
        );
    }

    // Keep shared snapshots immutable. Cached views still need the full store
    // path to check their content signature before the next restore.
    let changed_idx = if !app.session_state.session_view_cache.contains(&session_id)
        && app.session_state.session_chat_message_id_cache.contains_key(&session_id)
        && let Some(chat) = app.session_state.session_chat_cache.get_mut(&session_id)
        && let Some(messages) = std::sync::Arc::get_mut(chat)
        && let Some(idx) = domain::append_to_assistant_tail(messages, &delta, now, &mut tail_state)
    {
        idx
    } else {
        let mut live_chat = app
            .session_state
            .session_chat_cache
            .get(&session_id)
            .map(|cached| cached.to_vec())
            .unwrap_or_default();
        let mut live_ids = app
            .session_state
            .session_chat_message_id_cache
            .get(&session_id)
            .cloned()
            .unwrap_or_else(|| vec![None; live_chat.len()]);
        let idx =
            append_stream_delta_to_tail(&mut live_chat, &mut live_ids, delta, now, &mut tail_state);
        app.store_session_chat_snapshot(
            session_id.clone(),
            crate::app::session::shared_chat_messages(live_chat),
            live_ids,
        );
        idx
    };
    app.get_session_runtime_mut(&session_id).stream_tail_state = tail_state;
    mark_agent_stream_session_dirty(app, &session_id, changed_idx, now, None);
    app.sync_task_pet_from_runtime();
    Task::batch([
        schedule_agent_stream_session_save(app, &session_id),
        crate::app::subagents::sync_plan_run_history(app, &session_id),
    ])
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_plan_run_session_started(
    app: &mut App,
    parent_request_id: u64,
    parent_session_id: String,
    session_id: String,
    _title: String,
    directory: String,
    query: String,
) -> Task<Message> {
    let parent_session_id = parent_session_id.trim();
    let session_id = session_id.trim();
    let directory = directory.trim();
    if parent_session_id.is_empty()
        || session_id.is_empty()
        || directory.is_empty()
        || app.find_session_by_request_id(parent_request_id).as_deref() != Some(parent_session_id)
    {
        return Task::none();
    }

    if !app.session_state.session_chat_cache.contains_key(session_id) {
        let initial_chat = domain::plan_initial_chat(query);
        app.store_session_chat_snapshot(
            session_id.to_string(),
            crate::app::session::shared_chat_messages(initial_chat.clone()),
            vec![None; initial_chat.len()],
        );
    }
    let runtime = app.get_session_runtime_mut(session_id);
    domain::start_plan_runtime(runtime);
    app.sync_task_pet_from_runtime();
    Task::none()
}

pub(super) fn handle_plan_run_session_finished(app: &mut App, session_id: String) -> Task<Message> {
    if session_id.trim().is_empty() {
        return Task::none();
    }
    let _ = flush_agent_stream_delta(app, session_id.clone());
    let save_task = force_save_agent_stream_session(app, &session_id);
    app.get_session_runtime_mut(&session_id).request_lifecycle.is_requesting = false;
    app.sync_task_pet_from_runtime();
    if app.session_state.active_session_id.as_ref() == Some(&session_id) {
        app.finalize_stream_text();
        app.sync_active_session_from_chat();
    }
    Task::batch([save_task, crate::app::subagents::sync_plan_run_history(app, &session_id)])
}

pub(super) fn handle_agent_workflow_node_update(
    app: &mut App,
    id: u64,
    raw_tool_block: String,
) -> Task<Message> {
    handle_agent_tool_blocks_update(app, id, vec![raw_tool_block])
}

fn handle_agent_tool_blocks_update(
    app: &mut App,
    id: u64,
    raw_tool_blocks: Vec<String>,
) -> Task<Message> {
    if raw_tool_blocks.is_empty() {
        return Task::none();
    }
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };

    let delta_task = flush_agent_stream_delta(app, session_id.clone());

    let now = now_ms();
    let is_active = app.session_state.active_session_id.as_ref() == Some(&session_id);
    let mut tail_state = {
        let runtime = app.get_session_runtime_mut(&session_id);
        std::mem::take(&mut runtime.stream_tail_state)
    };
    if is_active {
        let changed_idx = domain::apply_tool_blocks(
            &mut app.chat_view.chat,
            &mut app.chat_view.chat_message_ids,
            &mut tail_state,
            raw_tool_blocks,
        );
        app.sync_completed_stream_text(changed_idx);
        refresh_stream_replacement_projection(app, &session_id, changed_idx);
        app.get_session_runtime_mut(&session_id).stream_tail_state = tail_state;
        return Task::batch([
            delta_task,
            finish_active_stream_tail_update(app, session_id, changed_idx, now, None),
        ]);
    }

    let mut live_chat: Vec<models::ChatMessage> = app
        .session_state
        .session_chat_cache
        .get(&session_id)
        .map(|cached| cached.iter().cloned().collect())
        .unwrap_or_default();
    let mut live_ids = app
        .session_state
        .session_chat_message_id_cache
        .get(&session_id)
        .cloned()
        .unwrap_or_else(|| vec![None; live_chat.len()]);

    domain::apply_tool_blocks(&mut live_chat, &mut live_ids, &mut tail_state, raw_tool_blocks);
    app.get_session_runtime_mut(&session_id).stream_tail_state = tail_state;

    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(live_chat),
        live_ids,
    );
    app.sync_task_pet_from_runtime();
    Task::batch([delta_task, schedule_agent_stream_session_save(app, &session_id)])
}

pub(super) fn handle_agent_context_loaded(
    app: &mut App,
    id: u64,
    paths: Vec<String>,
) -> Task<Message> {
    let raw_tool_blocks =
        desktop_session::message::chat::stream::stream_events::instruction_read_tool_blocks(paths);
    handle_agent_tool_blocks_update(app, id, raw_tool_blocks)
}

pub(super) fn handle_agent_stream_done(
    app: &mut App,
    id: u64,
    usage: models::TokenUsage,
    assistant_message_id: Option<String>,
    parent_message_id: Option<String>,
) -> Task<Message> {
    if let Some(session_id) = app.find_session_by_request_id(id)
        && let Some(draft) = app.get_session_runtime(&session_id).draft
    {
        if app
            .get_session_runtime(&session_id)
            .request_lifecycle
            .active_agent_request
            .as_ref()
            .is_some_and(|request| {
                crate::app::impls::task_plan_run_active(
                    request.workflow_mode_enabled,
                    request.resume_history_only,
                )
            })
        {
            return complete_agent_stream(
                app,
                id,
                usage,
                assistant_message_id,
                parent_message_id,
                None,
            );
        }
        return super::draft::reload_after_response(
            session_id,
            draft.directory,
            id,
            usage,
            assistant_message_id,
            parent_message_id,
        );
    }
    complete_agent_stream(app, id, usage, assistant_message_id, parent_message_id, None)
}

pub(super) fn complete_agent_stream(
    app: &mut App,
    id: u64,
    usage: models::TokenUsage,
    assistant_message_id: Option<String>,
    parent_message_id: Option<String>,
    publication: Option<super::draft::DraftPublication>,
) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    clear_model_recovery(app, &session_id);
    let _ = flush_agent_stream_delta(app, session_id.clone());
    clear_agent_stream_session_save_flush(app, &session_id);
    crate::app::state::clear_pending_guide_handoff(id);
    let is_active_session = app.session_state.active_session_id.as_ref() == Some(&session_id);
    let completed_ms = now_ms();
    let terminal = domain::begin_terminal(app.get_session_runtime_mut(&session_id));
    let has_pending_queue = terminal.has_pending_queue;
    let request_started_ms = terminal.request_started_ms;
    let resume_history_only = terminal.resume_history_only;
    let mut persisted_chat: Vec<models::ChatMessage> = if is_active_session {
        app.chat_view.chat.clone()
    } else if let Some(cached) = app.session_state.session_chat_cache.get(&session_id).cloned() {
        cached.iter().cloned().collect::<Vec<models::ChatMessage>>()
    } else {
        tracing::warn!(target: "vw_desktop", session_id = %session_id, "missing bounded chat cache at stream completion");
        Vec::new()
    };
    domain::complete_terminal_messages(&mut persisted_chat, &terminal, completed_ms);
    let terminal_tail =
        calibrate_stream_tail_at_terminal(app, &session_id, &mut persisted_chat, completed_ms);
    let generation = terminal.generation;
    if let Some(content) = persisted_chat
        .iter()
        .rfind(|message| message.role == models::ChatRole::Assistant)
        .map(|message| message.content.as_str())
    {
        let mut render =
            std::mem::take(&mut app.get_session_runtime_mut(&session_id).stream_render_state);
        let _ = render.complete(&session_id, generation, content);
        app.get_session_runtime_mut(&session_id).stream_render_state = render;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let local_voice = crate::app::message::voice::local_chat::model_completed(
        app,
        id,
        &session_id,
        &persisted_chat,
    );
    let handoff_task = complete_quick_message_handoff(app, id, &session_id, &persisted_chat);
    let mut persisted_ids = if is_active_session {
        app.chat_view.chat_message_ids.clone()
    } else {
        app.session_state
            .session_chat_message_id_cache
            .get(&session_id)
            .cloned()
            .unwrap_or_else(|| vec![None; persisted_chat.len()])
    };
    apply_stream_done_message_ids(
        &persisted_chat,
        &mut persisted_ids,
        assistant_message_id.clone(),
        parent_message_id.clone(),
    );
    app.get_session_runtime_mut(&session_id).stream_save.confirm_terminal_ids(
        generation,
        &persisted_chat,
        &persisted_ids,
        parent_message_id.as_deref(),
        assistant_message_id.as_deref(),
    );
    info!(
        target: "vw_desktop",
        request_id = id,
        session_id = %session_id,
        is_active_session,
        assistant_message_id = ?assistant_message_id,
        parent_message_id = ?parent_message_id,
        message_ids_tail = ?message_ids_tail(&persisted_ids),
        "desktop applied stream message ids"
    );

    if is_active_session {
        app.chat_view.chat = persisted_chat.clone();
        app.chat_view.chat_message_ids = persisted_ids.clone();
        app.chat_view.usage = usage;
        app.session_state.last_call_log_path = None;
        if let Some(calibration) = terminal_tail {
            apply_active_terminal_tail_calibration(app, calibration);
        }
    }

    if is_active_session {
        domain::bind_terminal_turn(
            &mut app.chat_view.active_session_view_state.steps,
            assistant_message_id.as_deref(),
            request_started_ms,
        );
    }
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(persisted_chat),
        persisted_ids,
    );
    let terminal_idx =
        app.cached_chat_messages(&session_id).and_then(|messages| messages.len().checked_sub(1));
    domain::complete_draft_boundary(app.get_session_runtime_mut(&session_id), terminal_idx);
    if let Some(terminal_idx) = terminal_idx {
        mark_agent_stream_session_dirty(app, &session_id, terminal_idx, completed_ms, None);
    }
    let save_task = force_save_agent_stream_session(app, &session_id);
    let is_draft = app.get_session_runtime(&session_id).draft.is_some();
    let refresh_title = publication.map_or_else(Task::none, |publication| {
        super::draft::publish(app, &session_id, publication)
    });
    info!(
        target: "vw_desktop",
        request_id = id,
        session_id = %session_id,
        cached_message_ids_tail = ?app.session_state.session_chat_message_id_cache
            .get(&session_id)
            .map(|ids| message_ids_tail(ids))
            .unwrap_or_default(),
        "desktop persisted stream message ids"
    );

    {
        let runtime = app.get_session_runtime_mut(&session_id);
        if runtime.draft.is_some() && assistant_message_id.is_some() && terminal_idx.is_some() {
            runtime.draft_publication_pending = true;
        }
        domain::finish_runtime(runtime, !is_active_session);
    }
    app.sync_task_pet_from_runtime();

    if is_active_session {
        app.popover_visibility.send_mode = false;
        app.finalize_stream_text();
        app.sync_active_session_from_chat();
    }

    let effects = domain::completion_effects(
        is_active_session,
        has_pending_queue,
        resume_history_only,
        is_draft,
        handoff_task.is_some(),
        app.general_settings.task_completion_notification,
    );
    let notification = if effects.notify && crate::app::desktop_notification::SUPPORTED {
        crate::app::desktop_notification::completion_task(app.general_settings.desktop_locale)
    } else {
        Task::none()
    };
    let next = if effects.start_next { start_next(app, &session_id) } else { Task::none() };
    let refresh_message_ids = if effects.refresh_message_ids && assistant_message_id.is_some() {
        refresh_committed_chat(app, &session_id)
    } else {
        Task::none()
    };
    let session_todos_task = if is_active_session {
        let directory = app
            .session_state
            .sessions
            .iter()
            .find(|entry| entry.id == session_id)
            .map(|entry| entry.directory.clone())
            .or_else(|| app.navigation_tabs.project_path.clone());
        super::todos::load_input_panel_todos_task(session_id.clone(), directory)
    } else {
        Task::none()
    };
    let trajectory_raw_task = if is_active_session {
        super::super::trajectory::refresh_missing_raw_task(app, &session_id, None)
    } else {
        Task::none()
    };

    let summary_session = session_id.clone();
    let summary_directory = app.known_session_directory(&session_id);
    let refresh_summary = Task::perform(
        async move {
            gateway_session::GatewaySessionClient::new(
                crate::app::gateway_client()?.transport().clone(),
            )
            .session_get::<session_info::Info>(&summary_session, summary_directory.as_deref())
            .await
        },
        |result| Message::Chat(Box::new(super::ChatMessage::SessionSummaryReloaded(result))),
    );
    let completion = if is_active_session && app.chat_view.chat_auto_scroll {
        scroll_chat_to_bottom_task(app)
    } else {
        Task::none()
    }
    .chain(session_todos_task)
    .chain(refresh_summary)
    .chain(refresh_message_ids)
    .chain(save_task)
    .chain(trajectory_raw_task)
    .chain(next)
    .chain(handoff_task.unwrap_or_else(Task::none));
    let native = if is_active_session && !has_pending_queue {
        super::super::acp_options::native(
            app,
            &session_id,
            desktop_session::message::chat::native::NativeAction::Load,
        )
    } else {
        Task::none()
    };
    Task::batch([
        native,
        completion,
        notification,
        refresh_title,
        #[cfg(not(target_arch = "wasm32"))]
        local_voice,
    ])
}

pub(super) fn refresh_committed_chat(app: &App, session_id: &str) -> Task<Message> {
    let runtime = app.get_session_runtime(session_id);
    if app.session_state.active_session_id.as_deref() != Some(session_id)
        || runtime.request_lifecycle.is_requesting
        || !runtime.request_lifecycle.queue.is_empty()
        || !runtime.stream_save.dirty_records.is_empty()
        || runtime.is_employee_chat()
    {
        return Task::none();
    }
    let Some(directory) = app
        .known_session_directory(session_id)
        .or_else(|| app.navigation_tabs.project_path.clone())
    else {
        return Task::none();
    };
    let session_id = session_id.to_owned();
    let endpoint = crate::app::config::gateway_client_endpoint();
    let gateway_user_generation = app.session_state.gateway_user_generation;
    let open_generation = app.session_state.session_view_cache.open_generation();
    let stream_generation = runtime.stream_save.generation;
    let show_reasoning_summary = app.general_settings.dialogue_flow_show_reasoning_summary;
    Task::perform(
        async move {
            let client = vw_gateway_client::GatewayClient::new(endpoint)?;
            crate::app::message::project::helpers::prepare_gateway_session_open(
                &client,
                &session_id,
                &directory,
                show_reasoning_summary,
            )
            .await
        },
        move |result| {
            Message::Project(Box::new(ProjectMessage::SessionMessagesRefreshed {
                gateway_user_generation,
                open_generation,
                stream_generation,
                result,
            }))
        },
    )
}

pub(super) fn handle_agent_post_tool_round(
    app: &mut App,
    id: u64,
    session_id: String,
    step_index: u32,
) -> Task<Message> {
    let Some(found_session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    if found_session_id != session_id
        || app.session_state.active_session_id.as_ref() != Some(&session_id)
    {
        return Task::none();
    }

    let runtime = app.get_session_runtime(&session_id);
    if runtime.draft.is_some()
        || runtime.request_lifecycle.guide_yield_requested
        || leading_guide_count(&runtime.request_lifecycle.queue) == 0
    {
        return Task::none();
    }
    crate::app::state::clear_pending_guide_handoff(id);
    app.get_session_runtime_mut(&session_id).request_lifecycle.guide_yield_requested = true;
    info!(
        target: "vw_desktop",
        request_id = id,
        session_id = %session_id,
        step_index,
        "desktop requested stream stop after tool round for queued guidance"
    );

    super::stop_agent_stream(app, &session_id)
}

pub(super) fn handle_agent_stream_error(app: &mut App, id: u64, err: String) -> Task<Message> {
    settle_agent_stream_error(app, id, err, None)
}

pub(super) fn settle_agent_stream_error(
    app: &mut App,
    id: u64,
    err: String,
    persisted_turn_ids: Option<(String, String)>,
) -> Task<Message> {
    if matches!(
        app.session_state.quick_message_handoff,
        Some(QuickMessageHandoffState::WaitingForGitCommitMessage {
            request_id: pending_id,
            ..
        }) if pending_id == id
    ) {
        if matches!(
            app.session_state.quick_message_handoff,
            Some(QuickMessageHandoffState::WaitingForGitCommitMessage { .. })
        ) {
            app.git.git_commit_in_progress = false;
        }
        app.session_state.quick_message_handoff = None;
    }
    let display_err = domain::display_stream_error(err);

    let Some(session_id) = app.find_session_by_request_id(id) else {
        crate::app::state::clear_pending_guide_handoff(id);
        if let Some(active_id) = app.session_state.active_session_id.clone() {
            let runtime = app.get_session_runtime_mut(&active_id);
            if !domain::settle_unmatched_error(runtime) {
                return Task::none();
            }
            app.sync_task_pet_from_runtime();
        }
        return app.show_message_toast(
            crate::app::state::ToastKind::Error,
            desktop_i18n::input::feedback(&(display_err)),
        );
    };
    let display_err = if app
        .get_session_runtime(&session_id)
        .request_lifecycle
        .active_agent_request
        .as_ref()
        .is_some_and(|request| request.collaboration.is_some())
    {
        let code = if display_err.starts_with("gateway stream failed: ") {
            session_ui_types::collaboration_stream_reason(&display_err)
        } else {
            display_err
        };
        desktop_i18n::input::collaboration_feedback(
            desktop_i18n::I18n::new(app.general_settings.desktop_locale),
            &code,
        )
    } else if app.get_session_runtime(&session_id).is_employee_chat() {
        match display_err.as_str() {
            error if error.contains("unknown or disabled agent: acp-employee-acp") => {
                "请在本机网关启用数字员工智能体后重试".into()
            }
            error if error.starts_with("gateway stream failed: 401") => {
                "识矩登录凭据已失效，请重新登录后重试".into()
            }
            error if error.starts_with("gateway stream failed: 403") => {
                "当前网关或账号无法访问数字员工会话".into()
            }
            error if error.starts_with("gateway stream failed: 404") => {
                "数字员工或会话当前不可用，请刷新员工列表".into()
            }
            _ => display_err,
        }
    } else {
        display_err
    };
    let recovery = clear_model_recovery(app, &session_id);
    let display_err = if let Some((request, event)) = recovery
        && request == id
        && event.phase == gateway_chat_stream::GatewayModelRecoveryPhase::Stopped
    {
        crate::app::components::chat_panel::message_view::model_recovery_text(&event)
    } else {
        display_err
    };
    settle_interrupted_compaction(
        app,
        &session_id,
        crate::app::components::chat_panel::message_view::COMPACTION_FAILED_TEXT,
    );
    let _ = flush_agent_stream_delta(app, session_id.clone());
    clear_agent_stream_session_save_flush(app, &session_id);
    crate::app::state::clear_pending_guide_handoff(id);
    let is_active_session = app.session_state.active_session_id.as_ref() == Some(&session_id);
    let completed_ms = now_ms();

    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.draft_request_failed = runtime.draft.is_some();
    runtime.acp_options_state.invalidate_native_session();
    let terminal = domain::begin_terminal(runtime);
    if is_active_session {
        app.popover_visibility.send_mode = false;
    }

    let toast_task = app.show_message_toast(
        crate::app::state::ToastKind::Error,
        desktop_i18n::input::feedback(&(display_err.clone())),
    );

    let mut persisted_chat = if is_active_session {
        app.chat_view.chat.clone()
    } else if let Some(cached) = app.session_state.session_chat_cache.get(&session_id).cloned() {
        cached.iter().cloned().collect::<Vec<models::ChatMessage>>()
    } else {
        tracing::warn!(target: "vw_desktop", session_id = %session_id, "missing bounded chat cache at stream failure; preserving stored history");
        domain::finish_runtime(app.get_session_runtime_mut(&session_id), false);
        app.sync_task_pet_from_runtime();
        return toast_task.chain(start_next(app, &session_id));
    };
    let mut persisted_ids = if is_active_session {
        app.chat_view.chat_message_ids.clone()
    } else {
        app.session_state
            .session_chat_message_id_cache
            .get(&session_id)
            .cloned()
            .unwrap_or_else(|| vec![None; persisted_chat.len()])
    };
    domain::complete_terminal_messages(&mut persisted_chat, &terminal, completed_ms);
    let save_from = domain::settle_failed_turn_messages(
        &mut persisted_chat,
        &mut persisted_ids,
        &mut app.get_session_runtime_mut(&session_id).stream_save,
        terminal.generation,
        persisted_turn_ids,
        display_err,
    );
    let terminal_tail =
        calibrate_stream_tail_at_terminal(app, &session_id, &mut persisted_chat, completed_ms);
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(persisted_chat.clone()),
        persisted_ids.clone(),
    );

    if is_active_session {
        app.chat_view.chat = persisted_chat.clone();
        app.chat_view.chat_message_ids = persisted_ids.clone();
        if let Some(calibration) = terminal_tail {
            apply_active_terminal_tail_calibration(app, calibration);
        }
        app.finalize_stream_text();
        app.sync_active_session_from_chat();
    }

    let message_count = if is_active_session {
        app.chat_view.chat.len()
    } else {
        app.cached_chat_messages(&session_id).map_or(0, |messages| messages.len())
    };
    for index in save_from..message_count {
        mark_agent_stream_session_dirty(app, &session_id, index, completed_ms, None);
    }
    let save_task = force_save_agent_stream_session(app, &session_id);
    domain::finish_runtime(app.get_session_runtime_mut(&session_id), false);
    app.sync_task_pet_from_runtime();

    let next = start_next(app, &session_id);

    if is_active_session && app.chat_view.chat_auto_scroll {
        toast_task.chain(scroll_chat_to_bottom_task(app)).chain(save_task).chain(next)
    } else {
        toast_task.chain(save_task).chain(next)
    }
}
#[cfg(test)]
#[path = "stream_events_tests.rs"]
mod stream_events_tests;

pub(super) fn clear_model_recovery(
    app: &mut App,
    session_id: &str,
) -> Option<(u64, gateway_chat_stream::GatewayModelRecoveryEvent)> {
    let recovery = app.get_session_runtime_mut(session_id).model_recovery.take();
    if let Some((_, event)) = &recovery
        && app.session_state.active_session_id.as_deref() == Some(session_id)
        && app.toast_state.active_toast.as_ref().is_some_and(|toast| {
            toast.message
                == crate::app::components::chat_panel::message_view::model_recovery_text(event)
        })
    {
        app.toast_state.active_toast = None;
    }
    recovery
}

pub(super) fn handle_agent_model_recovery(
    app: &mut App,
    id: u64,
    event: gateway_chat_stream::GatewayModelRecoveryEvent,
) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    if !domain::model_recovery_matches(
        &app.get_session_runtime(&session_id),
        id,
        &session_id,
        &event,
    ) {
        return Task::none();
    }
    clear_model_recovery(app, &session_id);
    let text = crate::app::components::chat_panel::message_view::model_recovery_text(&event);
    let phase = event.phase;
    app.get_session_runtime_mut(&session_id).model_recovery = Some((id, event));
    if app.session_state.active_session_id.as_deref() != Some(session_id.as_str()) {
        return Task::none();
    }
    match phase {
        gateway_chat_stream::GatewayModelRecoveryPhase::Waiting => {
            app.show_toast(crate::app::state::ToastKind::Info, text)
        }
        gateway_chat_stream::GatewayModelRecoveryPhase::Stopped => app.show_message_toast(
            crate::app::state::ToastKind::Error,
            desktop_i18n::input::feedback(&(text)),
        ),
        gateway_chat_stream::GatewayModelRecoveryPhase::Recovered
        | gateway_chat_stream::GatewayModelRecoveryPhase::Cancelled => Task::none(),
    }
}
