use super::*;
use channel_support::config::NON_CLI_EXCLUDED_TOOLS;
use std::{collections::HashMap, sync::Mutex};
use agent_memory::{self as memory, Memory};
use agent_observability::{self as observability, Observer};
use agent_security::SecurityPolicy;
use agent_approval::ApprovalManager;
use provider::create_routed_provider_nonblocking;
use listener::spawn_supervised_listener;
const DEFAULT_CHANNEL_INITIAL_BACKOFF_SECS: u64 = 2;
const DEFAULT_CHANNEL_MAX_BACKOFF_SECS: u64 = 60;

#[allow(clippy::too_many_lines)]
pub async fn run_channels(
    host: &'static dyn crate::startup_host::ChannelStartupHost,
    config: Config,
    listeners: &mut super::reload::ChannelListeners,
) -> Result<()> {
    let timezone =
        agent_util::locale::parse_timezone(&config.app_ui.system_settings.timezone)?;

    let provider_name = resolved_default_provider(&config);
    let model = resolved_default_model(&config);

    let provider_runtime_options = build_provider_runtime_options(&config);

    let provider: Arc<dyn Provider> = Arc::from(
        create_routed_provider_nonblocking(
            &provider_name,
            config.api_key.clone(),
            config.api_url.clone(),
            config.reliability.clone(),
            config.model_routes.clone(),
            model.clone(),
            provider_runtime_options.clone(),
        )
        .await?,
    );

    if let Err(e) = provider.warmup().await {
        tracing::warn!("Provider warmup failed (non-fatal): {e}");
    }

    let project_config_path = config.workspace_dir.join(".vibewindow.json");
    let initial_stamp = config_file_stamp(&project_config_path).await;

    {
        let mut store = runtime_config_store().lock().unwrap_or_else(|e| e.into_inner());
        store.insert(
            project_config_path,
            RuntimeConfigState {
                defaults: runtime_defaults_from_config(&config),
                last_applied_stamp: initial_stamp,
            },
        );
    }

    let observer: Arc<dyn Observer> =
        Arc::from(observability::create_observer(&config.observability));
    let runtime: Arc<dyn runtime_types::RuntimeAdapter> =
        agent_runtime::create_runtime(&config.security.sandbox);
    let security = Arc::new(SecurityPolicy::from_configs(
        &config.autonomy,
        &config.security,
        &config.workspace_dir,
    ));
    let temperature = config.default_temperature;
    let mem: Arc<dyn Memory> = Arc::from(memory::create_memory_with_storage(
        &config.memory,
        Some(&config.storage.provider.config),
        &config.workspace_dir,
        config.api_key.as_deref(),
    )?);

    let workspace = config.workspace_dir.clone();
    let tools_registry = Arc::new(host.tools(&config, &security, runtime, Arc::clone(&mem)));

    let skills = host.skills(&workspace, &config);

    let agent_tool_registered = tools_registry.iter().any(|tool| tool.name() == "AgentTool");
    let tool_descs = build_channel_tool_descriptions(&config, agent_tool_registered);

    let native_tools = provider.supports_native_tools();
    let mut system_prompt = build_system_prompt_with_mode(
        &workspace,
        &model,
        &tool_descs,
        &skills,
        native_tools,
        config.skills.prompt_injection_mode,
        timezone,
        host.recursive_policy(),
    );

    if !native_tools {
        let excluded = NON_CLI_EXCLUDED_TOOLS.iter().map(|tool| (*tool).to_owned()).collect::<Vec<_>>();
        let filtered_specs = filtered_tool_specs_for_runtime(tools_registry.as_ref(), &excluded);
        system_prompt.push_str(&host.tool_instructions(&filtered_specs));
    }
    system_prompt.push_str(&host.shell_policy(&config.autonomy));

    if !skills.is_empty() {
        println!(
            "  🧩 Skills:   {}",
            skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
        );
    }

    let configured_channels = collect_configured_channels(&config, host.tenant(), "runtime startup");
    if configured_channels.is_empty() {
        println!("No channels configured.");
        return Ok(());
    }

    let channels: Vec<Arc<dyn Channel>> =
        configured_channels.iter().map(|configured| Arc::clone(&configured.channel)).collect();

    println!("VibeWindow Channel Server");
    println!(" Model:    {model}");
    let effective_backend = memory::effective_memory_backend_name(
        &config.memory.backend,
        Some(&config.storage.provider.config),
    );
    println!(
        "  💡 Memory:   {} (auto-save: {})",
        effective_backend,
        if config.memory.auto_save { "on" } else { "off" }
    );
    println!("  Channels: {}", channels.iter().map(|c| c.name()).collect::<Vec<_>>().join(", "));
    println!();
    println!("  Listening for messages... (Ctrl+C to stop)");
    println!();

    agent_health::mark_component_ok("channels");

    let (initial_backoff_secs, max_backoff_secs) = channel_listener_backoff_secs(&config);

    let (tx, rx) = tokio::sync::mpsc::channel::<traits::ChannelMessage>(100);

    for ch in &configured_channels {
        listeners.handles.push(spawn_supervised_listener(
            ch.clone(),
            tx.clone(),
            initial_backoff_secs,
            max_backoff_secs,
        ));
    }
    drop(tx);

    let channels_by_name = build_channels_by_name(&configured_channels);

    let max_in_flight_messages = compute_max_in_flight_messages(channels.len());

    println!(" In-flight message limit: {max_in_flight_messages}");

    let provider_cache_seed = seed_provider_cache(&provider_name, &provider);
    let message_timeout_secs =
        effective_channel_message_timeout_secs(config.channels_config.message_timeout_secs);
    let main_agent = config_agent::effective_main_agent_config(&config.agents);

    let runtime_ctx = Arc::new(ChannelRuntimeContext {
        project_state: listeners.configure_project_state(&config, host.tenant()),
        message_snapshot: None,
        session_full_access: true,
        channels_by_name,
        provider: Arc::clone(&provider),
        default_provider: Arc::new(provider_name),
        memory: Arc::clone(&mem),
        tools_registry: Arc::clone(&tools_registry),
        observer,
        system_prompt: Arc::new(system_prompt),
        model: Arc::new(model.clone()),
        temperature,
        auto_save_memory: config.memory.auto_save,
        max_iterations: main_agent.max_iterations,
        min_relevance_score: config.memory.min_relevance_score,
        conversation_histories: Arc::new(Mutex::new(HashMap::new())),
        provider_cache: Arc::new(Mutex::new(provider_cache_seed)),
        route_overrides: Arc::new(Mutex::new(HashMap::new())),
        api_key: config.api_key.clone(),
        api_url: config.api_url.clone(),
        reliability: Arc::new(config.reliability.clone()),
        provider_runtime_options,
        workspace_dir: Arc::new(config.workspace_dir.clone()),
        message_timeout_secs,
        multimodal: config.multimodal.clone(),
        hooks: host.hooks(&config)?,
        query_classification: config.query_classification.clone(),
        model_routes: config.model_routes.clone(),
        approval_manager: Arc::new(ApprovalManager::from_config(&config.autonomy)),
    });

    run_message_dispatch_loop(host, rx, runtime_ctx, max_in_flight_messages).await;

    listeners.stop().await;

    Ok(())
}

