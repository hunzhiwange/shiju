use crate::app::{App, Message};
use desktop_session::message::chat::input::task_mode as domain;
use iced::Task;

pub(super) fn handle_task_mode_toggled(app: &mut App, enabled: bool) -> Task<Message> {
    let runtime = app.current_session_runtime_mut();
    if !enabled {
        runtime.task_picker.open = false;
        runtime.task_picker.native.cancel_load();
    }
    domain::handle_task_mode_toggled(&mut runtime.task_mode_enabled, enabled);
    Task::none()
}
pub(super) fn handle_workflow_mode_toggled(app: &mut App, enabled: bool) -> Task<Message> {
    let runtime = app.current_session_runtime_mut();
    if !enabled || runtime.supports_workflow_mode() {
        domain::handle_workflow_mode_toggled(&mut runtime.workflow_mode_enabled, enabled);
    }
    Task::none()
}
pub(super) fn handle_goal_mode_toggled(app: &mut App, _enabled: bool) -> Task<Message> {
    let runtime = app.current_session_runtime_mut();
    domain::handle_goal_mode_toggled(&mut runtime.goal_mode_enabled, _enabled);
    Task::none()
}
pub(super) fn handle_task_mode_priority_changed(app: &mut App, value: String) -> Task<Message> {
    let runtime = app.current_session_runtime_mut();
    domain::handle_task_mode_priority_changed(&mut runtime.task_mode_priority, value);
    Task::none()
}
pub(super) fn handle_task_mode_model_changed(app: &mut App, model: String) -> Task<Message> {
    let options =
        crate::app::components::input_panel::reasoning_selector::model_reasoning_effort_options(
            app,
            model.trim(),
        );
    let runtime = app.current_session_runtime_mut();
    runtime.task_picker.edited = true;
    runtime.task_picker.native.clear();
    domain::handle_task_mode_model_changed(
        &mut runtime.task_mode_executor,
        &mut runtime.task_mode_reasoning_effort,
        &mut runtime.task_mode_model,
        model,
        &options,
    );
    Task::none()
}
pub(super) fn handle_task_mode_executor_changed(
    app: &mut App,
    executor: Option<String>,
) -> Task<Message> {
    app.popover_visibility.executor = false;
    let runtime = app.current_session_runtime_mut();
    let open = runtime.task_picker.open;
    runtime.change_task_executor(executor);
    if open {
        update_picker(app, PickerEvent::Action(picker::Action::Open))
    } else {
        load_sources(app)
    }
}
pub(super) fn handle_task_mode_reasoning_effort_changed(
    app: &mut App,
    reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
) -> Task<Message> {
    let runtime = app.current_session_runtime_mut();
    domain::handle_task_mode_reasoning_effort_changed(
        &mut runtime.task_mode_reasoning_effort,
        reasoning_effort,
    );
    Task::none()
}
use desktop_chat_input::input_panel::{
    execution_model_picker as picker,
    task_mode::{PICKER_ID, PickerEvent, picker_context},
};
use desktop_session::message::chat::native::NativeScope;
use desktop_task_board::message::TaskBoardMessage;
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

fn emit(event: PickerEvent) -> Message {
    Message::TaskBoard(Box::new(TaskBoardMessage::TaskModePicker(event)))
}

pub(crate) fn profile(app: &App, backend: &str, requested: Option<&str>) -> Option<String> {
    let requested = requested.filter(|key| *key != desktop_task_model::TASK_AGENT_MAIN);
    let profiles = app.agents_settings.entries.iter().filter(|entry| {
        entry.enabled && !entry.force_model_selection
            && requested.is_none_or(|key| entry.key == key)
            && entry.key != desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE
            && matches!(&entry.runtime, config_agent_profile::AgentRuntime::Acp { backend: id } if id == backend)
    });
    let mut profiles = profiles.peekable();
    let first = profiles.next()?;
    if first.builtin || profiles.peek().is_none() {
        return Some(first.key.clone());
    }
    profiles.find(|profile| profile.builtin).map(|entry| entry.key.clone())
}

fn scope(app: &App) -> Option<NativeScope> {
    let runtime = app.current_session_runtime_ref()?;
    let backend = runtime.task_mode_executor.as_deref()?;
    let profile = profile(app, backend, None)?;
    let mut scope = NativeScope::draft(
        &crate::app::config::gateway_client_endpoint(),
        app.main_window_id,
        app.session_state.active_session_id.clone().unwrap_or_else(|| "__empty__".into()),
        None,
        Some(app.navigation_tabs.project_path.clone()?),
        profile,
        backend.into(),
    );
    scope.account_generation = app.session_state.gateway_user_generation;
    Some(scope)
}

