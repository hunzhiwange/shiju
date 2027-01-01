use super::{message, next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope};
use crate::app::components::input_panel::model_settings_action;
use crate::app::views::workflow_manager::handoff_directory::{AgentProfile, load_agent_directory};
use crate::app::{App, Message};
use desktop_chat_input::input_panel::execution_model_picker::Action as ModelAction;
use desktop_chat_input::input_panel::panel::AgentPickerAction;
use desktop_task_board::creation::{
    AiAgent, AiDirectory, AiEvent, AiReferenceAction, AiReferenceCatalog, AiReferences, Event,
    MODEL_PICKER_ID, PREVIEW_TITLE_ID, REFERENCE_RESULTS_ID, REFERENCE_SEARCH_ID,
};
use desktop_task_board::detail::FORM_PROMPT_EDITOR_ID;
use desktop_task_board::detail::reply::{Reference, ReferenceKind, ReferencePicker};
use desktop_task_board::panel::CREATE_TITLE_INPUT_ID;
use desktop_workflow_ui::workflow_manager::{HandoffModelAgent, ReferenceKind as HandoffKind};
use iced::Task;
use iced::widget::{operation, scrollable};

fn native_scope(
    app: &App,
) -> Option<desktop_chat_input::input_panel::execution_model_picker::NativeScope> {
    let state = &app.task_board.create;
    let directory = state.ai.as_ref()?.directory.as_ref()?;
    let mut scope = desktop_chat_input::input_panel::execution_model_picker::NativeScope::draft(
        &crate::app::config::gateway_client_endpoint(),
        app.main_window_id,
        format!("{MODEL_PICKER_ID}-{}", state.project_request),
        None,
        Some(state.project_path.clone()?),
        directory.selected.id.clone(),
        directory.acp_backend.clone()?,
    );
    scope.account_generation = app.session_state.gateway_user_generation;
    Some(scope)
}

