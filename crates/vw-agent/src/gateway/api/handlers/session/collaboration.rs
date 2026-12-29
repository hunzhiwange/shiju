pub(crate) mod executor;

use super::stream::Host;
use crate::gateway::{ApiError, AppState};
use axum::{
    Extension, Json, Router,
    extract::Query,
    http::HeaderMap,
    routing::{MethodRouter, get},
};
use gateway_session::{collaboration::catalog, stream_host::StreamHost};
use vw_api_session::{
    CollaborationAction as Action, CollaborationAgent, CollaborationCatalog,
    CollaborationError as Error, CollaborationMode as Mode,
};
use vw_api_transport::TenantScope;

#[derive(Default, Clone)]
pub(crate) struct Registered {
    modes: Vec<Mode>,
    actions: Vec<Action>,
}

impl Registered {
    pub(crate) fn require(&self, mode: Mode) -> Result<(), Error> {
        if self.modes.contains(&mode) { Ok(()) } else { Err(Error::InsufficientCapability) }
    }
}

// Only routes mounted here may advertise collaboration capabilities. The catalog
// itself grants neither dispatch nor run control.
struct Endpoint {
    path: &'static str,
    handler: MethodRouter<AppState>,
    modes: &'static [Mode],
    actions: &'static [Action],
}

pub(super) fn router() -> Router<AppState> {
    let (router, mut registered) = routes([]);
    registered.actions.extend([Action::ViewDetails, Action::Stop]);
    router
        .merge(super::collaboration_history::router())
        .route("/chat/collaboration/agents", get(agents))
        .layer(Extension(registered))
}

fn routes(endpoints: impl IntoIterator<Item = Endpoint>) -> (Router<AppState>, Registered) {
    let mut router = Router::new();
    let mut registered = Registered::default();
    for endpoint in endpoints {
        router = router.route(endpoint.path, endpoint.handler);
        registered.modes.extend_from_slice(endpoint.modes);
        registered.actions.extend_from_slice(endpoint.actions);
    }
    (router, registered)
}

#[derive(Clone, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogQuery {
    pub directory: Option<String>,
    pub session_id: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub disable_tools: bool,
    #[serde(default, deserialize_with = "tool_selection")]
    pub allowed_tools: Option<Vec<String>>,
}

// The query uses comma-separated tool IDs. An explicitly empty selection
// must stay distinct from an omitted selection.
fn tool_selection<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    use serde::Deserialize;
    let ids = String::deserialize(d)?;
    Ok(Some(ids.split(',').map(str::trim).filter(|id| !id.is_empty()).map(str::to_owned).collect()))
}

fn fail(error: Error) -> ApiError {
    let code = serde_json::to_value(error).expect("wire error");
    let message = code.as_str().expect("wire code");
    match error {
        Error::Denied => ApiError::not_found(message),
        Error::ModelConflict | Error::Conflict => ApiError::conflict(message),
        _ => ApiError::bad_request(message),
    }
}

pub(super) fn directory(
    query: &CatalogQuery,
    headers: &HeaderMap,
    bound: Option<&str>,
) -> Result<String, ApiError> {
    let mut selected = bound;
    for value in query
        .directory
        .iter()
        .map(String::as_str)
        .chain(headers.get_all("x-directory").iter().map(|v| v.to_str().unwrap_or_default()))
    {
        if value.trim().is_empty() || selected.is_some_and(|dir| dir != value) {
            return Err(fail(Error::Denied));
        }
        selected = Some(value);
    }
    selected
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| fail(Error::MissingProject))
}

fn denied(rules: &permission_types::Ruleset, key: &str) -> bool {
    permission_runtime::next::evaluate("AgentTool", key, std::slice::from_ref(rules)).action
        == permission_types::Action::Deny
}

fn tool_visible(spec: &crate::tools::ToolSpec, tools: Option<Vec<String>>, disabled: bool) -> bool {
    if disabled || tools.as_ref().is_some_and(Vec::is_empty) {
        return false;
    }

    let options = serde_json::json!({"allowed_tools":tools});
    session_engine::helpers::allowed_tool_ids_for_request_from_specs(
        std::slice::from_ref(spec),
        &options,
    )
    .contains("AgentTool")
}