pub fn build_provider_runtime_options(
    config: &Config,
) -> agent_providers::ProviderRuntimeOptions {
    agent_providers::ProviderRuntimeOptions {
        configured_provider_ids: config.providers.keys().cloned().collect(),
        auth_profile_override: None,
        provider_api_url: config.api_url.clone(),
        vibewindow_dir: Some(config.workspace_dir.clone()),
        secrets_encrypt: config.secrets.encrypt,
        reasoning_level: config.effective_provider_reasoning_level(),
        custom_provider_api_mode: config.provider_api.map(|mode| mode.as_compatible_mode()),
        max_tokens_override: None,
        model_support_vision: config.model_support_vision,
    }
}

pub fn build_channel_tool_descriptions(
    config: &Config,
    agent_tool_registered: bool,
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
        ("tool_search", "Find deferred tools by name or keyword before using them."),
    ];

    if config.browser.enabled {
        if !config.browser.browser_open.eq_ignore_ascii_case("disable") {
            tool_descs.push((
                "BrowserOpen",
                "Open approved HTTPS URLs in system browser (allowlist-only, no scraping)",
            ));
        }
        tool_descs.push((
            "Browser",
            "Drive a browser for navigation, DOM inspection, and page interaction",
        ));
    }
    if config.web_fetch.enabled {
        tool_descs.push((
            "WebFetch",
            "Fetch approved web pages and convert them to markdown, text, or html",
        ));
    }
    if config.web_search.enabled {
        tool_descs.push((
            "WebSearch",
            "Search the web and return structured search results with sources",
        ));
    }
    tool_descs.push((
        "schedule",
        "Manage scheduled tasks (create/list/get/cancel/pause/resume). Supports recurring cron and one-shot delays.",
    ));
    if agent_tool_registered {
        tool_descs.push((
            "AgentTool",
            "Delegate complex work to persistent sub-agents; skip only genuinely simple single-step tasks. Use launch (or spawn) to start independent work in the background and in parallel, run when the result is an immediate dependency, status to inspect tasks, wait for event-driven any/all completion with a bounded timeout, and stop to cancel owned tasks. Continue useful parent work after launch, then verify and synthesize required results before answering.",
        ));
    }

    tool_descs.retain(|(name, _)| !NON_CLI_EXCLUDED_TOOLS.contains(name));

    tool_descs
}

pub fn channel_listener_backoff_secs(config: &Config) -> (u64, u64) {
    (
        config.reliability.channel_initial_backoff_secs.max(DEFAULT_CHANNEL_INITIAL_BACKOFF_SECS),
        config.reliability.channel_max_backoff_secs.max(DEFAULT_CHANNEL_MAX_BACKOFF_SECS),
    )
}

pub fn build_channels_by_name(
    channels: &[ConfiguredChannel],
) -> Arc<HashMap<String, Arc<dyn Channel>>> {
    Arc::new(
        channels
            .iter()
            .map(|configured| {
                (
                    channel_instance_key(configured.channel.name(), &configured.instance_id),
                    configured.channel.clone(),
                )
            })
            .collect(),
    )
}

pub fn seed_provider_cache(
    provider_name: &str,
    provider: &Arc<dyn Provider>,
) -> HashMap<String, Arc<dyn Provider>> {
    let mut provider_cache_seed: HashMap<String, Arc<dyn Provider>> = HashMap::new();
    provider_cache_seed.insert(provider_name.to_string(), Arc::clone(provider));
    provider_cache_seed
}
