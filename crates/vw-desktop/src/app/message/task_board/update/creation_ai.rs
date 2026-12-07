use super::{message, next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope};
use crate::app::{App, Message};
use config_agent::{AgentDefault, AgentRuntime, DelegateAgentConfig};
use desktop_task_board::creation::{
    AiAgent, AiDirectory, AiEvent, Event, MODEL_PICKER_ID, PREVIEW_TITLE_ID,
};
use desktop_task_board::panel::CREATE_TITLE_INPUT_ID;
use iced::Task;
use iced::widget::operation;
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

pub(super) fn update(app: &mut App, event: AiEvent) -> Task<Message> {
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
    match event {
        AiEvent::DirectoryLoaded { generation, result }
            if ai.directory_request == Some(generation) =>
        {
            ai.directory_request = None;
            match result {
                Ok(directory) => {
                    if ai
                        .selected_agent
                        .as_ref()
                        .is_some_and(|previous| *previous != directory.selected.id)
                    {
                        ai.model = Default::default();
                    }
                    ai.selected_agent = Some(directory.selected.id.clone());
                    ai.model.reconcile(directory.model_context());
                    ai.directory = Some(directory);
                }
                Err(error) => state.error = Some(error),
            }
        }
        AiEvent::PickAgent(id)
            if ai.generation.is_none()
                && ai.preview.is_none()
                && ai.directory.as_ref().is_some_and(|directory| {
                    directory.selected.id != id
                        && directory.agents.iter().any(|agent| agent.id == id)
                }) =>
        {
            ai.model = Default::default();
            return reload_directory(app, Some(id));
        }
        AiEvent::ReloadDirectory if ai.generation.is_none() && ai.preview.is_none() => {
            return reload_directory(app, None);
        }
        AiEvent::Model(action)
            if ai.generation.is_none()
                && ai.preview.is_none()
                && ai.directory_request.is_none() =>
        {
            if let Some(directory) = ai.directory.as_ref() {
                state.editor = None;
                board.form_prompt.toolbar_menu = None;
                board.form_prompt.context_menu = Default::default();
                return ai.model.update(directory.model_context(), MODEL_PICKER_ID, action);
            }
        }
        AiEvent::UsePlanSkill(enabled) if ai.generation.is_none() && ai.preview.is_none() => {
            ai.use_plan_skill = enabled;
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
    if selected.is_some() {
        ai.selected_agent = selected;
    }
    let selected = ai.selected_agent.clone();
    let generation = next_agent_scheduler_status_generation();
    ai.directory_request = Some(generation);
    ai.directory = None;
    ai.model.open = false;
    state.error = None;
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let empty = i18n.__("没有可用的智能体").to_owned();
    Task::perform(load_directory(path, selected, empty), move |result| {
        message(Event::Ai(AiEvent::DirectoryLoaded { generation, result }))
    })
}

#[derive(serde::Deserialize)]
struct Profile {
    key: String,
    #[serde(flatten)]
    definition: DelegateAgentConfig,
}

async fn load_directory(
    path: String,
    selected: Option<String>,
    empty: String,
) -> Result<AiDirectory, String> {
    let client = crate::app::config::gateway_client()?;
    let config = gateway_config::GatewayConfigClient::new(client.transport().clone());
    let (profiles, providers) =
        tokio::join!(config.agent_profiles(Some(&path), false), client.provider_list(Some(&path)));
    let mut profiles: Vec<Profile> =
        serde_json::from_value(profiles?).map_err(|error| error.to_string())?;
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
    let profile = &profiles[index].definition;
    let mut directory = AiDirectory {
        selected: options[index].clone(),
        agents: options,
        default_model: None,
        acp_backend: None,
        acp_sources: None,
        models: providers.ok().map(|providers| {
            desktop_settings_providers::models::summarize_models(
                providers.all.into_iter().map(|provider| (provider.id.clone(), provider)).collect(),
            )
        }),
    };
    match &profile.runtime {
        AgentRuntime::Native => {
            directory.default_model = match &profile.defaults.model {
                AgentDefault::Fixed(model) => Some(format!("{}/{}", model.provider, model.model)),
                AgentDefault::Inherit if profile.has_complete_model_binding() => {
                    Some(format!("{}/{}", profile.provider, profile.model))
                }
                AgentDefault::Inherit => None,
            };
        }
        AgentRuntime::Acp { backend } => {
            directory.acp_backend = Some(backend.clone());
            directory.acp_sources =
                client.acp_model_source_capabilities(backend).await.ok().map(|options| {
                    options
                        .model_source_capabilities
                        .into_iter()
                        .filter(|capability| {
                            !profile.force_model_selection
                                || !matches!(
                                    capability,
                                    AcpModelSourceCapability::Supported {
                                        source: AcpModelSource::CliLocal
                                    }
                                )
                        })
                        .collect()
                });
        }
    }
    Ok(directory)
}
