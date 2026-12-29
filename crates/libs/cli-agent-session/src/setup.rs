use vw_agent::approval::ApprovalManager;
use vw_agent::config::Config;
use vw_agent::observability::{self, Observer, ObserverEvent};
use model_types::Provider;
use vw_agent::runtime;
use vw_agent::security::SecurityPolicy;
use anyhow::Result;
use std::sync::Arc;

use vw_agent::agent::loop_::instructions::{
    build_shell_policy_instructions, build_tool_instructions,
};

pub(crate) struct CliSetup {
    pub(crate) observer: Arc<dyn Observer>,


    pub(crate) provider: Box<dyn Provider>,

    pub(crate) tools_registry: Vec<Box<dyn vw_agent::tools::Tool>>,

    pub(crate) provider_name: String,

    pub(crate) model_name: String,

    pub(crate) system_prompt: String,

    pub(crate) _approval_manager: Option<ApprovalManager>,

    pub(crate) channel_name: &'static str,
}

pub(super) fn resolve_setup_name(
    override_value: Option<&str>,
    configured_value: Option<&str>,
    fallback: &str,
) -> String {
    override_value.or(configured_value).unwrap_or(fallback).to_string()
}

pub(super) fn build_tool_descriptions(
    browser_enabled: bool,
    has_agent_tool: bool,
    has_session_tool: bool,
) -> Vec<(&'static str, &'static str)> {
    let mut tool_descs = vec![
        (
            "shell",
            "Run permitted searches, diagnostics, builds, and tests. Follow command approval requirements.",
        ),
        (
            "file_read",
            "Read file contents. Use when: inspecting project files, configs, logs. Don't use when: a targeted search is enough.",
        ),
        ("apply_patch", "Make focused changes to project files."),
        ("tool_search", "Find deferred tools by name or keyword before using them."),
        (
            "cron_add",
            "Create a Shell or Agent scheduled task with a calendar, anchored biweekly, one-time, or fixed interval rule, with optional delivery.",
        ),
        ("cron_list", "List scheduled tasks with their settings, status, and job IDs."),
        ("cron_preview", "Preview up to five upcoming run times for a proposed schedule and execution window."),
        ("cron_remove", "Remove a cron job by job_id."),
        (
            "cron_update",
            "Update or pause a scheduled task by ID, including its schedule, execution window, models, and delivery.",
        ),
        ("cron_run", "Run a scheduled task within its execution window and record the result."),
        ("cron_runs", "Show recent task runs, workspace history including active runs, or retained output for a run ID."),
    ];

    if browser_enabled {
        tool_descs.push((
            "browser_open",
            "Open approved HTTPS URLs in system browser (allowlist-only, no scraping)",
        ));
    }

    tool_descs.push((
        "schedule",
        "Manage scheduled tasks (create/list/get/cancel/pause/resume). Supports recurring cron and one-shot delays.",
    ));
    if has_agent_tool {
        tool_descs.push((
            "AgentTool",
            "Delegate complex work to persistent sub-agents; skip only genuinely simple single-step tasks. Use launch (or spawn) to start independent work in the background and in parallel, run when the result is an immediate dependency, status to inspect tasks, wait for event-driven any/all completion with a bounded timeout, and stop to cancel owned tasks. Continue useful parent work after launch, then verify and synthesize required results before answering.",
        ));
    }
    if has_session_tool {
        tool_descs.push((
            "SessionTool",
            "Create and coordinate user-visible independent tasks. After create, record the session ID and use bounded wait/status/read, sending follow-ups only when necessary; do not take over the task locally or confuse it with hidden AgentTool subtasks or plan-run work.",
        ));
    }

    tool_descs
}

pub(super) fn setup_channel_name(interactive: bool) -> &'static str {
    if interactive { "cli" } else { "daemon" }
}

