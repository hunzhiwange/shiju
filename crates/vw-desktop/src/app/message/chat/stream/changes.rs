use super::ChatMessage;
use crate::app::{App, Message};
use desktop_session::session_gateway::changes::{ChangeContext, ChangeRequest};
use iced::{
    Task,
    futures::{StreamExt, stream},
};
use vw_api_session::SessionChangeUpdated;

pub(crate) fn context(app: &App) -> Option<ChangeContext> {
    let session_id = app.session_state.active_session_id.clone()?;
    Some(ChangeContext {
        directory: app.known_session_directory(&session_id),
        session_id,
        user_generation: app.session_state.gateway_user_generation,
        open_generation: app.session_state.session_view_cache.open_generation(),
    })
}

pub(crate) fn fetch(requests: Vec<ChangeRequest>) -> Task<Message> {
    if requests.is_empty() {
        return Task::none();
    }
    let client = crate::app::gateway_client();
    let responses = stream::iter(requests)
        .map(move |request| {
            let client = client.clone();
            async move {
                match client {
                    Ok(client) => request.fetch(&client).await,
                    Err(_) => request.failed(),
                }
            }
        })
        .buffer_unordered(4);
    Task::run(responses, |reply| Message::Chat(ChatMessage::SessionChangesLoaded(reply)))
}

pub(crate) fn history(app: &mut App, reconnect: bool) -> Task<Message> {
    let Some(ctx) = context(app) else { return Task::none() };
    let turns = app
        .chat_view
        .chat
        .iter()
        .zip(&app.chat_view.chat_message_ids)
        .filter(|(message, _)| message.role == session_ui_types::ChatRole::User)
        .filter_map(|(_, id)| id.as_deref());
    fetch(app.session_state.changes.history(&ctx, turns, reconnect))
}

pub(super) fn on_stream(
    app: &mut App,
    id: u64,
    session: &str,
    event: Option<&SessionChangeUpdated>,
) -> Task<Message> {
    let Some(ctx) = context(app) else { return Task::none() };
    let request = app
        .session_state
        .session_runtime_states
        .get(session)
        .and_then(|runtime| runtime.request_lifecycle.active_agent_request.as_ref());
    if ctx.session_id != session
        || !request.is_some_and(|req| req.id == id && req.root == ctx.directory)
    {
        return Task::none();
    }
    match event {
        Some(event) => fetch(app.session_state.changes.updated(&ctx, event)),
        None => history(app, true),
    }
}
