//! Trusted ACP defaults, capability restrictions and automatic skill admission.
use agent_config as config;
use serde_json::Value;
use acp_types::PermissionMode;
use llm_runtime::Error;

pub trait DefaultsHost {
    fn skills(cwd: &std::path::Path, cfg: &config::schema::Config) -> Vec<agent_skills::Skill>;
    fn mcp(cwd: &std::path::Path) -> impl std::future::Future<Output = anyhow::Result<acp_config::ResolvedAcpxConfig>> + Send;
    fn permission_ceiling(key: &str) -> impl std::future::Future<Output = Result<permission_runtime::next::Ruleset, String>> + Send;
    fn preferences() -> impl std::future::Future<Output = anyhow::Result<Value>> + Send;
}

/// Resolve trusted agent defaults at the gateway; raw request options never supply MCP credentials.
pub async fn apply_agent_defaults<H: DefaultsHost, S>(
    cfg: &config::schema::Config,
    options: &Value,
    backend: &str,
    cwd: &std::path::Path,
    parsed: &mut llm_runtime::acp::options::ParsedAcpOptions<S>,
    messages: &Value,
) -> Result<Value, Error> {
    use agent_defaults::{DefaultSelection, DefaultsContext, resolve};
    use config_agent_profile::{AgentDefault, AgentRuntime};
    let Some(key) = options.get("agent").and_then(Value::as_str) else {
        return Ok(messages.clone());
    };
    let catalog = agent_config::catalog::merged_agent_catalog(&cfg.agents);
    let agent = catalog.get(key).ok_or_else(|| acp_option_error("unknown agent"))?;
    match &agent.runtime {
        AgentRuntime::Acp { backend: selected } if selected == backend => {}
        _ => return Err(acp_option_error("agent runtime does not match selected ACP backend")),
    }
    let skills = H::skills(cwd, cfg);
    let mcp = H::mcp(cwd)
        .await
        .map_err(to_api_error)?;
    let ceiling =
        H::permission_ceiling(key).await.map_err(to_api_error)?;
    let context = DefaultsContext {
        skills: skills.iter().map(|skill| (skill.invocation_name().to_string(), true)).collect(),
        mcp: mcp
            .mcp_servers
            .iter()
            .map(|server| {
                (
                    mcp_client::server_name(server).to_string(),
                    mcp_client::management_for_server(&mcp, server).enabled,
                )
            })
            .collect(),
        permission_ceiling: ceiling,
    };
    let effective = resolve(
        agent,
        &DefaultSelection::default(),
        &DefaultSelection {
            skills: Some(agent.allowed_skills.clone()),
            mcp: Some(
                context
                    .mcp
                    .iter()
                    .filter(|(_, enabled)| **enabled)
                    .map(|(id, _)| id.clone())
                    .collect(),
            ),
            ..Default::default()
        },
        &context,
    )
    .map_err(to_api_error)?;
    parsed.full_access = match options.get("full_access") {
        Some(value) => {
            value.as_bool().ok_or_else(|| acp_option_error("full_access must be a boolean"))?
        }
        None => agent.defaults.full_access,
    };
    // ACP has no portable per-tool/path permission policy. Only an unconditional deny
    // can be represented without weakening the host policy; reject other fixed policies.
    if let AgentDefault::Fixed(permission) = &agent.defaults.permission {
        if permission != &serde_json::json!({"*":"deny"}) {
            return Err(acp_option_error(
                "ACP does not support this fixed permission policy; only unconditional deny is supported",
            ));
        }
        parsed.permission_mode = Some(PermissionMode::DenyAll);
        parsed.full_access = false;
    }
    // Host tool defaults also include local-only controls (question/doom-loop).
    // Check configured live denials separately: an external ACP process cannot
    // represent selective per-tool/path rules without weakening those boundaries.
    let preferences = H::preferences().await.map_err(to_api_error)?;
    use permission_runtime::next::{self, Action};
    // The main profile's tool allowlist governs delegation. Interactive main
    // sessions use the configured permission policy with either runtime.
    let profile_rules = if key == "main" {
        Vec::new()
    } else {
        next::from_config(&agent.permission)
    };
    let live_rules = next::merge(&[
        profile_rules,
        next::from_config(preferences.get("permission").unwrap_or(&Value::Null)),
    ]);
    if live_rules.iter().any(|rule| rule.action == Action::Deny) {
        if live_rules.last().is_some_and(|rule| {
            rule.permission == "*" && rule.pattern == "*" && rule.action == Action::Deny
        }) {
            parsed.permission_mode = Some(PermissionMode::DenyAll);
            parsed.full_access = false;
        } else {
            return Err(acp_option_error("ACP cannot enforce selective host permission denials"));
        }
    }
    if options.get("goal_evaluation").and_then(Value::as_bool) == Some(true)
        && options.get("disable_tools").and_then(Value::as_bool) == Some(true)
    {
        parsed.full_access = false;
        parsed.mcp_servers.clear();
        parsed.skill_mounts.clear();
        parsed.skill_view = None;
        return Ok(messages.clone());
    }
    if parsed.permission_mode == Some(PermissionMode::DenyAll) && !effective.skills.is_empty() {
        return Err(acp_option_error("default skill is denied by permission policy"));
    }
    if matches!(backend, "dimcode" | "dirac" | "antigravity")
        && mcp.mcp_servers.iter().any(|server| {
            if !effective.mcp.iter().any(|id| id == mcp_client::server_name(server)) {
                return false;
            }
            let policy = mcp_client::management_for_server(&mcp, server);
            !policy.allowed_tools.is_empty() || !policy.denied_tools.is_empty()
        })
    {
        let message = match backend {
            "dirac" => "Dirac cannot enforce host MCP tool filters",
            "antigravity" => "Antigravity cannot enforce host MCP tool filters",
            _ => "DimCode cannot enforce host MCP tool filters",
        };
        return Err(acp_option_error(message));
    }
    parsed.mcp_servers = mcp
        .mcp_servers
        .iter()
        .filter(|server| {
            effective.mcp.iter().any(|id| id == mcp_client::server_name(server))
        })
        .map(|server| {
            let mut selected = server.clone();
            if backend == "glm-acp-agent" {
                let policy = mcp_client::management_for_server(&mcp, server);
                if !policy.allowed_tools.is_empty() || !policy.denied_tools.is_empty() {
                    let meta = match &mut selected {
                        acp_types::AcpMcpServer::Stdio(server) => Some(&mut server.meta),
                        acp_types::AcpMcpServer::Http(server) => Some(&mut server.meta),
                        acp_types::AcpMcpServer::Sse(server) => Some(&mut server.meta),
                        _ => None,
                    };
                    if let Some(meta) = meta {
                        meta.get_or_insert_with(Default::default).insert(
                            "shiju.glm.toolPolicy".into(),
                            serde_json::json!({"allow": policy.allowed_tools, "deny": policy.denied_tools}),
                        );
                    }
                }
            }
            let policy_key = match backend {
                "aionrs" => Some("shiju.aionrs.toolPolicy"),
                "corust-agent" => Some("shiju.corust.toolPolicy"),
                "cortex-code" => Some("shiju.cortex.toolPolicy"),
                "grok" => Some("shiju.grok.toolPolicy"),
                "deepagents" => Some("shiju.deepagents.toolPolicy"),
                "harn" => Some("shiju.harn.toolPolicy"),
                "mimo-code" => Some("shiju.mimo.toolPolicy"),
                "vtcode" => Some("shiju.vtcode.toolPolicy"),
                "iflow" if cfg!(target_os = "linux") => Some("shiju.iflow.toolPolicy"),
                "autohand" => Some("shiju.autohand.toolPolicy"),
                "auggie" => Some("shiju.auggie.toolPolicy"),
                "hermes" => Some("shiju.hermes.toolPolicy"),
                "droid" => Some("shiju.droid.toolPolicy"),
                "junie" => Some("shiju.junie.toolPolicy"),
                "nova" => Some("shiju.nova.toolPolicy"),
                "pi" => Some("shiju.pi.toolPolicy"),
                "sigit" if cfg!(target_os = "linux") => Some("shiju.sigit.toolPolicy"),
                "kilocode" | "omp" | "opencode" | "openclaw" => Some("shiju.omp.toolPolicy"),
                "poolside" => Some("shiju.poolside.toolPolicy"),
                "stakpak" => Some("shiju.stakpak.toolPolicy"),
                _ => None,
            };
            if let (Some(key), acp_types::AcpMcpServer::Stdio(stdio)) = (policy_key, &mut selected) {
                let policy = mcp_client::management_for_server(&mcp, server);
                // The reviewed adapter enforces the host's resolved tool policy.
                stdio.meta.get_or_insert_with(Default::default).insert(
                    key.into(),
                    serde_json::json!({"allow": policy.allowed_tools, "deny": policy.denied_tools}),
                );
            }
            selected
        })
        .collect();
    let mut messages = messages
        .as_array()
        .cloned()
        .ok_or_else(|| acp_option_error("ACP messages must be an array"))?;
    let mut append_system = |content: String| {
        if !messages
            .iter()
            .any(|message| message["role"] == "system" && message["content"] == content)
        {
            messages.push(serde_json::json!({"role":"system","content":content}));
        }
    };
    if let Some(rule) = effective.system_prompt.as_ref().filter(|rule| !rule.trim().is_empty()) {
        append_system(rule.clone());
    }
    parsed.skill_mounts.clear();
    for id in &effective.skills {
        if effective.permission_action("skill", id) == permission_runtime::next::Action::Deny {
            return Err(acp_option_error("default skill is denied by permission policy"));
        }
        let skill = skills
            .iter()
            .find(|skill| skill.invocation_name() == *id)
            .ok_or_else(|| acp_option_error("default skill is unavailable"))?;
        let source = skill
            .location
            .as_ref()
            .ok_or_else(|| acp_option_error("default skill has no local source"))?;
        let record = agent_skills::invoked::InvokedSkillRecord::new(id, source, None)
            .map_err(to_api_error)?;
        if !record.is_authorized_by(skill) {
            return Err(acp_option_error(
                "default skill is not authorized for automatic invocation",
            ));
        }
        let replay = record.replay().map_err(to_api_error)?;
        if !replay.allowed_tools.is_empty() || replay.model.is_some() || replay.effort.is_some() {
            return Err(acp_option_error(
                "ACP default skill requires unsupported invocation options",
            ));
        }
        let directory = std::path::Path::new(source)
            .parent()
            .ok_or_else(|| acp_option_error("default skill has no directory"))?;
        parsed.skill_mounts.push(acp_types::SessionSkillMount {
            name: id.clone(),
            path: directory.to_string_lossy().into_owned(),
        });
    }
    Ok(Value::Array(messages))
}

fn acp_option_error(message: impl Into<String>) -> Error {
    Error::Api(message_types::AssistantError::Unknown { message: format!("acp option error: {}", message.into()) })
}
fn to_api_error(error: impl std::fmt::Display) -> Error {
    Error::Api(message_types::AssistantError::Unknown { message: format!("acp: {error}") })
}