pub(super) fn update(app: &mut App, event: AiEvent) -> Task<Message> {
    let scope = native_scope(app);
    let board = &mut app.task_board;
    let state = &mut board.create;
    if state.submitting || board.task_board_is_import_mode {
        return Task::none();
    }
    if let AiEvent::UseAgent(enabled) = event {
        if state.ai.is_some() == enabled {
            return Task::none();
        }
        state.ai = enabled.then(Default::default);
        state.editor = None;
        state.error = None;
        board.form_prompt.toolbar_menu = None;
        board.form_prompt.context_menu = Default::default();
        let load = if enabled { reload_directory(app, None) } else { Task::none() };
        return Task::batch([load, operation::focus(CREATE_TITLE_INPUT_ID)]);
    }
    let Some(ai) = &mut state.ai else {
        return Task::none();
    };
    if ai.native_scope.is_some() && ai.native_scope != scope {
        ai.model = Default::default();
        ai.native_scope = None;
        if matches!(event, AiEvent::Generate | AiEvent::Model(_) | AiEvent::NativeLoaded(_)) {
            return reload_directory(app, None);
        }
    }
    let event = match event {
        AiEvent::AgentPicker(AgentPickerAction::Open) => AiEvent::Model(ModelAction::Open),
        other => other,
    };
    match event {
        AiEvent::NativeLoaded(reply) => {
            if let Some(scope) = scope.as_ref() {
                ai.model.finish_native(scope, *reply);
            }
        }
        AiEvent::DirectoryLoaded { generation, result }
            if ai.directory_request == Some(generation) =>
        {
            ai.directory_request = None;
            match result {
                Ok((directory, references)) => {
                    if ai
                        .selected_agent
                        .as_ref()
                        .is_some_and(|previous| *previous != directory.selected.id)
                    {
                        ai.model = Default::default();
                        ai.references.selection = Default::default();
                    }
                    ai.selected_agent = Some(directory.selected.id.clone());
                    ai.model.reconcile(directory.model_context());
                    ai.directory = Some(directory);
                    ai.references.replace_catalog(references);
                }
                Err(error) => {
                    ai.model.dismiss();
                    state.error = Some(error);
                }
            }
        }
        AiEvent::PickAgent(id) if ai.generation.is_none() && ai.preview.is_none() => {
            ai.agent_picker.open = false;
            if ai.directory.as_ref().is_some_and(|directory| {
                directory.selected.id != id && directory.agents.iter().any(|agent| agent.id == id)
            }) {
                let open = ai.model.open;
                ai.model = Default::default();
                ai.model.open = open;
                ai.agent_picker.query.clear();
                ai.references = Default::default();
                return reload_directory(app, Some(id));
            }
        }
        AiEvent::AgentPicker(action)
            if ai.generation.is_none()
                && ai.preview.is_none()
                && ai.directory_request.is_none() =>
        {
            return ai.agent_picker.update(MODEL_PICKER_ID, action);
        }
        AiEvent::Model(ModelAction::Close) if ai.directory_request.is_some() => {
            ai.model.dismiss();
        }
        AiEvent::ReloadDirectory if ai.generation.is_none() && ai.preview.is_none() => {
            return reload_directory(app, None);
        }
        AiEvent::Model(ModelAction::Settings(settings)) if ai.model.open => {
            ai.model.open = false;
            return crate::app::message::view::update(app, model_settings_action(settings));
        }
        AiEvent::Model(action)
            if ai.generation.is_none()
                && ai.preview.is_none()
                && ai.directory_request.is_none() =>
        {
            if let Some(directory) = ai.directory.as_ref() {
                ai.agent_picker.open = false;
                ai.references.set_picker(None);
                state.editor = None;
                board.form_prompt.toolbar_menu = None;
                board.form_prompt.context_menu = Default::default();
                if action == ModelAction::Open {
                    ai.agent_picker.query.clear();
                }
                let focus = ai.model.update(directory.model_context(), MODEL_PICKER_ID, action);
                if ai.model.native_pending()
                    && let Some(scope) = scope
                {
                    ai.native_scope = Some(scope.clone());
                    let load = ai
                        .model
                        .native_task(scope, crate::app::gateway_client())
                        .map(|reply| message(Event::Ai(AiEvent::NativeLoaded(Box::new(reply)))));
                    return Task::batch([focus, load]);
                }
                return focus;
            }
        }
        AiEvent::UsePlanSkill(enabled) if ai.generation.is_none() && ai.preview.is_none() => {
            ai.use_plan_skill = enabled;
        }
        AiEvent::Reference(action) if ai.generation.is_none() && ai.preview.is_none() => {
            if matches!(action, AiReferenceAction::Open(_)) {
                ai.model.open = false;
                ai.agent_picker.open = false;
                state.editor = None;
                board.form_prompt.toolbar_menu = None;
                board.form_prompt.context_menu = Default::default();
            }
            return update_references(
                &mut ai.references,
                desktop_i18n::I18n::new(app.general_settings.desktop_locale),
                action,
            );
        }
        AiEvent::Generate => return generate(app),
        AiEvent::Confirm => return super::submit(app, true),
        AiEvent::CancelDraft => {
            if let Some((_, handle)) = ai.generation.take() {
                handle.abort();
            }
            ai.preview = None;
            state.error = None;
            return operation::focus(CREATE_TITLE_INPUT_ID);
        }
        AiEvent::DraftGenerated { generation, result }
            if ai.generation.as_ref().is_some_and(|(active, _)| *active == generation) =>
        {
            ai.generation = None;
            match result {
                Ok(draft) => {
                    ai.preview = Some(draft.into());
                    return operation::focus(PREVIEW_TITLE_ID);
                }
                Err(error) => {
                    state.error = Some(error);
                    return operation::focus(CREATE_TITLE_INPUT_ID);
                }
            }
        }
        AiEvent::EditTitle(path, title) => {
            if let Some(node) = ai.preview.as_mut().and_then(|preview| preview.node_mut(&path)) {
                node.title = title;
                state.error = None;
            }
        }
        AiEvent::EditDescription(path, action) => {
            if let Some(node) = ai.preview.as_mut().and_then(|preview| preview.node_mut(&path)) {
                let changed = action.is_edit();
                node.description.perform(action);
                if changed {
                    state.error = None;
                }
            }
        }
        _ => {}
    }
    Task::none()
}

fn update_references(
    references: &mut AiReferences,
    i18n: desktop_i18n::I18n,
    action: AiReferenceAction,
) -> Task<Message> {
    use AiReferenceAction::*;

    let kind = references.picker.and_then(ReferencePicker::kind);
    match action {
        Open(picker) => {
            references.set_picker(Some(picker));
            if picker.kind().is_some() {
                return operation::focus(REFERENCE_SEARCH_ID);
            }
        }
        Category(category) if matches!(references.picker, Some(ReferencePicker::Categories(current)) if current != category) =>
        {
            references.set_picker(Some(ReferencePicker::Categories(category)));
            if category.is_some() {
                return operation::focus(REFERENCE_SEARCH_ID);
            }
        }
        Close => {
            references.set_picker(None);
            return operation::focus(FORM_PROMPT_EDITOR_ID);
        }
        Search(query) if kind.is_some() => {
            references.query = query;
            references.highlighted = 0;
            return operation::snap_to(REFERENCE_RESULTS_ID, scrollable::RelativeOffset::START);
        }
        Navigate(down) if references.picker.is_some() => {
            let Some(kind) = kind else {
                let count = ReferenceKind::ALL.len();
                let step = if down { 1 } else { count - 1 };
                references.highlighted = (references.highlighted + step) % count;
                return Task::none();
            };
            let last = references.visible(i18n, kind).len().saturating_sub(1);
            references.highlighted = if down {
                (references.highlighted + 1).min(last)
            } else {
                references.highlighted.saturating_sub(1)
            };
            return operation::snap_to(
                REFERENCE_RESULTS_ID,
                scrollable::RelativeOffset {
                    x: Some(0.0),
                    y: Some(references.highlighted as f32 / last.max(1) as f32),
                },
            );
        }
        Choose | Toggle(_) => {
            let Some(kind) = kind else { return Task::none() };
            let visible = references.visible(i18n, kind);
            let item = match &action {
                Toggle(id) => visible.iter().find(|(item, _)| &item.id == id),
                _ => visible.get(references.highlighted),
            };
            if let Some((item, _)) = item {
                references.toggle(kind, item.id.clone());
            }
        }
        Clear => references.selection = Default::default(),
        _ => {}
    }
    Task::none()
}

