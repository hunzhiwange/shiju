use super::{App, Message, Task, WorkflowManagerMessage, active_drawer_path, domain};
use config_agent::DelegateAgentConfig;
use config_agent_profile::{AgentDefault, AgentRuntime};
use domain::{
    HandoffDirectory, HandoffDirectoryRequest, HandoffDirectoryScope, HandoffModelAgent,
    HandoffReference, ReferenceKind,
};
use gateway_config::GatewayConfigClient;
use gateway_desktop_settings::GatewayDesktopSettingsClient;
use gateway_interaction::{GatewayInteractionClient, SessionMcpToolsQuery};
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
use vw_gateway_client::GatewayClient;

#[derive(serde::Deserialize)]
pub(crate) struct AgentProfile {
    pub(crate) key: String,
    #[serde(flatten)]
    pub(crate) definition: DelegateAgentConfig,
}

pub(super) fn project_path(app: &App) -> Option<String> {
    use crate::app::Screen;
    use crate::app::components::system_settings::task_settings;
    use desktop_settings_shell::SystemTab;

    let preview_visible = if app.navigation_panels.show_system_settings {
        task_settings::active_tab(app) == Some(SystemTab::TaskWorkflow)
    } else {
        crate::app::resource_tabs::apps::content_screen(app) == Screen::WorkflowManager
    };
    super::creation_handoff_path(app)
        .or_else(|| active_drawer_path(app))
        .or_else(|| {
            app.workflow_manager
                .handoff_editor_project()
                .filter(|path| preview_visible && task_settings::project_path(app) == Some(*path))
        })
        .map(str::to_owned)
}

fn scope(app: &App, endpoint: &gateway_endpoint::GatewayEndpoint) -> HandoffDirectoryScope {
    HandoffDirectoryScope {
        window: app.main_window_id,
        account_generation: app.session_state.gateway_user_generation,
        template_directory: super::project_path(app).map(str::to_owned),
        gateway: endpoint.base_url(),
        tenant: endpoint.tenant_scope().clone(),
        user: endpoint.user_id().clone(),
    }
}

pub(super) fn refresh(app: &mut App) -> Task<Message> {
    let project = project_path(app);
    let endpoint = crate::app::config::gateway_client_endpoint();
    let requests =
        app.workflow_manager.begin_handoff_directories(&scope(app, &endpoint), project.as_deref());
    if requests.is_empty() {
        return Task::none();
    }
    let client = GatewayClient::new(endpoint);
    Task::batch(requests.into_iter().map(|request| {
        let query = request.clone();
        let client = client.clone();
        Task::perform(async move { load(client?, &query).await }, move |result| {
            Message::WorkflowManager(Box::new(WorkflowManagerMessage::HandoffCapabilitiesLoaded {
                request: request.clone(),
                result,
            }))
        })
    }))
}

pub(super) fn loaded(
    app: &mut App,
    request: HandoffDirectoryRequest,
    result: Result<HandoffDirectory, String>,
) {
    let endpoint = crate::app::config::gateway_client_endpoint();
    let project = project_path(app);
    app.workflow_manager.finish_handoff_directory(
        &scope(app, &endpoint),
        project.as_deref(),
        &request,
        result,
    );
}

async fn load(
    client: GatewayClient,
    request: &HandoffDirectoryRequest,
) -> Result<HandoffDirectory, String> {
    let project = request.project.as_deref();
    let agent = load_agent_profiles(&client, project).await?
        .into_iter()
        .find(|profile| profile.key == request.agent && profile.definition.enabled)
        .ok_or_else(|| "Agent is unavailable".to_owned())?;
    Ok(load_agent_directory(&client, project, &agent).await)
}

pub(crate) async fn load_agent_profiles(
    client: &GatewayClient,
    project: Option<&str>,
) -> Result<Vec<AgentProfile>, String> {
    let config = GatewayConfigClient::new(client.transport().clone());
    let profiles = match project {
        Some(_) => config.agent_profiles(project, true).await?,
        None => config.global_agent_profiles().await?,
    };
    serde_json::from_value(profiles).map_err(|error| error.to_string())
}

