use super::{Error, ParsedAcpOptions, StreamEvent};
use crate::{config, provider::provider};
use agent_auth as auth;
use llm_runtime::acp::host::{DesktopContext, Host, HostFuture};
use serde_json::Value;
use std::{path::Path, sync::Arc};

pub(crate) struct RuntimeHost;
pub(super) fn desktop_context(context: &crate::tools::ToolUseContext) -> DesktopContext {
    DesktopContext {
        session: context.session().to_owned(),
        workspace: context.workspace_root(),
        full_access: context.full_access_enabled(),
    }
}
impl Host for RuntimeHost {
    type Skills = super::skill_mounts::MountedSkills;
    type TurnContext = Arc<crate::tools::ToolUseContext>;
    type Approval<'a> = super::approval::PromptApproval<'a>;
    fn tenant() -> vw_api_transport::TenantScope {
        crate::session::ui_store::current_tenant_scope()
    }
    fn tool_context() -> Option<Self::TurnContext> {
        crate::tools::current_tool_use_context()
    }
    fn desktop_context(context: &Self::TurnContext) -> Option<DesktopContext> {
        (context.channel() == Some("desktop")).then(|| desktop_context(context))
    }
    fn scoped_workspace_context(context: &Self::TurnContext) -> Option<DesktopContext> {
        (!context.session().is_empty()
            && context.workspace_root().is_some()
            && context.tenant_scope() == Self::tenant())
        .then(|| desktop_context(context))
    }
    fn gateway_native_context(context: &Self::TurnContext) -> Option<DesktopContext> {
        (context.channel() != Some("desktop")
            && !context.session().is_empty()
            && context.workspace_root().is_some()
            && context.tenant_scope() == Self::tenant())
        .then(|| desktop_context(context))
    }
    fn worktree_lease(cwd: &Path) -> anyhow::Result<Option<Arc<std::fs::File>>> {
        Ok(crate::worktree::registry::use_lease(cwd)?.map(Arc::new))
    }
    fn open_selection(
        session: &str,
        cwd: &str,
    ) -> anyhow::Result<llm_runtime::acp::lifecycle::Store> {
        super::lifecycle::Store::open(session, cwd)
    }
    fn fork_replay<'a>(
        session: &'a str,
        cwd: &'a str,
    ) -> HostFuture<'a, anyhow::Result<Option<llm_runtime::acp::fork_replay::ForkReplay>>> {
        Box::pin(super::fork_replay::load(session, cwd))
    }
    fn model_source(
        options: &Value,
    ) -> Result<vw_api_acp_model::acp_model_source::AcpModelSource, String> {
        super::super::prompt::acp_model_source(options)
    }
    fn config() -> HostFuture<'static, anyhow::Result<config::schema::Config>> {
        Box::pin(async { Ok(config::get_current().await?) })
    }
    fn project_id() -> Option<String> {
        crate::project::instance::project().map(|project| project.id)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn apply_workbench_child_environment(
        session: &str,
        cwd: &Path,
        env: &mut std::collections::HashMap<String, String>,
    ) {
        use crate::gateway::api::handlers::cli_workbench::{acp_child_context, cli_search_path};
        use std::ffi::OsStr;
        let Some(context) = Self::tool_context().filter(|context| context.session() == session)
        else {
            return;
        };
        let Some(connection) = context
            .message_id()
            .and_then(|message| acp_child_context(&Self::tenant(), session, message, cwd))
        else {
            return;
        };
        env.insert(vw_api_types::cli_workbench::CHILD_CONTEXT_ENV.into(), connection);
        let path_key = env
            .keys()
            .find(|key| *key == "PATH" || (cfg!(windows) && key.eq_ignore_ascii_case("PATH")));
        let path = path_key.and_then(|key| env.get(key)).map(OsStr::new);
        if let Some(path) = cli_search_path(path).and_then(|path| path.into_string().ok()) {
            env.insert(path_key.cloned().unwrap_or_else(|| "PATH".into()), path);
        }
    }
    #[cfg(target_os = "macos")]
    fn workbench_anchor(
        session: &str,
        cwd: &Path,
    ) -> anyhow::Result<Option<Option<llm_runtime::acp::recovery::WorkbenchAnchor>>> {
        let context = Self::tool_context().filter(|context| context.session() == session);
        crate::gateway::api::handlers::cli_workbench::acp_recovery_anchor(
            &Self::tenant(),
            session,
            cwd,
            context.as_ref().and_then(|context| context.message_id()),
        )
    }
    #[cfg(target_os = "macos")]
    fn record_workbench_peer(
        session: &str,
        anchor: llm_runtime::acp::recovery::WorkbenchAnchor,
        pid: u32,
    ) -> HostFuture<'static, anyhow::Result<()>> {
        let tenant = Self::tenant();
        let session = session.to_owned();
        let assistant = Self::tool_context()
            .filter(|context| context.session() == session)
            .and_then(|context| context.message_id().map(str::to_owned));
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                crate::gateway::api::handlers::cli_workbench::record_acp_recovery_peer(
                    &tenant,
                    &session,
                    assistant.as_deref(),
                    anchor,
                    pid,
                )
            })
            .await?
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn employee_acp_launch(session: &str) -> Option<llm_runtime::acp::host::EmployeeAcpLaunch> {
        super::super::employee_context::worker_launch(&Self::tenant(), session)
    }
    #[cfg(all(test, not(target_arch = "wasm32")))]
    fn employee_acp_executable() -> std::io::Result<std::path::PathBuf> {
        match super::super::employee_context::test_executable(&Self::tenant()) {
            Some(path) => Ok(path),
            None => std::env::current_exe(),
        }
    }
    fn bind_agent<'a>(
        session: &'a str,
        cfg: &'a mut config::schema::Config,
    ) -> HostFuture<'a, anyhow::Result<()>> {
        Box::pin(crate::session::agent_binding::apply_to_config(session, cfg))
    }
    fn agent_defaults<'a>(
        cfg: &'a config::schema::Config,
        options: &'a Value,
        agent: &'a str,
        cwd: &'a Path,
        parsed: &'a mut ParsedAcpOptions,
        messages: &'a Value,
    ) -> HostFuture<'a, Result<Value, Error>> {
        Box::pin(super::config::apply_agent_defaults(cfg, options, agent, cwd, parsed, messages))
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn mount_workflow_mcp<'a>(
        session: &'a str,
        options: &'a Value,
        parsed: &'a mut ParsedAcpOptions,
    ) -> HostFuture<'a, Result<Option<tokio_util::sync::DropGuard>, Error>> {
        Box::pin(super::workflow_mcp::mount(session, options, parsed))
    }
    fn prepare_skills(
        mounts: &[acp_types::SessionSkillMount],
        cwd: &Path,
        session: &str,
        cfg: &config::schema::Config,
    ) -> Result<Option<Self::Skills>, Error> {
        super::skill_mounts::prepare(mounts, cwd, session, &cfg.skills.security)
    }
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    fn prepare_reviewed_skills<'a>(
        mounts: &'a mut Vec<acp_types::SessionSkillMount>,
        cwd: &'a Path,
        session: &'a str,
        scoped_session: &'a str,
        cfg: &'a config::schema::Config,
    ) -> HostFuture<'a, Result<Option<Self::Skills>, Error>> {
        Box::pin(async move {
            super::skill_mounts::prepare_reviewed_revision(
                mounts,
                cwd,
                session,
                scoped_session,
                &cfg.skills.security,
            )
            .await
            .map_err(|error| {
                Error::Api(crate::session::message::AssistantError::Unknown {
                    message: format!("acp: {error}"),
                })
            })
        })
    }
    fn reject_expanded(agent: &str, messages: &Value) -> Result<(), Error> {
        super::skill_mounts::reject_expanded_invocations(agent, messages)
    }
    fn scanner(
        agent: &str,
        cfg: &mut config::schema::AcpAgentConfig,
        skills: Option<&Self::Skills>,
    ) -> Result<(), Error> {
        super::skill_mounts::configure_native_scanner(agent, cfg, skills)
    }
    fn supplier(agent: &str, skills: Option<&Self::Skills>) -> Result<(), Error> {
        super::skill_mounts::prepare_supplier(agent, skills)
    }
    fn validate_mounts(agent: &str, selected: bool) -> Result<(), Error> {
        super::skill_mounts::validate(agent, selected)
    }
    fn prepare_launch<'a>(
        agent: &'a str,
        cfg: &'a config::schema::AcpAgentConfig,
        model: &'a provider::Model,
        session: &'a str,
    ) -> HostFuture<'a, anyhow::Result<super::model_source::profile::AcpLaunchProfile>> {
        Box::pin(async move {
            super::model_source::prepare(agent, cfg, model, session, &Default::default()).await
        })
    }
    fn prepare_stdio_mcp_launch<'a>(
        agent: &'a str,
        config: &'a config::schema::AcpAgentConfig,
        model: &'a provider::Model,
        session: &'a str,
        cwd: &'a Path,
        servers: &'a [acp_types::AcpMcpServer],
    ) -> HostFuture<'a, anyhow::Result<super::model_source::profile::AcpLaunchProfile>> {
        Box::pin(super::model_source::prepare_stdio_mcp(
            agent, config, model, session, cwd, servers,
        ))
    }
    fn prepare_openclaw_mcp_launch<'a>(
        config: &'a config::schema::AcpAgentConfig,
        model: &'a provider::Model,
        session: &'a str,
        mcp: &'a serde_json::Map<String, Value>,
    ) -> HostFuture<'a, anyhow::Result<super::model_source::profile::AcpLaunchProfile>> {
        Box::pin(super::model_source::prepare("openclaw", config, model, session, mcp))
    }
    fn approval<'a>(
        slot: &'a parking_lot::Mutex<Option<acp_host_io::permissions::PermissionConfirmation>>,
        session: &str,
    ) -> Self::Approval<'a> {
        super::approval::PromptApproval::bind(slot, session)
    }
    fn observe_rpc(
        _direction: acp_types::AcpMessageDirection,
        _message: &acp_types::AcpJsonRpcMessage,
    ) {
        #[cfg(test)]
        super::model_source::acceptance_tests::observe_rpc(_direction, _message);
    }
    fn tool_input_preview(arguments: &str) -> String {
        crate::util::truncate_with_ellipsis(&crate::agent::loop_::scrub_credentials(arguments), 200)
    }
    fn record_usage(
        provider: &str,
        model: &str,
        session: &str,
        agent: &str,
        id: &str,
        usage: vw_api_usage::UsageTokens,
    ) {
        if let Some(mut request) =
            crate::usage_bridge::native::NativeRequest::begin(provider, model, Some(session))
        {
            request.native_identity(agent, id);
            request.complete(Some(usage));
        }
    }
}
pub(crate) async fn do_stream_request_acp(
    model: &provider::Model,
    info: &provider::Info,
    auth: Option<&auth::Info>,
    options: &Value,
    messages: &Value,
    session: &str,
    abort: Option<&tokio::sync::watch::Receiver<bool>>,
    on_event: &mut impl FnMut(StreamEvent),
) -> Result<(), Error> {
    llm_runtime::acp::request::do_stream_request_acp::<RuntimeHost>(
        model, info, auth, options, messages, session, abort, on_event,
    )
    .await
}
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) use llm_runtime::acp::request::validate_session_model;
#[cfg(test)]
#[path = "request_tests.rs"]
mod request_tests;

#[cfg(test)]
#[path = "mimo_gateway_access_tests.rs"]
mod mimo_gateway_access_tests;

#[cfg(test)]
#[path = "auggie_workspace_tests.rs"]
mod auggie_workspace_tests;
