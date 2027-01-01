use super::ChatMessage;
use crate::app::{App, Message};
use desktop_session::message::chat::native::{NativeAction, NativeScope};
use iced::Task;
use vw_api_acp_model::acp_model_source::AcpModelSource;

fn next_source_request_id() -> u64 {
    desktop_session::message::chat::acp_options::next_source_request_id()
}

pub(super) fn update(app: &mut App, message: ChatMessage) -> Task<Message> {
    match message {
        ChatMessage::AcpNativeSearch(query) => {
            app.current_session_runtime_mut().acp_options_state.native_query = query;
            iced::widget::operation::snap_to(
                desktop_chat_input::input_panel::execution_model_picker::control_id("chat", "scroll"),
                iced::widget::operation::RelativeOffset::START,
            )
        }
        ChatMessage::AcpNative(action) => {
            let id = app.session_state.active_session_id.clone().unwrap_or_else(|| "__empty__".into());
            native(app, &id, action)
        }
        ChatMessage::AcpNativeLoaded(reply) => {
            let id = reply.scope.form.clone();
            let current = scope(app, &id);
            let Some(runtime) = app.session_state.session_runtime_states.get_mut(&id) else {
                return Task::none();
            };
            let options = &mut runtime.acp_options_state;
            if options.native_scope.as_ref() != Some(&reply.scope) {
                return Task::none();
            }
            if let Some(current) = current.filter(|current| current == &reply.scope) {
                options.native.apply_reply(&current, reply);
            } else if options.native.generation() == reply.generation {
                options.clear_native();
            }
            Task::none()
        }
        ChatMessage::AcpModelInputDraftChanged(value) => {
            if app.current_session_has_started() {
                return Task::none();
            }
            let runtime = app.current_session_runtime_mut();
            if runtime
                .acp_options_state
                .set_model_input_draft(value, runtime.request_lifecycle.is_requesting)
            {
                app.invalidate_project_chat_preferences_read();
            }
            Task::none()
        }
        ChatMessage::AcpSourceRefresh => {
            let project = app.navigation_tabs.project_path.clone();
            let session_id = app.session_state.active_session_id.clone().unwrap_or_else(|| "__empty__".into());
            let directory = super::stream::session_directory_for_save(app, &session_id);
            let runtime = app.get_session_runtime_mut(&session_id);
            if runtime.is_employee_chat() {
                return Task::none();
            }
            let Some((agent, request_id, draft_options)) =
                runtime.begin_acp_source_refresh(&session_id)
            else {
                return Task::none();
            };
            runtime.acp_options_state.source_project = project;
            Task::perform(
                async move {
                    let result = async {
                        let client = crate::app::gateway_client()?;
                        desktop_session::message::chat::acp_options::load_source_options(
                            &gateway_session::GatewaySessionClient::new(client.transport().clone()),
                            &session_id,
                            directory.as_deref(),
                            &agent,
                            draft_options,
                        )
                        .await
                    }
                    .await;
                    ChatMessage::AcpSourceLoaded { session_id, request_id, agent, result }
                },
                |msg| Message::Chat(Box::new(msg)),
            )
        }
        ChatMessage::AcpSourceLoaded { session_id, request_id, agent, result } => {
            let Some(runtime) = app.session_state.session_runtime_states.get_mut(&session_id) else {
                return Task::none();
            };
            if runtime.acp_options_state.source_request_id != Some(request_id)
                || runtime.acp_agent.as_deref() != Some(agent.as_str())
                || runtime.acp_options_state.source_pending.is_some()
            {
                return Task::none();
            }
            if session_id == "__empty__" && runtime.acp_options_state.source_project.take()
                .is_some_and(|project| Some(&project) != app.navigation_tabs.project_path.as_ref())
            {
                runtime.acp_options_state.pending = false;
                runtime.acp_options_state.source_request_id = None;
                runtime.acp_options_state.clear_native();
                return Task::none();
            }
            match runtime.apply_acp_source_loaded(request_id, &agent, result) {
                Ok(()) => refresh_native(app, &session_id),
                Err(error) => {
                    let options = &mut runtime.acp_options_state.options;
                    options.model_source_capabilities.clear();
                    options.verified_cli_release = None;
                    options.verified_platform = None;
                    let refresh = refresh_native(app, &session_id);
                    app.show_message_toast(
                        crate::app::state::ToastKind::Error,
                        desktop_i18n::input::feedback(&error),
                    ).chain(refresh)
                }
            }
        }

        ChatMessage::AcpModelSourceSaved {
            session_id,
            request_id,
            project_path,
            update,
            result,
        } => {
            if session_id == "__empty__" && app.navigation_tabs.project_path != project_path {
                if let Some(runtime) = app.session_state.session_runtime_states.get_mut(&session_id)
                    && runtime.acp_options_state.source_request_id == Some(request_id)
                {
                    runtime.acp_options_state.source_pending = None;
                    runtime.acp_options_state.source_request_id = None;
                }
                return Task::none();
            }
            let active = if session_id == "__empty__" {
                app.session_state.active_session_id.is_none()
            } else {
                app.session_state.active_session_id.as_deref() == Some(&session_id)
            };
            let Some(runtime) = app.session_state.session_runtime_states.get_mut(&session_id) else {
                return Task::none();
            };
            if !runtime.acp_options_state.source_save_matches(
                request_id,
                &update,
                runtime.acp_agent.as_deref(),
            ) {
                return Task::none();
            }
            match runtime.acp_options_state.apply_source_saved(&update, result) {
                Ok(confirmed) => {
                    let (boundary, unstarted_fork) = runtime.confirm_acp_source_saved(confirmed);
                    app.sync_active_session_preferences();
                    let refresh = refresh_native(app, &session_id);
                    if boundary && active {
                        app.show_localized_toast(crate::app::state::ToastKind::Info, if unstarted_fork {
                            "模型来源已保存；首次发送将保留分叉历史"
                        } else {
                            "模型来源已保存；下一轮创建新的 ACP 会话，不继承原生会话上下文"
                        }, vec![]).chain(refresh)
                    } else {
                        refresh
                    }
                }
                Err(error) => app.show_message_toast(crate::app::state::ToastKind::Error, desktop_i18n::input::feedback(&(error))),
            }
        }
        ChatMessage::AcpOptionsClose => {
            let options = &mut app.current_session_runtime_mut().acp_options_state;
            options.open = false;
            options.native.cancel_load();
            Task::none()
        }
        ChatMessage::AcpSessionRead { session_id, request_id, result } => {
            if app.session_state.session_runtime_states.get(&session_id)
                .is_some_and(|runtime| runtime.acp_options_state.option_request_id == Some(request_id))
            {
                return update(app, ChatMessage::AcpOptionsLoaded { session_id, result });
            }
            Task::none()
        }
        ChatMessage::AcpOptionsLoaded { session_id, result } => {
            let Some(runtime) = app.session_state.session_runtime_states.get_mut(&session_id) else {
                return Task::none();
            };
            match runtime.apply_acp_options_loaded(result) {
                Ok(()) => refresh_native(app, &session_id),
                Err(error) => app.show_message_toast(crate::app::state::ToastKind::Error, desktop_i18n::input::feedback(&(error))),
            }
        }

        ChatMessage::AcpOptionsOpen | ChatMessage::AcpOptionSelected(_) => {
            let session_id = app.session_state.active_session_id.clone().unwrap_or_else(|| "__empty__".into());
            let directory = super::stream::session_directory_for_save(app, &session_id);
            let runtime = app.get_session_runtime_mut(&session_id);
            if runtime.is_employee_chat()
                || runtime.acp_agent.is_none()
                || runtime.request_lifecycle.is_requesting
                || runtime.acp_options_state.native.native_pending()
                || runtime.full_access_saving
                || runtime.acp_options_state.pending
                || runtime.acp_options_state.source_pending.is_some()
            {
                return Task::none();
            }
            if matches!(message, ChatMessage::AcpOptionsOpen) {
                runtime.acp_options_state.open = true;
                runtime.acp_options_state.native_query.clear();
                if session_id == "__empty__"
                    || (runtime.draft.is_some() && !runtime.acp_options_state.options.connected)
                {
                    return update(app, ChatMessage::AcpSourceRefresh);
                }
            }
            if let ChatMessage::AcpOptionSelected(ref choice) = message {
                use vw_api_acp_model::{acp_session::AcpOptionKind, native_options::*};
                if runtime.acp_model_source == AcpModelSource::CliLocal {
                    return native(app, &session_id, NativeAction::Select(AcpNativeEntry {
                        address: (&choice.kind).into(),
                        value: AcpNativeValue::Select(choice.value.clone()),
                    }));
                }
                if matches!(choice.kind, AcpOptionKind::Model)
                    || matches!(&choice.kind, AcpOptionKind::Config { id } if id == "model")
                {
                    return Task::none();
                }
            }
            let selection = match message {
                ChatMessage::AcpOptionSelected(selection) => Some(selection),
                _ => None,
            };
            match runtime.acp_options_state.begin_option(selection.as_ref()) {
                Ok(true) => {}
                Ok(false) => return Task::none(),
                Err(source) => {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Warning,
                        source,
                        vec![],
                    );
                }
            }
            let request_id = next_source_request_id();
            runtime.acp_options_state.option_request_id = Some(request_id);
            Task::perform(
                async move {
                    let result = async {
                        let client = crate::app::gateway_client()?;
                        desktop_session::message::chat::acp_options::load_or_select_options(
                            &gateway_session::GatewaySessionClient::new(client.transport().clone()),
                            &session_id,
                            directory.as_deref(),
                            selection.as_ref(),
                        )
                        .await
                    }
                    .await;
                    ChatMessage::AcpSessionRead { session_id, request_id, result }
                },
                |msg| Message::Chat(Box::new(msg)),
            )
        }
        _ => Task::none(),
    }
}