fn load_sources(app: &mut App) -> Task<Message> {
    let current = scope(app);
    let runtime = app.current_session_runtime_mut();
    let state = &mut runtime.task_picker;
    if current != state.scope {
        state.native.clear();
        state.scope = current.clone();
        state.sources = None;
        state.loading = None;
        if runtime.task_mode_model == desktop_task_model::TASK_MODEL_ACP_NATIVE {
            runtime.task_mode_model.clear();
        }
    }
    let Some(current) = current else {
        if runtime.task_mode_executor.is_some() {
            return app.show_localized_toast(
                crate::app::state::ToastKind::Warning,
                "无法确认原生选项",
                vec![],
            );
        }
        return Task::none();
    };
    if state.sources.is_some() || state.loading.is_some() {
        return Task::none();
    }
    let id = desktop_session::message::chat::acp_options::next_source_request_id();
    state.loading = Some(id);
    let backend = current.backend.clone();
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let result = client?.acp_model_source_capabilities(&backend).await?;
            Ok::<_, String>(result.model_source_capabilities)
        },
        move |result| emit(PickerEvent::Sources(current.clone(), id, result.map_err(|_| ()))),
    )
}

pub(crate) fn ready(app: &App) -> bool {
    let Some(runtime) = app.current_session_runtime_ref() else { return false };
    if runtime.task_mode_executor.is_none() {
        return runtime.task_mode_model != desktop_task_model::TASK_MODEL_ACP_NATIVE;
    }
    let state = &runtime.task_picker;
    if state.scope.is_none() || state.scope != scope(app) {
        return false;
    }
    let context = picker_context(
        &app.model_settings.providers,
        app.chat_default_model(),
        runtime.task_mode_executor.as_deref(),
        state.sources.as_deref(),
    );
    picker::Picker::for_task(state, &runtime.task_mode_model, runtime.task_mode_reasoning_effort)
        .can_submit(context)
}

pub(crate) fn update_picker(app: &mut App, event: PickerEvent) -> Task<Message> {
    let current = scope(app);
    let origin = match &event {
        PickerEvent::Loaded(reply) => Some(&reply.scope),
        PickerEvent::Sources(scope, ..) => Some(scope),
        PickerEvent::Action(_) | PickerEvent::SearchAgents(_) => None,
    };
    if let Some(origin) = origin
        && current.as_ref() != Some(origin)
    {
        if let Some(runtime) = app.session_state.session_runtime_states.get_mut(&origin.form) {
            let state = &mut runtime.task_picker;
            if state.scope.as_ref() == Some(origin) {
                match event {
                    PickerEvent::Loaded(reply) if state.native.generation() == reply.generation => {
                        state.native.invalidate_native();
                    }
                    PickerEvent::Sources(_, id, _) if state.loading == Some(id) => {
                        state.loading = None
                    }
                    _ => {}
                }
                state.open = false;
            }
        }
        return Task::none();
    }
    let runtime = app.current_session_runtime_mut();
    let state = &mut runtime.task_picker;
    let action = match event {
        PickerEvent::SearchAgents(query) if runtime.task_mode_enabled && state.open => {
            state.agent_query = query;
            return iced::widget::operation::snap_to(
                picker::control_id(PICKER_ID, "agents"),
                iced::widget::operation::RelativeOffset::START,
            );
        }
        PickerEvent::Loaded(reply) => {
            if let Some(current) = current
                && state.scope.as_ref() == Some(&current)
            {
                state.native.apply_reply(&current, reply);
            }
            return Task::none();
        }
        PickerEvent::Sources(saved, id, result) => {
            if current.as_ref() != Some(&saved)
                || state.loading != Some(id)
                || state.scope.as_ref() != Some(&saved)
            {
                return Task::none();
            }
            state.loading = None;
            let Ok(sources) = result else {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Warning,
                    "无法确认原生选项",
                    vec![],
                );
            };
            let supported =
                |source| sources.contains(&AcpModelSourceCapability::Supported { source });
            let native_only =
                supported(AcpModelSource::CliLocal) && !supported(AcpModelSource::SessionModel);
            state.sources = Some(sources);
            if native_only {
                runtime.task_mode_model = desktop_task_model::TASK_MODEL_ACP_NATIVE.into();
                runtime.task_mode_reasoning_effort = None;
            }
            if !state.open {
                return Task::none();
            }
            picker::Action::Open
        }
        PickerEvent::Action(action) if runtime.task_mode_enabled => {
            if action == picker::Action::Open {
                state.agent_query.clear();
            }
            action
        }
        _ => return Task::none(),
    };
    if let picker::Action::Settings(settings) = action {
        state.open = false;
        return crate::app::message::view::update(
            app,
            crate::app::components::input_panel::model_settings_action(settings),
        );
    }
    if action == picker::Action::Open
        && runtime.task_mode_executor.is_some()
        && (state.sources.is_none() || state.scope != current)
    {
        state.open = true;
        return load_sources(app);
    }
    if current != state.scope {
        state.open = false;
        state.native.clear();
        return Task::none();
    }
    let executor = runtime.task_mode_executor.clone();
    let state = &runtime.task_picker;
    let mut picker = picker::Picker::for_task(
        state,
        &runtime.task_mode_model,
        runtime.task_mode_reasoning_effort,
    );
    let sources = state.sources.clone();
    let context = picker_context(
        &app.model_settings.providers,
        app.chat_default_model(),
        executor.as_deref(),
        sources.as_deref(),
    );
    let focus = picker.update(context, PICKER_ID, action);
    let request = current.map_or_else(Task::none, |scope| {
        picker
            .native_task(scope, crate::app::gateway_client())
            .map(|reply| emit(PickerEvent::Loaded(reply)))
    });
    picker.save_task(app.current_session_runtime_mut());
    Task::batch([focus, request])
}
