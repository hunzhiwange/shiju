use crate::app::{App, Message, config::gateway_client_endpoint, session::EMPTY_SESSION_ID};
use desktop_chat_tools::state::KnowledgeEntry;
use desktop_session::{
    message::chat::selection::KnowledgeMessage,
    session::runtime::knowledge_scope,
};
use iced::Task;

fn active(app: &App) -> &str {
    app.session_state.active_session_id.as_deref().unwrap_or(EMPTY_SESSION_ID)
}

pub(crate) fn restore(app: &mut App) -> Task<Message> {
    if matches!(app.navigation_tabs.screen, crate::app::Screen::Project | crate::app::Screen::Home)
        && app.current_session_runtime_ref().is_some_and(|r| r.tool_selector.knowledge.refresh_on_return)
    {
        app.current_session_runtime_mut().tool_selector.knowledge.refresh_on_return = false;
        return update(app, KnowledgeMessage::Refresh);
    }
    Task::none()
}

pub(super) fn update(app: &mut App, message: KnowledgeMessage) -> Task<Message> {
    match message {
        KnowledgeMessage::Open => {
            app.popover_visibility = desktop_chat_input::popovers::Visibility {
                knowledge: true, ..Default::default()
            };
            app.session_state.input_popovers.set_media_shortcuts(true);
            let refresh = update(app, KnowledgeMessage::Refresh);
            app.current_session_runtime_mut().tool_selector.knowledge.query.clear();
            return refresh;
        }
        KnowledgeMessage::Close => {
            app.popover_visibility.knowledge = false;
            return Task::none();
        }
        KnowledgeMessage::Manage | KnowledgeMessage::Create => {
            use crate::app::message::{knowledge_tool, view, ViewMessage};
            app.popover_visibility.knowledge = false;
            app.session_state.input_popovers.set_media_shortcuts(false);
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
        if selection.matches_scope(&scope, &session) {
            selection.finish_refresh(&request, entries);
        }
        return Task::none();
    }

    let session = active(app).to_owned();
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let runtime = app.current_session_runtime_mut();
    let selection = &mut runtime.tool_selector.knowledge;
    if !selection.matches_scope(&scope, &session) {
        selection.restore(&scope, &session, Vec::new());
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
                    Message::Chat(Box::new(super::ChatMessage::SessionKnowledge(KnowledgeMessage::Loaded {
                        session: session.clone(),
                        request: request.clone(),
                        entries,
                    })))
                },
            );
        }
        KnowledgeMessage::Confirm => {
            if desktop_chat_input::input_panel::knowledge::confirm_draft(
                selection,
                &mut runtime.input_editor,
                i18n,
            ) {
                let editor = &runtime.input_editor;
                let draft = editor.text();
                let empty_session_editor = (session == EMPTY_SESSION_ID).then(|| editor.clone());
                app.session_state.input_text = draft;
                if let Some(editor) = empty_session_editor {
                    app.session_state.input_editor = editor;
                }
                app.popover_visibility.knowledge = false;
                app.session_state.input_popovers.set_media_shortcuts(false);
                return super::input::focus_after_picker(app);
            }
        }
        edit => desktop_chat_input::input_panel::knowledge::apply_edit(selection, edit),
    }
    Task::none()
}
