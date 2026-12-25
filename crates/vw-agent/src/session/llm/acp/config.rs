use super::{Error, ParsedAcpOptions};
use crate::config;
#[cfg(test)]
use acp_types::PermissionMode;
pub(crate) use llm_runtime::acp::config::{
    build_acp_command_line, lookup_acp_command, normalize_acp_agent_config,
};
use serde_json::Value;

pub(super) async fn apply_agent_defaults(
    cfg: &config::schema::Config,
    options: &Value,
    backend: &str,
    cwd: &std::path::Path,
    parsed: &mut ParsedAcpOptions,
    messages: &Value,
) -> Result<Value, Error> {
    session_engine::acp_defaults::apply_agent_defaults::<DefaultsHost, _>(
        cfg, options, backend, cwd, parsed, messages,
    )
    .await
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(crate) async fn preflight_linux_reviewed_mcp(
    backend: &str,
    session: &str,
    options: &Value,
    gateway_project: Option<&str>,
) -> anyhow::Result<()> {
    use crate::agent_apps::mcp::acp_mount::{
        preflight_reviewed_linux_stdio, verify_reviewed_gateway_session,
    };
    use llm_runtime::acp::{host::DesktopContext, session::desktop_workspace};
    use std::path::{Path, PathBuf};
    use vw_api_acp_model::acp_model_source::AcpModelSource;

    let source = llm_runtime::prompt::acp_model_source(options).map_err(anyhow::Error::msg)?;
    if source != AcpModelSource::SessionModel {
        return Ok(());
    }
    let name = match backend {
        "auggie" => "Auggie",
        "aionrs" => "AionRS",
        "sigit" => "siGit",
        _ => anyhow::bail!("Unsupported Linux ACP review preflight"),
    };
    anyhow::ensure!(
        options.get("agent").and_then(Value::as_str).is_some_and(|key| !key.trim().is_empty()),
        "{name} Linux requires a bound agent profile"
    );
    let tenant = crate::session::ui_store::current_tenant_scope();
    let context = crate::tools::current_tool_use_context();
    anyhow::ensure!(
        context.as_ref().map_or(gateway_project.is_some(), |context| {
            context.session() == session && context.tenant_scope() == tenant
        }),
        "{name} Linux requires an authenticated workspace turn"
    );
    let project = crate::project::instance::project()
        .ok_or_else(|| anyhow::anyhow!("{name} Linux requires a current project"))?;
    anyhow::ensure!(
        gateway_project.is_none_or(|expected| expected == project.id.as_str()),
        "{name} Linux ACP project does not match the admitted session"
    );
    let directory = crate::project::instance::directory();
    let requested_cwd = options
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|cwd| !cwd.trim().is_empty())
        .map(Path::new);
    let (cwd, workspace) = desktop_workspace(
        &DesktopContext {
            session: session.to_owned(),
            workspace: Some(PathBuf::from(directory)),
            full_access: false,
        },
        session,
        requested_cwd,
    )
    .map_err(|error| anyhow::anyhow!("{error}"))?;
    anyhow::ensure!(
        context.as_ref().and_then(|context| context.workspace_root()).is_none_or(|root| root
            .canonicalize()
            .ok()
            .as_ref()
            == Some(&workspace)),
        "{name} Linux ACP cwd does not match the authenticated workspace"
    );
    let mut cfg = config::get_current().await?;
    crate::session::agent_binding::apply_to_config(session, &mut cfg).await?;
    let mut parsed = ParsedAcpOptions::default();
    apply_agent_defaults(&cfg, options, backend, &cwd, &mut parsed, &serde_json::json!([]))
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    if backend == "sigit" {
        llm_runtime::acp::skill_mounts::validate(backend, !parsed.skill_mounts.is_empty())
            .map_err(|error| anyhow::anyhow!("{error}"))?;
    }
    let owner = vw_api_transport::ProjectScope::new(tenant, project.id.as_str().into())?;
    if matches!(backend, "aionrs" | "sigit") && parsed.mcp_servers.is_empty() {
        if gateway_project.is_some() {
            verify_reviewed_gateway_session(&owner, session, &cwd)?;
        }
        return Ok(());
    }
    anyhow::ensure!(
        backend != "sigit" || llm_runtime::acp::skill_mounts::sigit_linux_gateway_mcp(),
        "siGit Linux MCP requires the reviewed Unix MCP candidate"
    );
    preflight_reviewed_linux_stdio(
        owner,
        session,
        &cwd,
        &parsed.mcp_servers,
        gateway_project.is_some(),
    )
    .await
}

struct DefaultsHost;
impl session_engine::acp_defaults::DefaultsHost for DefaultsHost {
    fn skills(cwd: &std::path::Path, cfg: &config::schema::Config) -> Vec<crate::skills::Skill> {
        crate::skills::load_skills_with_config(cwd, cfg)
    }
    async fn mcp(cwd: &std::path::Path) -> anyhow::Result<acp_config::ResolvedAcpxConfig> {
        crate::tools::mcp_common::load_resolved_acp_config_from(cwd).await
    }
    async fn permission_ceiling(key: &str) -> Result<permission_runtime::next::Ruleset, String> {
        crate::agent::native_permission_ceiling(key).await
    }
    async fn preferences() -> anyhow::Result<Value> {
        let tenant = crate::session::ui_store::current_tenant_scope();
        Ok(tokio::task::spawn_blocking(move || {
            crate::session::ui_config::load_app_config_result(&tenant)
        })
        .await??)
    }
}
#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;

pub(crate) fn parse_acp_options(
    options: &Value,
    agent: &str,
    config: &config::schema::AcpAgentConfig,
) -> Result<ParsedAcpOptions, Error> {
    llm_runtime::acp::config::parse_acp_options(options, agent, config)
}