fn generate(app: &mut App) -> Task<Message> {
    let board = &mut app.task_board;
    let state = &mut board.create;
    let (Some(path), Some(ai)) = (state.project_path.clone(), state.ai.as_mut()) else {
        return Task::none();
    };
    let Some(request) =
        ai.draft_request(&board.task_board_draft.description, &board.task_board_draft.prompt)
    else {
        return Task::none();
    };
    if state.candidates_loading || state.candidates_error.is_some() {
        return Task::none();
    }
    state.error = None;
    state.editor = None;
    board.form_prompt.toolbar_menu = None;
    board.form_prompt.context_menu = Default::default();
    let generation = next_agent_scheduler_status_generation();
    let (task, handle) = Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&path).await?;
            let client = crate::app::config::gateway_client()?;
            gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
                .agent_scheduler_create_task_draft(&scope, &request)
                .await
        },
        move |result| message(Event::Ai(AiEvent::DraftGenerated { generation, result })),
    )
    .abortable();
    ai.generation = Some((generation, handle.abort_on_drop()));
    task
}

pub(super) fn reload_directory(app: &mut App, selected: Option<String>) -> Task<Message> {
    let state = &mut app.task_board.create;
    let (Some(path), Some(ai)) = (state.project_path.clone(), state.ai.as_mut()) else {
        return Task::none();
    };
    let keep_open = selected.is_some() && ai.model.open;
    if selected.is_some() {
        ai.selected_agent = selected;
    }
    let selected = ai.selected_agent.clone();
    let generation = next_agent_scheduler_status_generation();
    ai.directory_request = Some(generation);
    ai.directory = None;
    ai.native_scope = None;
    ai.model.cancel_native();
    ai.model.open = keep_open;
    ai.agent_picker.open = false;
    ai.references.set_picker(None);
    ai.references.catalog = Default::default();
    state.error = None;
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let empty = i18n.__("没有可用的智能体").to_owned();
    Task::perform(load_directory(path, selected, empty), move |result| {
        message(Event::Ai(AiEvent::DirectoryLoaded { generation, result }))
    })
}

async fn load_directory(
    path: String,
    selected: Option<String>,
    empty: String,
) -> Result<(AiDirectory, AiReferenceCatalog), String> {
    let client = crate::app::config::gateway_client()?;
    let config = gateway_config::GatewayConfigClient::new(client.transport().clone());
    let mut profiles: Vec<AgentProfile> =
        serde_json::from_value(config.agent_profiles(Some(&path), false).await?)
            .map_err(|error| error.to_string())?;
    profiles.retain(|profile| profile.definition.enabled);
    profiles.sort_by(|a, b| a.key.cmp(&b.key));
    let options = profiles
        .iter()
        .map(|profile| AiAgent {
            id: profile.key.clone(),
            label: profile.definition.label.clone().unwrap_or_else(|| profile.key.clone()),
        })
        .collect::<Vec<_>>();
    let index = selected
        .as_ref()
        .and_then(|id| options.iter().position(|agent| agent.id == *id))
        .or_else(|| {
            options.iter().position(|agent| agent.id == config_agent::SHIJU_BUTLER_AGENT_KEY)
        })
        .or_else(|| (!options.is_empty()).then_some(0))
        .ok_or(empty)?;
    let catalog = load_agent_directory(&client, Some(&path), &profiles[index]).await;
    let (default_model, acp_backend, acp_sources) = match catalog.agent {
        HandoffModelAgent::Native { default_model } => (default_model, None, None),
        HandoffModelAgent::Acp { backend, sources } => (None, Some(backend), sources),
    };
    let directory = AiDirectory {
        selected: options[index].clone(),
        agents: options,
        default_model,
        acp_backend,
        acp_sources,
        models: catalog.models,
    };
    let kind = |kind| match kind {
        HandoffKind::Tool => ReferenceKind::Tool,
        HandoffKind::Skill => ReferenceKind::Skill,
        HandoffKind::Mcp => ReferenceKind::Mcp,
    };
    let references = AiReferenceCatalog {
        items: catalog
            .references
            .into_iter()
            .map(|item| Reference {
                kind: kind(item.kind),
                id: item.id,
                label: item.label,
                description: item.description,
            })
            .collect(),
        unavailable: catalog.unavailable.into_iter().map(kind).collect(),
    };
    Ok((directory, references))
}
