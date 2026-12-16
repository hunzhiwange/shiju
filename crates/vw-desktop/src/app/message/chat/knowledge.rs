use crate::app::{App, Message, config::gateway_client_endpoint, session::EMPTY_SESSION_ID};
use desktop_chat_tools::state::{KnowledgeEntry, KnowledgeRefresh};
use desktop_config::config_desktop::SESSION_KNOWLEDGE;
use desktop_session::{
    message::chat::selection::KnowledgeMessage,
    session::runtime::{knowledge_key, knowledge_scope},
};
use iced::Task;

fn active(app: &App) -> &str {
    app.session_state.active_session_id.as_deref().unwrap_or(EMPTY_SESSION_ID)
}

fn persist(app: &mut App, session: &str) -> Task<Message> {
    if session == EMPTY_SESSION_ID {
        return Task::none();
    }
    let scope = knowledge_scope(&gateway_client_endpoint());
    let selection = &app.get_session_runtime_mut(session).tool_selector.knowledge;
    if !selection.matches_scope(&scope, session) {
        return Task::none();
    }
    let ids = selection.snapshot();
    let key = knowledge_key(&scope, session);
    app.session_state.session_knowledge.insert(key.clone(), ids.clone());
    app.save_desktop_preference(SESSION_KNOWLEDGE, serde_json::json!({key: ids}))
}

pub(super) fn publish_draft(app: &mut App) -> Task<Message> {
    let session = active(app).to_owned();
    let scope = knowledge_scope(&gateway_client_endpoint());
    let selection = &mut app.current_session_runtime_mut().tool_selector.knowledge;
    if !selection.matches_scope(&scope, EMPTY_SESSION_ID) {
        return Task::none();
    }
    selection.publish_draft(&session);
    app.get_session_runtime_mut(EMPTY_SESSION_ID).tool_selector.knowledge = Default::default();
    persist(app, &session)
}

pub(crate) fn restore(app: &mut App) -> Task<Message> {
    if matches!(app.navigation_tabs.screen, crate::app::Screen::Project | crate::app::Screen::Home)
        && app.current_session_runtime_ref().is_some_and(|r| r.tool_selector.knowledge.refresh_on_return)
    {
        app.current_session_runtime_mut().tool_selector.knowledge.refresh_on_return = false;
        return update(app, KnowledgeMessage::Refresh);
    }
    if app.session_state.session_knowledge.is_empty()
        || app.session_state.active_session_id.is_none()
    {
        return Task::none();
    }
    let session = active(app);
    if app
        .current_session_runtime_ref()
        .is_some_and(|runtime| runtime.tool_selector.knowledge.bound_session() == session)
    {
        return Task::none();
    }
    let session = session.to_owned();
    let scope = knowledge_scope(&gateway_client_endpoint());
    let key = knowledge_key(&scope, &session);
    let ids = app.session_state.session_knowledge.get(&key).cloned().unwrap_or_default();
    let refresh = !ids.is_empty();
    app.current_session_runtime_mut().tool_selector.knowledge.restore(&scope, &session, ids);
    if refresh { update(app, KnowledgeMessage::Refresh) } else { Task::none() }
}

pub(super) fn update(app: &mut App, message: KnowledgeMessage) -> Task<Message> {
    match message {
        KnowledgeMessage::Open => {
            app.popover_visibility = desktop_chat_input::popovers::Visibility {
                knowledge: true, ..Default::default()
            };
            app.session_state.input_popovers.set_media_shortcuts(false);
            let refresh = update(app, KnowledgeMessage::Refresh);
            app.current_session_runtime_mut().tool_selector.knowledge.query.clear();
            let focus = iced::widget::operation::focus(
                desktop_chat_input::input_panel::knowledge::SEARCH_ID,
            );
            return Task::batch([refresh, focus]);
        }
        KnowledgeMessage::Close => {
            app.popover_visibility.knowledge = false;
            return super::input::focus_after_picker(app);
        }
        KnowledgeMessage::Manage | KnowledgeMessage::Create => {
            use crate::app::message::{knowledge_tool, view, ViewMessage};
            app.popover_visibility.knowledge = false;
            app.current_session_runtime_mut().tool_selector.knowledge.refresh_on_return = true;
            let open = view::update(app, ViewMessage::OpenKnowledge);
            if matches!(message, KnowledgeMessage::Create) {
                let create = knowledge_tool::update(
                    app, knowledge_tool::KnowledgeToolMessage::OpenCreateDatasetModal,
                );
                return Task::batch([open, create]);
            }
            return open;
        }
        _ => {}
    }
    let endpoint = gateway_client_endpoint();
    let scope = knowledge_scope(&endpoint);
    if let KnowledgeMessage::Loaded { session, request, entries } = message {
        let Some(runtime) = app.session_state.session_runtime_states.get_mut(&session) else {
            return Task::none();
        };
        let selection = &mut runtime.tool_selector.knowledge;
        if selection.matches_scope(&scope, &session)
            && let KnowledgeRefresh::Updated(removed) = selection.finish_refresh(&request, entries)
            && !removed.is_empty()
        {
            return persist(app, &session);
        }
        return Task::none();
    }

    let session = active(app).to_owned();
    let key = knowledge_key(&scope, &session);
    let ids = app.session_state.session_knowledge.get(&key).cloned().unwrap_or_default();
    let selection = &mut app.current_session_runtime_mut().tool_selector.knowledge;
    if !selection.matches_scope(&scope, &session) {
        selection.restore(&scope, &session, ids);
    }
    match message {
        KnowledgeMessage::Refresh => {
            let request = selection.begin_refresh();
            return Task::perform(
                async move {
                    let client = vw_gateway_client::GatewayClient::new(endpoint).ok()?;
                    let datasets = client.knowledge_datasets_list().await.ok()?;
                    Some(
                        datasets
                            .into_iter()
                            .map(|dataset| KnowledgeEntry {
                                document_count: dataset.document_count,
                                chunk_count: dataset.chunk_count,
                                id: dataset.id,
                                name: dataset.name,
                                description: dataset.description,
                            })
                            .collect(),
                    )
                },
                move |entries| {
                    Message::Chat(super::ChatMessage::SessionKnowledge(KnowledgeMessage::Loaded {
                        session: session.clone(),
                        request: request.clone(),
                        entries,
                    }))
                },
            );
        }
        edit => {
            if desktop_chat_input::input_panel::knowledge::apply_edit(selection, edit) {
                return persist(app, &session);
            }
        }
    }
    Task::none()
}
