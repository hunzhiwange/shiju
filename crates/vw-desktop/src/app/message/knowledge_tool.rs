use crate::app::{App, Message};
use desktop_expert_hub::{Event, KnowledgeUpdate};
pub use desktop_expert_hub::message::knowledge_tool::KnowledgeToolMessage;

fn gateway() -> Result<gateway_http::GatewayTransport, String> {
    Ok(crate::app::gateway_client()?.transport().clone())
}
fn map_event(event: Event) -> Message {
    match event { Event::Knowledge(message) => Message::Knowledge(Box::new(message)) }
}
fn apply_feedback(app: &mut App, feedback: Option<(bool, String, desktop_i18n::format::Message)>) -> iced::Task<Message> {
    let Some((is_error, fallback, message)) = feedback else { return iced::Task::none() };
    let kind = if is_error { crate::app::state::ToastKind::Error } else { crate::app::state::ToastKind::Success };
    let task = app.show_toast(kind, fallback);
    app.toast_state.active_toast.as_mut().expect("inserted knowledge toast").localized_message = Some(message);
    task
}
pub fn update(app: &mut App, message: KnowledgeToolMessage) -> iced::Task<Message> {
    let dropped_paths = if matches!(message, KnowledgeToolMessage::ImportDroppedFiles) {
        let buffers = &mut app.file_tree_interaction;
        let dragging = std::mem::take(&mut buffers.dragging_file_paths);
        let pending = std::mem::take(&mut buffers.pending_drop_file_paths);
        buffers.dragging_file_position = None;
        buffers.pending_drop_file_position = None;
        if dragging.is_empty() { pending } else { dragging }
    } else { Vec::new() };
    let mut update = KnowledgeUpdate { knowledge: &mut app.knowledge, gateway, dropped_paths, feedback: None };
    let task = desktop_expert_hub::message::knowledge_tool::update(&mut update, message).map(map_event);
    let feedback = update.feedback.take();
    iced::Task::batch([apply_feedback(app, feedback), task])
}
pub(crate) fn ensure_loaded(app: &mut App) -> iced::Task<Message> {
    let mut update = KnowledgeUpdate { knowledge: &mut app.knowledge, gateway, dropped_paths: Vec::new(), feedback: None };
    desktop_expert_hub::message::knowledge_tool::ensure_loaded(&mut update).map(map_event)
}

use crate::app::message::{ChatMessage, chat::stream::changes};
use desktop_session::{
    knowledge::{Action, Event as Update, History, Index, Operation, SourceIdentity},
    session_gateway::changes::ChangeContext,
};
use iced::Task;

fn message(ctx: ChangeContext, op: Operation) -> Message {
    Message::Chat(Box::new(ChatMessage::KnowledgeDisplay(Action(ctx, op))))
}

pub(crate) fn stream(app: &mut App, id: u64, event: Update) -> Task<Message> {
    let Some(session) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    let generation = app.session_state.gateway_user_generation;
    app.session_state.knowledge_answers.session(generation, &session).stream(id, event);
    schedule(app, &session)
}
pub(crate) fn tool(
    app: &mut App,
    id: u64,
    event: &gateway_chat_stream::GatewayChatToolEvent,
) -> Task<Message> {
    if !event.name.starts_with("knowledge_")
        || event.kind != gateway_chat_stream::GatewayChatToolEventKind::Complete
        || event.status != gateway_chat_stream::GatewayChatToolStatus::Completed
    {
        return Task::none();
    }
    let Some(session) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    let Some(output) = event.payload.get("output").and_then(|v| v.as_str()) else {
        return Task::none();
    };
    let generation = app.session_state.gateway_user_generation;
    app.session_state.knowledge_answers.session(generation, &session).tool(
        id,
        &event.name,
        &event.call_id,
        output,
    );
    schedule(app, &session)
}
pub(crate) fn finish(app: &mut App, id: u64, answer: Option<&str>) {
    if let Some(session) = app.find_session_by_request_id(id) {
        let generation = app.session_state.gateway_user_generation;
        app.session_state
            .knowledge_answers
            .session(generation, &session)
            .finish(id, answer.unwrap_or_default());
    }
}

fn schedule(app: &mut App, session: &str) -> Task<Message> {
    let Some(ctx) = changes::context(app).filter(|c| c.session_id == session) else {
        return Task::none();
    };
    let state = app.session_state.knowledge_answers.session(ctx.user_generation, session);
    if state.polling == Some(ctx.open_generation) || state.active_jobs().is_empty() {
        return Task::none();
    }
    state.polling = Some(ctx.open_generation);
    super::after(std::time::Duration::from_secs(2), message(ctx, Operation::Poll))
}