pub(crate) async fn load_agent_directory(
    client: &GatewayClient,
    project: Option<&str>,
    profile: &AgentProfile,
) -> HandoffDirectory {
    let transport = client.transport();
    let interaction = GatewayInteractionClient::new(transport.clone());
    let skills_client = GatewayDesktopSettingsClient::new(transport.clone());
    let agent = &profile.definition;
    // This only reads source support. The editor requests native options on
    // demand through Picker::native_task, independently of provider_list.
    let sources = async {
        let AgentRuntime::Acp { backend } = &agent.runtime else { return None };
        client.acp_model_source_capabilities(backend).await.ok()
    };
    let (providers, tools, skills, sources) = tokio::join!(
        client.provider_list(project),
        interaction.tools_list(),
        skills_client.desktop_skills_get(project),
        sources,
    );
    let native = matches!(agent.runtime, AgentRuntime::Native);
    let mut references = Vec::new();
    let mut unavailable = Vec::new();

    match tools {
        Ok(tools) if native => references.extend(tools.into_iter().filter_map(|id| {
            let available = !config_tools::is_mcp_dynamic_tool_id(&id)
                && (agent.allowed_tools.contains(&id)
                    || profile.key == config_agent::SHIJU_BUTLER_AGENT_KEY
                        && agent.allowed_tools.is_empty());
            available.then(|| HandoffReference {
                kind: ReferenceKind::Tool,
                label: id.clone(),
                id,
                description: String::new(),
            })
        })),
        Ok(_) => {}
        Err(_) if native => unavailable.push(ReferenceKind::Tool),
        Err(_) => {}
    }
    match skills {
        Ok(skills) => references.extend(skills.into_iter().filter_map(|skill| {
            let in_scope = project.is_some() || matches!(skill.source.as_str(), "global" | "bundled");
            (skill.installed && skill.enabled && in_scope).then(|| HandoffReference {
                kind: ReferenceKind::Skill,
                id: skill.id,
                label: skill.title,
                description: skill.description,
            })
        })),
        Err(_) => unavailable.push(ReferenceKind::Skill),
    }
    if native && project.is_some() {
        match interaction
            .session_mcp_tools(&SessionMcpToolsQuery {
                directory: project.map(str::to_owned),
                session_id: None,
                agent: profile.key.clone(),
            })
            .await
        {
            Ok(tools) => references.extend(tools.into_iter().map(|tool| HandoffReference {
                kind: ReferenceKind::Mcp,
                id: tool.id,
                label: tool.display_name,
                description: tool.description,
            })),
            Err(_) => unavailable.push(ReferenceKind::Mcp),
        }
    } else if native {
        unavailable.push(ReferenceKind::Mcp);
    }
    references.sort_by(|a, b| (a.kind, &a.id).cmp(&(b.kind, &b.id)));
    references.dedup_by(|a, b| a.kind == b.kind && a.id == b.id);

    let model_agent = match &agent.runtime {
        AgentRuntime::Native => HandoffModelAgent::Native {
            default_model: match &agent.defaults.model {
                AgentDefault::Fixed(model) => Some(format!("{}/{}", model.provider, model.model)),
                AgentDefault::Inherit if agent.has_complete_model_binding() => {
                    Some(format!("{}/{}", agent.provider, agent.model))
                }
                AgentDefault::Inherit => providers.as_ref().ok().and_then(|catalog| catalog.default_model.clone()),
            },
        },
        AgentRuntime::Acp { backend } => {
            let sources =
                sources.map(|options| {
                    options
                        .model_source_capabilities
                        .into_iter()
                        .filter(|capability| {
                            !agent.force_model_selection
                                || !matches!(
                                    capability,
                                    AcpModelSourceCapability::Supported {
                                        source: AcpModelSource::CliLocal
                                    }
                                )
                        })
                        .collect()
                });
            HandoffModelAgent::Acp { backend: backend.clone(), sources }
        }
    };
    let models = providers.ok().map(|providers| {
        desktop_settings_providers::models::summarize_models(
            providers.all.into_iter().map(|provider| (provider.id.clone(), provider)).collect(),
        )
    });
    HandoffDirectory { references, unavailable, models, agent: model_agent }
}