async fn agents(
    Extension(tenant): Extension<TenantScope>,
    Extension(registered): Extension<Registered>,
    headers: HeaderMap,
    Query(query): Query<CatalogQuery>,
) -> Result<Json<CollaborationCatalog>, ApiError> {
    let agents = resolve(tenant, &headers, query, None).await?;
    let modes = if agents.iter().any(|a| a.unavailable_reason.is_none()) {
        registered.modes
    } else {
        vec![]
    };
    Ok(Json(CollaborationCatalog { agents, modes, actions: registered.actions }))
}

/// Called immediately before each controlled turn. A prior catalog response is
/// never accepted as evidence of project membership or role availability.
pub(crate) async fn recheck(
    tenant: TenantScope,
    query: CatalogQuery,
    key: &str,
    expected_model: Option<&str>,
) -> Result<CollaborationAgent, ApiError> {
    if query.session_id.is_none() || query.directory.is_none() {
        return Err(fail(Error::MissingContext));
    }
    let target = (key.to_owned(), expected_model.map(str::to_owned));
    let mut rows = resolve(tenant, &HeaderMap::new(), query, Some(target)).await?;
    let row = rows.pop().ok_or_else(|| fail(Error::Denied))?;
    if let Some(error) = row.unavailable_reason {
        return Err(fail(error));
    }
    Ok(row)
}

async fn resolve(
    tenant: TenantScope,
    headers: &HeaderMap,
    query: CatalogQuery,
    target: Option<(String, Option<String>)>,
) -> Result<Vec<CollaborationAgent>, ApiError> {
    resolve_authority(tenant, headers, query, target).await.map(|(rows, _)| rows)
}

// Only produced for a specific target, in the same project and config snapshot
// as the catalog decision. Never serialized or accepted from the client.
struct Grant {
    project_id: String,
    parent: String,
    role: config_agent::DelegateAgentConfig,
    parent_model: String,
    tools: Option<Vec<String>>,
    rules: Vec<permission_types::Ruleset>,
    parallel: usize,
}