pub(crate) fn history(app: &mut App, ctx: ChangeContext, reconnect: bool) -> Task<Message> {
    let limit = app.chat_view.chat.len();
    let cache = &mut app.session_state.knowledge_answers;
    if cache.preview.as_ref().is_some_and(|(key, _, _)| key != &ctx) {
        cache.preview = None;
    }
    let state = cache.session(ctx.user_generation, &ctx.session_id);
    let window =
        (ctx.open_generation, app.chat_view.chat_message_ids.iter().flatten().next().cloned());
    if limit == 0 || (!reconnect && state.history_window.as_ref() == Some(&window)) {
        return schedule(app, &ctx.session_id);
    }
    let Ok(transport) = gateway() else {
        return Task::none();
    };
    state.history_window = Some(window);
    state.unavailable.clear();
    let session = ctx.session_id.clone();
    let query = vw_api_session::GatewaySessionMessageListQuery {
        directory: ctx.directory.clone(),
        limit: Some(limit),
        cursor: None,
    };
    let poll = schedule(app, &session);
    Task::batch([
        poll,
        Task::perform(
            async move {
                let messages = gateway_session::GatewaySessionClient::new(transport)
                    .session_messages_query::<Vec<message_types::WithParts>>(&session, &query)
                    .await
                    .ok()?;
                Some(History::read(&session, &messages))
            },
            move |history| match history {
                Some(history) => {
                    message(ctx.clone(), Operation::History(std::sync::Arc::new(history)))
                }
                None => Message::None,
            },
        ),
    ])
}

pub(crate) fn display(app: &mut App, Action(ctx, op): Action) -> Task<Message> {
    if changes::context(app).as_ref() != Some(&ctx) {
        return Task::none();
    }
    let cache = &mut app.session_state.knowledge_answers;
    match op {
        Operation::Open(target) => {
            let source = target.source.clone();
            cache.preview_generation = cache.preview_generation.wrapping_add(1);
            let generation = cache.preview_generation;
            cache.preview = Some((ctx.clone(), target, None));
            let client = gateway().map(gateway_knowledge::GatewayKnowledgeClient::new);
            return Task::perform(
                async move {
                    let chunk = client
                        .ok()?
                        .knowledge_chunks_list(&source.document_id)
                        .await
                        .ok()?
                        .into_iter()
                        .find(|c| source.matches(&c.dataset_id, &c.document_id, &c.id))?;
                    Some(chunk.content)
                },
                move |result| message(ctx.clone(), Operation::Loaded(generation, result)),
            );
        }
        Operation::Close => cache.preview = None,
        Operation::Loaded(generation, content) => {
            if cache.preview_generation != generation || cache.preview.is_none() {
                return Task::none();
            }
            if content.is_none() {
                cache.preview = None;
                let label = match app.general_settings.desktop_locale {
                    config_ui::DesktopLocale::English => {
                        "Source unavailable. It may have changed or access was denied."
                    }
                    config_ui::DesktopLocale::TraditionalChinese => {
                        "來源已失效或無權存取，請重新檢索"
                    }
                    config_ui::DesktopLocale::SimplifiedChinese => {
                        "来源已失效或无权访问，请重新检索"
                    }
                };
                return app.show_toast(crate::app::state::ToastKind::Error, label.to_owned());
            }
            if let Some((_, _, value)) = &mut cache.preview {
                *value = content;
            }
        }
        Operation::History(history) => {
            let state = cache.session(ctx.user_generation, &ctx.session_id);
            state.restore(std::sync::Arc::unwrap_or_clone(history));
            return schedule(app, &ctx.session_id);
        }
        Operation::Poll => {
            use iced::futures::{StreamExt, stream};
            use vw_api_knowledge::KnowledgeIndexJobStatus as Status;
            let state = cache.session(ctx.user_generation, &ctx.session_id);
            let jobs = state.active_jobs();
            let client = gateway().map(gateway_knowledge::GatewayKnowledgeClient::new);
            return Task::perform(
                async move {
                    stream::iter(jobs)
                        .map(move |id| {
                            let client = client.clone();
                            async move {
                                let job = match client {
                                    Ok(client) => client.knowledge_index_job_get(&id).await.ok(),
                                    Err(_) => None,
                                };
                                let status =
                                    job.filter(|job| job.id == id).map(|job| match job.status {
                                        Status::Queued => Index::Queued,
                                        Status::Processing => Index::Running,
                                        Status::Completed => Index::Completed,
                                        Status::Failed => Index::Failed,
                                    });
                                (id, status)
                            }
                        })
                        .buffer_unordered(4)
                        .collect::<Vec<_>>()
                        .await
                },
                move |jobs| message(ctx.clone(), Operation::Polled(jobs)),
            );
        }
        Operation::Polled(jobs) => {
            let state = cache.session(ctx.user_generation, &ctx.session_id);
            state.polling = None;
            for (id, status) in jobs {
                if let Some(status) = status {
                    state.progress(&id, status);
                } else if matches!(state.jobs.get(&id), Some(Index::Queued | Index::Running)) {
                    state.unavailable.insert(id);
                }
            }
            return schedule(app, &ctx.session_id);
        }
    }
    Task::none()
}
