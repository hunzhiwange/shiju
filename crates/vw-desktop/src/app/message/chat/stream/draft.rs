//! Reconcile desktop drafts with the gateway's first-response publication.

use super::ChatMessage;
use crate::app::{App, Message, models};
use iced::Task;
use session_info::Info;
use vw_gateway_client::GatewayClient;

pub use desktop_session::message::chat::stream::draft::{DraftPublication, RecoveredDraft};

pub(super) fn reload_after_response(
    session_id: String,
    directory: String,
    id: u64,
    usage: models::TokenUsage,
    assistant_message_id: Option<String>,
    parent_message_id: Option<String>,
) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint).ok()?;
            for delay_ms in [0, 250, 750] {
                if delay_ms > 0 {
                    crate::app::message::sleep(std::time::Duration::from_millis(delay_ms)).await;
                }
                if let Some(publication) = read_publication(&client, &session_id, &directory).await {
                    return Some(Box::new(publication));
                }
            }
            None
        },
        move |publication| {
            Message::Chat(ChatMessage::DraftResponseReloaded {
                id,
                usage: usage.clone(),
                assistant_message_id: assistant_message_id.clone(),
                parent_message_id: parent_message_id.clone(),
                publication,
            })
        },
    )
}

async fn read_publication(
    client: &GatewayClient,
    session_id: &str,
    directory: &str,
) -> Option<DraftPublication> {
    match desktop_session::message::chat::stream::draft::read_publication(client, session_id, directory).await {
        Ok(publication) => publication,
        Err(error) => {
            tracing::warn!(%session_id, %error, "failed to reconcile desktop draft");
            None
        }
    }
}

pub(crate) fn refresh_pending_publication(app: &App, session_id: &str) -> Task<Message> {
    let Some(runtime) = app.session_state.session_runtime_states.get(session_id) else {
        return Task::none();
    };
    let Some(draft) = runtime.draft.as_ref().filter(|_| {
        runtime.draft_publication_pending && !runtime.request_lifecycle.is_requesting
    }) else {
        return Task::none();
    };
    let endpoint = crate::app::config::gateway_client_endpoint();
    let gateway_user_generation = app.session_state.gateway_user_generation;
    let session_id = session_id.to_owned();
    let directory = draft.directory.clone();
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint).ok()?;
            let publication = read_publication(&client, &session_id, &directory).await?;
            Some((session_id, publication))
        },
        move |result| match result {
            Some((session_id, publication)) => Message::Chat(ChatMessage::DraftPublicationRefreshed {
                gateway_user_generation,
                session_id,
                publication: Box::new(publication),
            }),
            None => Message::None,
        },
    )
}

pub(super) fn recover_expired_replay(
    id: u64,
    error: String,
    session_id: String,
    directory: String,
    query: String,
) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint).ok()?;
            desktop_session::message::chat::stream::draft::recover(
                &client,
                &session_id,
                &directory,
                &query,
            )
            .await
        },
        move |recovered| {
            Message::Chat(ChatMessage::DraftReplayChecked { id, error: error.clone(), recovered })
        },
    )
}

pub(super) fn complete_recovered(
    app: &mut App,
    id: u64,
    recovered: RecoveredDraft,
) -> Task<Message> {
    let Some(session_id) = app.find_session_by_request_id(id) else {
        return Task::none();
    };
    let RecoveredDraft { publication, snapshot, assistant_id, user_id } = recovered;
    let local_len = if app.session_state.active_session_id.as_deref() == Some(session_id.as_str()) {
        app.chat_view.chat.len()
    } else {
        app.cached_chat_messages(&session_id).map_or(0, |messages| messages.len())
    };
    if snapshot.messages.len() < local_len {
        return super::stream_events::handle_agent_stream_error(
            app,
            id,
            "恢复快照缺少本地历史，已保留现有消息，请重新加载会话".into(),
        );
    }
    app.get_session_runtime_mut(&session_id).pending_stream_delta.clear();
    if app.session_state.active_session_id.as_deref() == Some(session_id.as_str()) {
        app.chat_view.chat = snapshot.messages.clone();
        app.chat_view.chat_message_ids = snapshot.message_ids.clone();
        app.invalidate_chat_ui_state();
    }
    app.store_session_chat_snapshot(
        session_id,
        crate::app::session::shared_chat_messages(snapshot.messages),
        snapshot.message_ids,
    );
    super::stream_events::complete_agent_stream(
        app,
        id,
        models::TokenUsage::default(),
        Some(assistant_id),
        Some(user_id),
        Some(publication),
    )
}

pub(super) fn publish(
    app: &mut App,
    session_id: &str,
    publication: DraftPublication,
) -> Task<Message> {
    let DraftPublication { info, preview } = publication;
    use desktop_session::message::chat::stream::draft::{insert_publication, take_publication};
    let Some(draft) = take_publication(app.get_session_runtime_mut(session_id), session_id, &info)
    else {
        return Task::none();
    };
    let runtime = app.get_session_runtime_mut(session_id);
    runtime.draft_publication_pending = false;
    runtime.draft_request_failed = false;
    runtime.employee_target = None;
    insert_publication(app.workspace_state.project_sessions.entry(draft.project_path.clone()).or_default(), &info);
    if app.navigation_tabs.project_path.as_deref() == Some(draft.project_path.as_str()) {
        insert_publication(&mut app.session_state.sessions, &info);
    }
    app.session_state.session_previews
        .extend(crate::app::session::build_session_previews(preview.into_iter().collect()));
    if info.title.trim().is_empty()
        && !app.session_state.session_previews.contains_key(session_id)
        && let Some(title) = app.cached_first_user_title(session_id)
    {
        app.session_state.session_previews.insert(session_id.to_owned(), title);
    }
    apply_published_title(app, &info);

    if !info.title.trim().is_empty() {
        return Task::none();
    }
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint).ok()?;
            desktop_session::message::chat::stream::draft::poll_published_title(
                &client,
                info,
                draft.directory,
                crate::app::message::sleep,
            )
            .await
        },
        |result| {
            result.map_or(Message::None, |info| {
                Message::Chat(ChatMessage::PublishedSessionTitleLoaded(info))
            })
        },
    )
}

pub(super) fn apply_published_title(app: &mut App, info: &Info) {
    let changed = desktop_session::message::chat::stream::draft::apply_published_title(
        app.session_state.sessions.iter_mut().chain(app.workspace_state.project_sessions.values_mut().flatten()),
        info,
    );
    if changed {
        app.refresh_task_pet_session_title(&info.id, &info.title);
    }
}

#[cfg(test)]
pub(in crate::app::message::chat) fn publication_fixture(
    info: Info,
    preview: session_ui_types::ChatSessionMeta,
) -> DraftPublication {
    DraftPublication { info, preview: Some(preview) }
}