pub(crate) fn setup_cli(
    config: &Config,
    interactive: bool,
    provider_override: Option<&str>,
    model_override: Option<&str>,
) -> Result<CliSetup> {

    let base_observer = observability::create_observer(&config.observability);
    let observer: Arc<dyn Observer> = Arc::from(base_observer);

    let runtime: Arc<dyn runtime_types::RuntimeAdapter> =
        runtime::create_runtime(&config.security.sandbox);

    let security = Arc::new(SecurityPolicy::from_configs(
        &config.autonomy,
        &config.security,
        &config.workspace_dir,
    ));


    let tools_registry = vw_agent::tools::all_tools_with_runtime(
        Arc::new(config.clone()),
        &security,
        runtime,
        &config.browser,
        &config.http_request,
        &config.web_fetch,
        &config.workspace_dir,
        &config.agents,
        config.api_key.as_deref(),
        config,
        Some("cli"),
    );

    let provider_name = resolve_setup_name(
        provider_override,
        config.default_provider.as_deref(),
        "zhipuai-coding-plan",
    );

    let model_name = resolve_setup_name(
        model_override,
        config.default_model.as_deref(),
        "zhipuai-coding-plan/glm-4.7",
    );

    let provider_runtime_options = vw_agent::providers::ProviderRuntimeOptions {
        configured_provider_ids: config.providers.keys().cloned().collect(),
        auth_profile_override: None,
        provider_api_url: config.api_url.clone(),
        vibewindow_dir: config.config_path.parent().map(std::path::PathBuf::from),
        secrets_encrypt: config.secrets.encrypt,
        reasoning_level: config.effective_provider_reasoning_level(),
        custom_provider_api_mode: config.provider_api.map(|mode| mode.as_compatible_mode()),
        max_tokens_override: None,
        model_support_vision: config.model_support_vision,
    };

    let provider: Box<dyn Provider> = if interactive {
        Box::new(vw_agent::providers::session_llm::SessionLlmProvider::with_options(
            &provider_runtime_options,
        ))
    } else {
        vw_agent::providers::create_provider_with_url_and_options(
            &provider_name,
            config.api_key.as_deref(),
            config.api_url.as_deref(),
            &provider_runtime_options,
        )?
    };

    observer.record_event(&ObserverEvent::AgentStart {
        provider: provider_name.to_string(),
        model: model_name.to_string(),
    });

    let skills = vw_agent::skills::load_skills_with_config(&config.workspace_dir, config);

    let has_agent_tool = tools_registry.iter().any(|tool| tool.name() == "AgentTool");
    let has_session_tool = tools_registry.iter().any(|tool| tool.name() == "SessionTool");
    let tool_descs =
        build_tool_descriptions(config.browser.enabled, has_agent_tool, has_session_tool);

    let native_tools = provider.supports_native_tools();
    let timezone = vw_agent::util::locale::parse_timezone(&config.app_ui.system_settings.timezone)?;

    let mut system_prompt = vw_agent::channels::build_system_prompt_with_mode(
        &config.workspace_dir,
        &model_name,
        &tool_descs,
        &skills,
        native_tools,
        config.skills.prompt_injection_mode,
        timezone,
    );

    if !native_tools {
        system_prompt.push_str(&build_tool_instructions(&tools_registry));
    }

    system_prompt.push_str(&build_shell_policy_instructions(&config.autonomy));

    let approval_manager =
        if interactive { Some(ApprovalManager::from_config(&config.autonomy)) } else { None };

    let channel_name = setup_channel_name(interactive);

    Ok(CliSetup {
        observer,
        provider,
        tools_registry,
        provider_name,
        model_name,
        system_prompt,
        _approval_manager: approval_manager,
        channel_name,
    })
}

pub(crate) fn setup_gateway_runtime(
    config: &Config,
) -> std::result::Result<cli_gateway_transport::gateway::GatewayUiRuntime, String> {
    use cli_gateway_transport::gateway::{
        GatewayClientBootstrapConfig, GatewaySessionSeed, GatewayUiRuntime,
    };

    let endpoint = GatewayClientBootstrapConfig::load(&config.config_path).endpoint();
    let request_root = std::env::current_dir().unwrap_or_else(|_| config.workspace_dir.clone());
    GatewayUiRuntime::from_endpoint(endpoint, GatewaySessionSeed::new(request_root))
}

pub(crate) async fn collaboration_gateway()
-> Result<cli_gateway_transport::gateway::GatewayUiRuntime> {
    use cli_gateway_transport::gateway::{
        GatewayClientBootstrapConfig, GatewaySessionSeed, GatewayUiRuntime,
    };
    use vw_agent::config::schema::{
        config_load::config_json_path, default_config_and_workspace_dirs,
        resolve_runtime_config_dirs,
    };

    let project = std::env::current_dir()?;
    let (config, workspace) = default_config_and_workspace_dirs()?;
    let (dir, _, _) = resolve_runtime_config_dirs(&config, &workspace).await?;
    let endpoint = GatewayClientBootstrapConfig::load(&config_json_path(&dir)).endpoint();
    GatewayUiRuntime::from_endpoint(endpoint, GatewaySessionSeed::new(project))
        .map_err(anyhow::Error::msg)
}