pub(super) fn select_source(
    app: &mut App,
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    model: Option<String>,
) -> Task<Message> {
    let session_id = app.session_state.active_session_id.clone().unwrap_or_else(|| "__empty__".into());
    let directory = super::stream::session_directory_for_save(app, &session_id);
    let project_path = app.navigation_tabs.project_path.clone();
    let request_id = next_source_request_id();
    let default_model = app.chat_default_model().map(str::to_owned);
    let runtime = app.get_session_runtime_mut(&session_id);
    if runtime.is_employee_chat() {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "识矩数字员工仅使用智能体原生模型", vec![]);
    }
    let Some(agent) = runtime.acp_agent.clone() else {
        return Task::none();
    };
    let model = model.unwrap_or_else(|| {
        if runtime.model.is_empty() {
            default_model.unwrap_or_default()
        } else {
            runtime.model.clone()
        }
    });
    let update = match runtime.acp_options_state.begin_source(
        request_id,
        agent,
        source,
        model,
        runtime.request_lifecycle.is_requesting,
    ) {
        Ok(update) => update,
        Err(error) => return app.show_message_toast(crate::app::state::ToastKind::Error, desktop_i18n::input::feedback(&(error))),
    };
    let draft = session_id == "__empty__" || runtime.draft.is_some();
    app.invalidate_project_chat_preferences_read();
    Task::perform(
        async move {
            let result = async {
                let client = crate::app::gateway_client()?;
                desktop_session::message::chat::acp_options::save_source_options(
                    &gateway_session::GatewaySessionClient::new(client.transport().clone()),
                    &session_id,
                    directory.as_deref(),
                    &update,
                    draft,
                )
                .await
            }
            .await;
            ChatMessage::AcpModelSourceSaved {
                session_id,
                request_id,
                project_path,
                update,
                result,
            }
        },
        |msg| Message::Chat(Box::new(msg)),
    )
}