async fn resolve_authority(
    tenant: TenantScope,
    headers: &HeaderMap,
    query: CatalogQuery,
    target: Option<(String, Option<String>)>,
) -> Result<(Vec<CollaborationAgent>, Option<Grant>), ApiError> {
    let bound = match query.session_id.as_deref() {
        Some(id) => Some(
            crate::session::ui_store::with_tenant_scope(
                tenant.clone(),
                crate::session::session::get_any(id),
            )
            .await
            .map_err(|_| fail(Error::Denied))?,
        ),
        None => None,
    };
    let dir = directory(&query, headers, bound.as_ref().map(|info| info.directory.as_str()))?;
    let project = crate::project::accessible_projects(&tenant)
        .await
        .map_err(|_| fail(Error::Denied))?
        .into_iter()
        .find(|p| p.worktree == dir || p.sandboxes.contains(&dir))
        .ok_or_else(|| fail(Error::Denied))?;
    if !std::path::Path::new(&dir).is_dir()
        || bound.as_ref().is_some_and(|info| info.project_id != project.id)
    {
        return Err(fail(Error::Denied));
    }
    // Use the authenticated project directly. Instance discovery can register
    // unknown directories and cache a context belonging to the default tenant.
    let context = crate::project::instance::Context {
        directory: dir.clone(),
        worktree: project.worktree.clone(),
        project: project.clone(),
    };
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        crate::project::instance::provide_context(context, async move {
            let mut permissions = vec![];
            let binding = if let Some(id) = query.session_id.as_deref() {
                let info =
                    session_store::ui_store::load_agent_session_strict(&tenant, &project.id, id)
                        .map_err(|_| fail(Error::Denied))?
                        .filter(|info| {
                            info.id == id
                                && info.project_id == project.id
                                && info.directory == dir
                                && info.time.archived.is_none()
                                && !info.is_agent_tool()
                        })
                        .ok_or_else(|| fail(Error::Denied))?;
                permissions = info.permission.unwrap_or_default();
                crate::session::agent_binding::load_scoped(&project.id, id)
                    .await
                    .map_err(|_| fail(Error::Denied))?
            } else {
                None
            };
            let mut config = Host::config().await.map_err(|_| fail(Error::Denied))?;
            let parent = binding
                .as_ref()
                .map(|b| b.agent.as_str())
                .or(query.agent.as_deref())
                .unwrap_or("main");
            let mut definition = config_agent::merged_agent_configs(&config.agents)
                .remove(parent)
                .filter(|a| a.enabled)
                .ok_or_else(|| fail(Error::Denied))?;
            if let Some(binding) = &binding {
                binding
                    .validate_selection(query.agent.as_deref(), None)
                    .map_err(|_| fail(Error::Conflict))?;
                binding.apply(&mut definition);
                config.agents.insert(parent.into(), definition.clone());
            }
            let rules = permission_runtime::next::from_config(&definition.permission);
            let fixed_rules = match &definition.defaults.permission {
                config_agent_profile::AgentDefault::Fixed(value) => {
                    permission_runtime::next::from_config(value)
                }
                _ => vec![],
            };
            let policy = catalog::parent_policy::<Host>(
                &config,
                parent,
                definition.clone(),
                query.model,
                query.allowed_tools,
            )
            .await
            .map_err(fail)?;
            let model = match policy.model {
                Some(model) => model,
                None => {
                    let m = agent_provider::provider::default_model()
                        .await
                        .map_err(|_| fail(Error::MissingModel))?;
                    format!("{}/{}", m.provider_id, m.model_id)
                }
            };
            if !catalog::available_model(&model).await {
                return Err(fail(Error::MissingModel));
            }
            use crate::tools::{AgentTool, Tool};
            let candidates = catalog::candidates(&config);
            let tool = AgentTool::new(
                candidates.clone().into_iter().collect(),
                query.session_id.clone(),
                dir.clone().into(),
            );
            if !tool_visible(&tool.spec(), policy.allowed_tools.clone(), query.disable_tools) {
                return Err(fail(Error::Denied));
            }
            let mut grant = None;
            let mut rows = vec![];
            for (key, agent) in candidates {
                if target.as_ref().is_some_and(|(selected, _)| selected != &key)
                    || denied(&rules, &key)
                    || denied(&permissions, &key)
                    || denied(&fixed_rules, &key)
                {
                    continue;
                }
                let mut row = catalog::describe(
                    key,
                    &agent,
                    Some(&model),
                    target.as_ref().and_then(|(_, m)| m.as_deref()),
                )
                .map_err(fail)?;
                if let Some(child) = row.effective_model.as_deref() {
                    if child != model && !catalog::available_model(child).await {
                        row.unavailable_reason = Some(Error::MissingModel)
                    } else if Host::native_agent_defaults(
                        &config,
                        &row.key,
                        Some(child),
                        std::path::Path::new(&dir),
                    )
                    .await
                    .is_err()
                    {
                        row.unavailable_reason = Some(Error::Denied)
                    }
                }
                if target.is_some() && row.unavailable_reason.is_none() {
                    let mut tools = policy.allowed_tools.clone();
                    if !definition.allowed_tools.is_empty() {
                        let mut configured = definition.allowed_tools.clone();
                        if let Some(selected) = &tools {
                            configured.retain(|id| selected.contains(id));
                        }
                        tools = Some(configured);
                    }
                    let ceiling = crate::agent::native_permission_ceiling(parent)
                        .await
                        .map_err(|_| fail(Error::Denied))?;
                    if denied(&ceiling, &row.key)
                        || !tool_visible(&tool.spec(), tools.clone(), false)
                    {
                        return Err(fail(Error::Denied));
                    }
                    grant = Some(Grant {
                        project_id: project.id.clone(),
                        parent: parent.to_owned(),
                        role: agent,
                        parent_model: model.clone(),
                        tools,
                        rules: vec![
                            rules.clone(),
                            fixed_rules.clone(),
                            permissions.clone(),
                            ceiling,
                        ],
                        parallel: definition.max_parallel_subagents,
                    });
                }
                rows.push(row);
            }
            Ok((rows, grant))
        }),
    )
    .await
}

#[cfg(test)]
#[path = "collaboration_tests.rs"]
mod tests;
