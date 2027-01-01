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
    Task::run(responses, |reply| Message::Chat(Box::new(ChatMessage::SessionChangesLoaded(reply))))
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
    let changes = fetch(app.session_state.changes.history(&ctx, turns, reconnect));
    Task::batch([
        changes,
        crate::app::subagents::collaboration::history(app, ctx.clone()),
        crate::app::message::knowledge_tool::history(app, ctx, reconnect),
    ])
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

pub(super) fn refresh_card(app: &mut App, turn: &str) -> Task<Message> {
    use session_ui_types::ChatRole::{Assistant, User};
    let chat = &app.chat_view.chat;
    let Some(start) = chat
        .iter()
        .zip(&app.chat_view.chat_message_ids)
        .position(|(msg, id)| msg.role == User && id.as_deref() == Some(turn))
    else {
        return Task::none();
    };
    let Some(idx) = chat
        .iter()
        .enumerate()
        .skip(start + 1)
        .take_while(|(_, msg)| msg.role != User)
        .filter_map(|(idx, msg)| (msg.role == Assistant).then_some(idx))
        .last()
    else {
        return Task::none();
    };

    // Card state lives outside the cached markdown and tool bodies.
    let changes = &app.session_state.changes;
    let Some(ctx) = context(app) else { return Task::none() };
    let extra = match changes.summary(&ctx, Some(turn)) {
        Some(desktop_session::session_gateway::changes::Load::Ready(summary)) => {
            desktop_chat_view::message_view::contracts::change_card_height(
                summary.files.len(),
                changes.expanded(&ctx, turn),
                summary.coverage,
            )
        }
        Some(desktop_session::session_gateway::changes::Load::Failed) => 30.0,
        _ => 0.0,
    };
    let base = desktop_chat_view::chat_ui::cached_message_height(
        chat,
        &app.chat_view.chat_render_cache,
        idx,
    )
    .unwrap_or_else(|| {
        desktop_chat_view::message_view::text::estimate_message_height_rough(&chat[idx].content)
    });
    if !app.chat_view.chat_auto_scroll {
        app.chat_view.chat_virtualizer.preserve_current_anchor_around();
    }
    app.apply_stream_tail_estimated_height(idx, base + extra);
    super::super::measure_visible_chat_messages_task(app)
}

pub(super) fn on_card(
    app: &mut App,
    action: desktop_session::session_gateway::changes::CardAction,
) -> Task<Message> {
    use desktop_session::session_gateway::changes::CardAction;
    let Some(ctx) = context(app) else { return Task::none() };
    match action {
        CardAction::Toggle { context, turn } if context == ctx => {
            app.session_state.changes.toggle_card(&ctx, &turn);
            refresh_card(app, &turn)
        }
        CardAction::Preview { context, turn, file } if context == ctx => fetch(
            app.session_state.changes.request_preview(&ctx, &turn, &file).into_iter().collect(),
        ),
        CardAction::Open { context, turn, file } if context == ctx => {
            crate::app::message::git::diff::open(app, &ctx, turn, file)
        }
        CardAction::Panel { epoch, action } => {
            crate::app::message::git::diff::action(app, epoch, action)
        }
        _ => Task::none(),
    }
}