fn scope(app: &App, id: &str) -> Option<NativeScope> {
    let runtime = app.session_state.session_runtime_states.get(id)?;
    let backend = runtime.acp_agent.clone()?;
    let agent = desktop_session::message::chat::session::request_delegate_agent(runtime.agent.clone())?;
    if runtime.is_employee_chat() || runtime.acp_model_source != AcpModelSource::CliLocal
        || app.agents_settings.entries.iter().any(|entry| entry.key == agent && entry.force_model_selection)
    {
        return None;
    }
    let directory = super::stream::session_directory_for_save(app, id);
    let mut scope = NativeScope::draft(
        &crate::app::config::gateway_client_endpoint(), app.main_window_id, id.to_owned(),
        app.workspace_state.project_id.clone(), directory, agent, backend,
    );
    scope.account_generation = app.session_state.gateway_user_generation;
    if !runtime.acp_draft(id) {
        scope.session = Some(id.to_owned());
    }
    Some(scope)
}

pub(super) fn native(app: &mut App, id: &str, action: NativeAction) -> Task<Message> {
    let Some(scope) = scope(app, id) else { return Task::none() };
    let Some(runtime) = app.session_state.session_runtime_states.get_mut(id) else {
        return Task::none();
    };
    let options = &mut runtime.acp_options_state;
    if runtime.request_lifecycle.is_requesting || runtime.request_lifecycle.active_agent_request.is_some()
        || !runtime.request_lifecycle.queue.is_empty()
        || options.pending || options.source_pending.is_some() || runtime.full_access_saving
    {
        return Task::none();
    }
    if matches!(action, NativeAction::Select(_) | NativeAction::Reset)
        && !options.options.model_source_capabilities.contains(
            &vw_api_acp_model::acp_model_source::AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal })
    {
        return Task::none();
    }
    if options.native_scope.as_ref() != Some(&scope) {
        options.clear_native();
        options.native_scope = Some(scope.clone());
    }
    options.native.bind(&scope.backend);
    if action == NativeAction::Load && scope.session.is_some() {
        options.native.refresh_live();
    } else {
        options.native.start(action);
    }
    let task = options.native.task(scope, crate::app::gateway_client());
    if options.native.native_pending() {
        app.invalidate_project_chat_preferences_read();
    }
    task.map(|reply| Message::Chat(Box::new(ChatMessage::AcpNativeLoaded(reply))))
}

fn refresh_native(app: &mut App, id: &str) -> Task<Message> {
    if app.session_state.active_session_id.as_deref().unwrap_or("__empty__") != id {
        return Task::none();
    }
    let Some(runtime) = app.current_session_runtime_ref() else { return Task::none() };
    if runtime.acp_draft(id) && !app.popover_visibility.model && !runtime.acp_options_state.open {
        return Task::none();
    }
    native(app, id, NativeAction::Load)
}

pub(super) fn ensure_scope(app: &mut App) -> bool {
    let id = app.session_state.active_session_id.as_deref().unwrap_or("__empty__");
    let Some(old) = app.current_session_runtime_ref().and_then(|r| r.acp_options_state.native_scope.as_ref()) else {
        return true;
    };
    if scope(app, id).as_ref() == Some(old) {
        return true;
    }
    let options = &mut app.current_session_runtime_mut().acp_options_state;
    let selected = options.native.acp_native_selection().is_some();
    options.clear_native();
    !selected
}
