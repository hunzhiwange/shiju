//! 智能体目录、配置与局部更新。跨域操作由壳处理。
use crate::state::*;
use desktop_i18n::settings_models::messages::Feedback;
use iced::{Task, widget::text_editor};
use config_agent::builtin_agent_spec;
use model_types::{self as provider_types, Info};
use super::agents_update_message::{AgentsMessage, Message, SettingsMessage, Effect, ToastKind};
type Client = Result<vw_gateway_client::GatewayClient, String>;
type AgentsLoaded = Result<(Vec<ProviderSummary>, Vec<ProviderModelsSummary>, Vec<String>), String>;
pub struct Update<'a> {
    pub state: &'a mut AgentsSettingsState,
    pub access: desktop_config::ConfigAccess,
    pub client: Client,
    pub acp_agents: &'a [String],
    pub acp_loading: bool,
    pub new_session_creating: bool,
    pub project_path: Option<String>,
    pub validation_error: Option<String>,
    pub effects: Vec<Effect>,
}
impl Update<'_> {
    fn effect(&mut self, effect: Effect) -> Task<Message> { self.effects.push(effect); Task::none() }
    fn show_localized_toast(&mut self, kind: ToastKind, text: &'static str, args: Vec<desktop_i18n::format::Argument>) -> Task<Message> {
        self.effect(Effect::Toast(kind, text, args))
    }
}
async fn load_gateway_providers(client: Client) -> Result<std::collections::HashMap<String, Info>, String> {
    let response = gateway_model_provider::GatewayModelProviderClient::new(client?.transport().clone()).provider_list(None).await?;
    Ok(response.all.into_iter().map(|p| (p.id.clone(), p)).collect())
}
use desktop_settings_providers::models::is_provider_connected;
fn summarize_providers(providers: std::collections::HashMap<String, Info>) -> Vec<ProviderSummary> {
    let mut out = providers
        .into_values()
        .map(|provider| {
            let (source_label, connected) = match provider.source {
                provider_types::ProviderSource::Api => ("API 密钥", true),
                provider_types::ProviderSource::Env => ("环境变量", true),
                provider_types::ProviderSource::Config => {
                    ("配置", is_provider_connected(&provider))
                }
                provider_types::ProviderSource::Custom => {
                    ("内置", is_provider_connected(&provider))
                }
            };
            ProviderSummary {
                id: provider.id,
                name: provider.name,
                source_label: Feedback::owned(source_label, vec![]),
                connected,
            }
        })
        .collect::<Vec<_>>();
    out.sort_by(|left, right| left.name.cmp(&right.name).then_with(|| left.id.cmp(&right.id)));
    out
}

fn summarize_models(
    providers: std::collections::HashMap<String, Info>,
) -> Vec<ProviderModelsSummary> {
    let mut out = providers
        .into_values()
        .map(|provider| {
            let mut models = provider.models.into_values().collect::<Vec<_>>();
            models = provider_types::sort(models);
            ProviderModelsSummary {
                id: provider.id,
                name: provider.name,
                models: models
                    .into_iter()
                    .map(|model| {
                        let detail =
                            serde_json::to_value(&model).unwrap_or(serde_json::Value::Null);
                        ModelSummary {
                            id: model.id,
                            name: model.name,
                            enabled: model.status == "active",
                            toolcall: model.capabilities.toolcall,
                            attachment: model.capabilities.input.image,
                            context_limit: model.limit.context,
                            detail,
                        }
                    })
                    .collect(),
            }
        })
        .collect::<Vec<_>>();
    out.sort_by(|left, right| left.name.cmp(&right.name).then_with(|| left.id.cmp(&right.id)));
    out
}

pub(crate) fn refresh_task(access: desktop_config::ConfigAccess, client: Client) -> Task<Message> {
    Task::batch([refresh_providers_task(access.clone(), client.clone()), refresh_tools_task(access.clone(), client.clone())])
}

// Load independently: provider failures must not hide tools, and WASM cannot use
// the legacy synchronous gateway shim (which returns an empty default).
fn refresh_tools_task(_access: desktop_config::ConfigAccess, client: Client) -> Task<Message> {
    Task::perform(async move { gateway_interaction::GatewayInteractionClient::new(client.clone()?.transport().clone()).tools_list().await }, |result| {
        Message::Settings(SettingsMessage::Agents(AgentsMessage::ToolsLoaded(result)))
    })
}

fn refresh_providers_task(_access: desktop_config::ConfigAccess, client: Client) -> Task<Message> {
    Task::perform(
        async move {
            let providers = load_gateway_providers(client.clone()).await?;
            let provider_summaries = summarize_providers(providers.clone());
            let provider_models = summarize_models(providers);
            Ok((provider_summaries, provider_models, Vec::new()))
        },
        |res: AgentsLoaded| Message::Settings(SettingsMessage::Agents(AgentsMessage::Loaded(res))),
    )
}

pub fn config_task(access: desktop_config::ConfigAccess, client: Client, _project_path: Option<String>) -> Task<Message> {
    Task::perform(async move { load_catalog_config(access.clone(), client.clone()).await.map(Box::new) }, |result| {
        Message::Settings(SettingsMessage::Agents(AgentsMessage::ConfigLoaded {
            project_path: None,
            result,
        }))
    })
}

fn refresh_skill_catalog(app: &mut Update<'_>) -> Task<Message> {
    let client = app.client.clone();
    let directory = app.state.skill_directory.clone();
    app.state.skill_catalog_generation += 1;
    let generation = app.state.skill_catalog_generation;
    app.state.skill_catalog_loading = true;
    app.state.skill_catalog_error = None;
    app.state.skill_catalog.clear();
    Task::perform(
        async move {
            let result = async {
                let client = client?;
                gateway_desktop_settings::GatewayDesktopSettingsClient::new(client.transport().clone()).skills_get(directory.as_deref()).await
            }.await.map(desktop_settings_skills::update::catalog::map_catalog_items);
            (directory, result)
        },
        move |(directory, result)| {
            Message::Settings(SettingsMessage::Agents(AgentsMessage::SkillCatalogLoaded {
                directory,
                generation,
                result,
            }))
        },
    )
}

#[derive(serde::Deserialize)]
struct CatalogAgent {
    key: String,
    #[serde(flatten)]
    definition: config_agent::DelegateAgentConfig,
}

async fn load_catalog_config(access: desktop_config::ConfigAccess, client: Client) -> Result<config_aggregate::Config, String> {
    let client = gateway_config::GatewayConfigClient::new(client?.transport().clone());
    let (global, value) = iced::futures::try_join!(
        access.load_global_config_value_async(),
        client.global_agent_profiles(),
    )?;
    let mut config = serde_json::from_value(global).map_err(|error| error.to_string())?;
    merge_catalog_profiles(&mut config, value)?;
    Ok(config)
}

fn refresh_catalog_task(access: desktop_config::ConfigAccess, client: Client, generation: u64, preview_needed: bool) -> Task<Message> {
    use iced::futures::SinkExt;

    let stream = iced::stream::channel(1, async move |mut output| {
        let result = async {
            let client = gateway_config::GatewayConfigClient::new(client?.transport().clone());
            let profiles = async {
                let catalog = parse_catalog_profiles(client.global_agent_profiles().await?)?;
                if preview_needed {
                    let entries = catalog.iter().map(|agent| {
                        DelegateAgentSettingsEntry::from_config(&agent.key, Some(agent.definition.clone()))
                    }).collect();
                    let _ = output.send(AgentsMessage::CatalogPreviewLoaded { generation, entries }).await;
                }
                Ok::<_, String>(catalog)
            };
            let (global, profiles) = iced::futures::join!(access.load_global_config_value_async(), profiles);
            let mut config = serde_json::from_value(global?).map_err(|error| error.to_string())?;
            merge_catalog_definitions(&mut config, profiles?);
            Ok(Box::new(config))
        }.await;
        let _ = output.send(AgentsMessage::CatalogConfigLoaded { generation, result }).await;
    });
    Task::run(stream, |event| Message::Settings(SettingsMessage::Agents(event)))
}

pub fn merge_catalog_profiles(
    config: &mut config_aggregate::Config,
    value: serde_json::Value,
) -> Result<(), String> {
    merge_catalog_definitions(config, parse_catalog_profiles(value)?);
    Ok(())
}

fn parse_catalog_profiles(value: serde_json::Value) -> Result<Vec<CatalogAgent>, String> {
    serde_json::from_value(value).map_err(|error| format!("智能体目录响应无效：{error}"))
}

fn merge_catalog_definitions(config: &mut config_aggregate::Config, catalog: Vec<CatalogAgent>) {
    for mut agent in catalog {
        // The server owns official identities and backend bindings, including disabled presets.
        if let Some(original) = config.agents.get(&agent.key) {
            agent.definition.api_key = original.api_key.clone();
            agent.definition.options = original.options.clone();
        }
        config.agents.insert(agent.key, agent.definition);
    }
}

fn apply_config(app: &mut Update<'_>, config: &config_aggregate::Config) {
    let mut entries = crate::state::agent_settings_entries_from_config(config);
    crate::state::apply_default_allowed_tools(
        &mut entries,
        &app.state.available_tools,
    );
    if let Some(registered_tools) = app.state.registered_tools.as_deref() {
        crate::state::retain_available_allowed_tools(&mut entries, registered_tools);
    }
    app.state.entries = entries;
    if !app
        .state
        .entries
        .iter()
        .any(|entry| entry.key == app.state.selected_agent)
    {
        app.state.selected_agent = MAIN_AGENT_KEY.to_string();
    }
}

fn find_entry_mut<'a>(
    app: &'a mut Update<'_>,
    agent_key: &str,
) -> Option<&'a mut DelegateAgentSettingsEntry> {
    if app.state.profile_modal.as_ref().is_some_and(|draft| draft.key == agent_key) {
        return app.state.profile_modal.as_mut();
    }
    app.state.entries.iter_mut().find(|entry| entry.key == agent_key)
}

fn tool_matches_any(tool_id: &str, candidates: &[&str]) -> bool {
    candidates.contains(&tool_id)
}

fn tool_in_preset(tool_id: &str, preset_key: &str) -> bool {
    match preset_key {
        "minimal" => tool_matches_any(
            tool_id,
            &["read", "file_read", "pdf_read", "grep", "glob", "memory_recall", "question"],
        ),
        "coding" => {
            tool_in_preset(tool_id, "minimal")
                || tool_matches_any(
                    tool_id,
                    &["write", "file_write", "apply_patch", "bash", "shell"],
                )
        }
        "research" => {
            tool_in_preset(tool_id, "minimal")
                || tool_matches_any(
                    tool_id,
                    &[
                        "browser",
                        "browser_open",
                        "http_request",
                        "web_fetch",
                        "web_search",
                        "websearch",
                        "web_search_tool",
                        "screenshot",
                    ],
                )
        }
        "collab" => {
            tool_in_preset(tool_id, "minimal")
                || tool_matches_any(
                    tool_id,
                    &[
                        "AgentTool",
                        "schedule",
                        "cron_add",
                        "cron_list",
                        "cron_preview",
                        "cron_remove",
                        "cron_update",
                        "cron_run",
                        "cron_runs",
                        "memory_store",
                        "memory_forget",
                        "todoread",
                        "todowrite",
                    ],
                )
        }
        "full" => true,
        _ => false,
    }
}

fn tools_for_preset(available_tools: &[String], preset_key: &str) -> Vec<String> {
    let mut tools = available_tools
        .iter()
        .filter(|tool_id| tool_in_preset(tool_id.as_str(), preset_key))
        .cloned()
        .collect::<Vec<_>>();
    tools.sort();
    tools.dedup();
    tools
}

fn edit_allowed_tools(
    app: &mut Update<'_>,
    agent_key: &str,
    edit: impl FnOnce(&[String], &DelegateAgentSettingsEntry) -> Option<Vec<String>>,
) -> Task<Message> {
    if agent_key == crate::acp::EMPLOYEE_ACP_PROFILE {
        return Task::none();
    }
    let available_tools = app.state.available_tools.clone();
    let live_mcp_tools = if agent_key == config_agent::SHIJU_BUTLER_AGENT_KEY {
        app.state
            .registered_tools
            .iter()
            .flatten()
            .filter(|tool| config_tools::is_mcp_dynamic_tool_id(tool))
            .cloned()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if let Some(entry) = find_entry_mut(app, agent_key) {
        let Some(mut tools) = edit(&available_tools, entry) else {
            return Task::none();
        };
        if agent_key == config_agent::SHIJU_BUTLER_AGENT_KEY {
            // Preserve MCP permissions when the ordinary tool selection becomes explicit.
            if tools.is_empty() {
                tools.extend(
                    config_tools::BUILTIN_REQUIRED_TOOL_IDS.iter().map(|tool| (*tool).into()),
                );
            }
            let previous = if entry.uses_live_tool_catalog() {
                &live_mcp_tools
            } else {
                &entry.allowed_tools
            };
            tools.extend(
                previous.iter().filter(|tool| config_tools::is_mcp_dynamic_tool_id(tool)).cloned(),
            );
            tools.sort();
            tools.dedup();
        }
        entry.allowed_tools = tools;
    }
    app.state.save_error = None;
    mark_agents_settings_dirty(app)
}

fn normalize_agent_key(raw: &str) -> String {
    raw.trim().chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_').collect()
}

pub fn build_agents_settings_patch(
    entries: &[DelegateAgentSettingsEntry],
) -> Result<serde_json::Value, String> {
    let mut agents = serde_json::Map::with_capacity(entries.len());
    for entry in entries {
        let provider = entry.provider.trim().to_string();
        let model = entry.model.trim().to_string();
        let system_prompt = entry.system_prompt_editor.text().trim().to_string();
        let api_key = entry.api_key_input.trim().to_string();
        let mut allowed_tools = entry
            .allowed_tools
            .iter()
            .map(|tool| tool.trim().to_string())
            .filter(|tool| !tool.is_empty())
            .collect::<Vec<_>>();
        allowed_tools.sort();
        allowed_tools.dedup();
        let allowed_skills = entry
            .allowed_skills
            .iter()
            .map(|skill| skill.trim().to_string())
            .filter(|skill| !skill.is_empty())
            .collect::<Vec<_>>();
        let mut agent = serde_json::Map::new();
        if builtin_agent_spec(&entry.key).is_some() {
            if entry.can_disable {
                agent.insert("enabled".to_string(), serde_json::Value::Bool(entry.enabled));
            }
            agent.insert("provider".to_string(), serde_json::Value::String(provider));
            agent.insert("model".to_string(), serde_json::Value::String(model));
            agent.insert(
                "force_model_selection".to_string(),
                serde_json::Value::Bool(entry.force_model_selection),
            );
            agent.insert(
                "system_prompt".to_string(),
                (!system_prompt.is_empty())
                    .then_some(system_prompt)
                    .map_or(serde_json::Value::Null, serde_json::Value::String),
            );
            agent.insert(
                "api_key".to_string(),
                (!api_key.is_empty())
                    .then_some(api_key)
                    .map_or(serde_json::Value::Null, serde_json::Value::String),
            );
            agent.insert(
                "temperature".to_string(),
                serde_json::json!(entry.temperature.clamp(0.0, 2.0)),
            );
            if entry.key == MAIN_AGENT_KEY {
                agent.insert(
                    "max_parallel_subagents".to_string(),
                    serde_json::json!(entry
                        .max_parallel_subagents
                        .clamp(1, config_agent::MAX_PARALLEL_SUBAGENTS as u32)),
                );
            }
            agent.insert("allowed_tools".to_string(), serde_json::json!(allowed_tools));
            agent.insert("allowed_skills".to_string(), serde_json::json!(allowed_skills));
            agent.insert("skill_policy".to_string(), serde_json::json!(entry.skill_policy));
        } else {
            agent = serde_json::json!({
                "enabled": if entry.key == MAIN_AGENT_KEY { true } else { entry.enabled },
                "allow_as_subagent": entry.allow_as_subagent,
                "max_parallel_subagents": entry.max_parallel_subagents.clamp(1, config_agent::MAX_PARALLEL_SUBAGENTS as u32),
                "provider": provider,
                "model": model,
                "force_model_selection": entry.force_model_selection,
                "system_prompt": (!system_prompt.is_empty()).then_some(system_prompt),
                "api_key": (!api_key.is_empty()).then_some(api_key),
                "temperature": entry.temperature.clamp(0.0, 2.0),
                "max_depth": entry.max_depth.clamp(1, 32),
                "agentic": entry.agentic,
                "allowed_tools": allowed_tools,
                "skill_policy": entry.skill_policy,
                "allowed_skills": allowed_skills,
            })
            .as_object()
            .expect("agent settings patch is an object")
            .clone();
        }
        agent.insert(
            "max_history_messages".to_string(),
            serde_json::json!(entry
                .max_history_messages
                .clamp(1, config_agent::MAX_HISTORY_MESSAGES as u32)),
        );
        agent.insert("parallel_tools".to_string(), serde_json::json!(entry.parallel_tools));
        agent.insert("max_iterations".to_string(), serde_json::json!(entry.max_iterations.max(1)));
        agents.insert(entry.key.clone(), serde_json::Value::Object(agent));
    }
    agents.insert("general".to_string(), serde_json::Value::Null);

    let mut patch = serde_json::Map::new();
    patch.insert("agents".to_string(), serde_json::Value::Object(agents));

    if let Some(main) = entries.iter().find(|entry| entry.key == MAIN_AGENT_KEY) {
        let provider = main.provider.trim();
        let model = main.model.trim();
        patch.insert(
            "default_provider".to_string(),
            if provider.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::Value::String(provider.to_string())
            },
        );
        if !provider.is_empty() && !model.is_empty() {
            patch.insert(
                "default_model".to_string(),
                serde_json::Value::String(format!("{provider}/{model}")),
            );
        } else {
            patch.insert("default_model".to_string(), serde_json::Value::Null);
        }
        if let Some(temperature) =
            serde_json::Number::from_f64(main.temperature.clamp(0.0, 2.0) as f64)
        {
            patch.insert("default_temperature".to_string(), serde_json::Value::Number(temperature));
        }
    }

    Ok(serde_json::Value::Object(patch))
}

async fn persist_agents_patch(access: desktop_config::ConfigAccess, _client: Client, patch: serde_json::Value) -> Result<(), String> {
    access.patch_full_agent_config_async(patch).await
}

fn persist_agents_settings(app: &mut Update<'_>) -> Task<Message> {
    let access = app.access.clone();
    let client = app.client.clone();
    if !app.state.config_ready {
        app.state.save_error =
            Some("Gateway 配置尚未加载完成，已拒绝保存默认快照。请刷新后重试。".to_string());
        return Task::none();
    }

    if app.state.save_in_flight {
        return Task::none();
    }

    app.effects.push(Effect::StartupEdit);
    app.state.save_in_flight = true;
    app.state.dirty = false;
    app.state.save_error = None;
    let entries = app.state.entries.clone();
    let compat_access = access.clone();
    let agents_task = Task::perform(async move {
        let patch = build_agents_settings_patch(&entries)?;
        persist_agents_patch(access, client, patch).await
    }, |result| Message::ConfigSaved { tag: "agent", result });
    let compat_cleanup_task = Task::perform(async move {
        compat_access.update_agents_compat_registry_result_async(|agents| agents.clear()).await
    }, |result| Message::ConfigSaved { tag: "agents_compat", result });

    Task::batch(vec![agents_task, compat_cleanup_task])
}

pub fn handle_agents_config_saved(
    app: &mut Update<'_>,
    result: Result<(), String>,
) -> Task<Message> {
    app.state.save_in_flight = false;
    match result {
        Ok(()) => {
            app.state.save_error = None;
            if app.state.dirty {
                app.show_localized_toast(
                    ToastKind::Success,
                    "已保存提交的配置；后续修改尚未保存",
                    vec![],
                )
            } else {
                app.show_localized_toast(
                    ToastKind::Success,
                    "智能体配置已保存，将用于下一次请求",
                    vec![],
                )
            }
        }
        Err(error) => {
            app.state.dirty = true;
            let message = format!("保存智能体配置失败：{error}");
            app.state.save_error = Some(message.clone());
            app.state.save_error_translation =
                Some(desktop_i18n::format::Message::new(
                    "保存智能体配置失败：%s",
                    vec![error.clone().into()],
                ));
            app.show_localized_toast(
                ToastKind::Error,
                "保存智能体配置失败：%s",
                vec![error.into()],
            )
        }
    }
}

fn mark_agents_settings_dirty(app: &mut Update<'_>) -> Task<Message> {
    if !app.state.config_ready {
        app.state.save_error =
            Some("Gateway 配置尚未加载完成，已拒绝保存默认快照。请刷新后重试。".to_string());
        return Task::none();
    }
    if app.state.profile_modal.is_none() {
        app.state.dirty = true;
    }
    Task::none()
}

fn catalog_can_write(app: &Update<'_>) -> bool {
    let settings = &app.state;
    settings.config_ready
        && !settings.save_in_flight
        && !settings.profile_saving
        && !settings.dirty
        && settings.profile_modal.is_none()
}

fn catalog_error(app: &mut Update<'_>, error: String) -> Task<Message> {
    app.show_localized_toast(
        ToastKind::Error,
        "保存智能体配置失败：%s",
        vec![error.into()],
    )
}

pub fn update(app: &mut Update<'_>, message: SettingsMessage) -> Task<Message> {
    let access = app.access.clone();
    let client = app.client.clone();
    let SettingsMessage::Agents(message) = message;

    if app.state.catalog_busy
        && !matches!(
            message,
            AgentsMessage::CatalogToggled { .. }
                | AgentsMessage::CatalogCopied(_)
                | AgentsMessage::CatalogCardToggled(_)
        )
    {
        return Task::none();
    }
    if app.state.profile_saving
        && !matches!(
            message,
            AgentsMessage::ProfileSaved(_)
                | AgentsMessage::ProfileModelSourceLoaded { .. }
                | AgentsMessage::CatalogCardToggled(_)
        )
    {
        return Task::none();
    }
    if matches!(&message,
        AgentsMessage::SkillPolicyChanged(key, _)
        | AgentsMessage::AllowedSkillToggled(key, _, _)
        | AgentsMessage::AllowedSkillsSelectAll(key, _)
        | AgentsMessage::AllowedSkillsInvertSelection(key, _)
        if key == crate::acp::EMPLOYEE_ACP_PROFILE
    ) {
        return Task::none();
    }
    let invert_skill_selection =
        matches!(&message, AgentsMessage::AllowedSkillsInvertSelection(_, _));
    match message {
        AgentsMessage::CatalogTabSelected(official) => {
            app.state.catalog_official = official;
            Task::none()
        }
        AgentsMessage::CatalogQueryChanged(query) => {
            app.state.catalog_query = query;
            Task::none()
        }
        AgentsMessage::CatalogCardToggled(key) => {
            if !app.state.catalog_expanded.remove(&key) {
                app.state.catalog_expanded.insert(key);
            }
            Task::none()
        }
        AgentsMessage::CatalogRuntimeSettings(backend) => {
            if backend == acp_agent_registry::EMPLOYEE_ACP_BACKEND {
                app.effect(Effect::RefreshAcp)
            } else {
                app.effect(Effect::EditAcp(backend))
            }
        }
        AgentsMessage::CatalogToggle(key, enabled) => {
            if let Some(draft) = app.state.profile_modal.as_mut() {
                if draft.key == key && draft.can_disable {
                    draft.enabled = enabled;
                }
                return Task::none();
            }
            if !catalog_can_write(app)
                || key == MAIN_AGENT_KEY
                || !app.state.entries.iter().any(|entry| entry.key == key)
            {
                return Task::none();
            }
            app.state.catalog_busy = true;
            let patch = serde_json::json!({"agents": {&key: {"enabled": enabled}}});
            Task::perform(persist_agents_patch(access.clone(), client.clone(), patch), move |result| {
                Message::Settings(SettingsMessage::Agents(AgentsMessage::CatalogToggled {
                    key: key.clone(),
                    enabled,
                    result,
                }))
            })
        }
        AgentsMessage::CatalogToggled { key, enabled, result } => {
            if !app.state.catalog_busy {
                return Task::none();
            }
            app.state.catalog_busy = false;
            match result {
                Ok(()) => {
                    if let Some(entry) = find_entry_mut(app, &key) {
                        entry.enabled = enabled;
                    }
                    Task::none()
                }
                Err(error) => catalog_error(app, error),
            }
        }
        AgentsMessage::CatalogCopy(key) => {
            if !catalog_can_write(app)
                || !app.state.entries.iter().any(|entry| entry.key == key)
            {
                return Task::none();
            }
            app.state.catalog_busy = true;
            Task::perform(
                async move {
                    gateway_config::GatewayConfigClient::new(client.clone()?.transport().clone()).agent_profile_copy(None, &key).await
                },
                |result| {
                    Message::Settings(SettingsMessage::Agents(AgentsMessage::CatalogCopied(result)))
                },
            )
        }
        AgentsMessage::CatalogCopied(result) => {
            if !app.state.catalog_busy {
                return Task::none();
            }
            app.state.catalog_busy = false;
            match result.and_then(|value| {
                serde_json::from_value::<CatalogAgent>(value).map_err(|error| error.to_string())
            }) {
                Ok(agent)
                    if !agent.definition.builtin
                        && !app
                            .state
                            .entries
                            .iter()
                            .any(|entry| entry.key == agent.key) =>
                {
                    app.state.selected_agent = agent.key.clone();
                    app.state.entries.push(DelegateAgentSettingsEntry::from_config(
                        &agent.key,
                        Some(agent.definition),
                    ));
                    app.state.catalog_official = false;
                    app.state.catalog_query.clear();
                    Task::none()
                }
                Ok(_) => catalog_error(app, "复制目录返回重复或内置身份".into()),
                Err(error) => catalog_error(app, error),
            }
        }
        AgentsMessage::CatalogLaunch(key) => {
            if !catalog_can_write(app)
                || app.new_session_creating
                || !app
                    .state
                    .entries
                    .iter()
                    .any(|entry| entry.key == key && entry.can_start_session())
            {
                return Task::none();
            }
            if key == crate::acp::EMPLOYEE_ACP_PROFILE {
                return app.effect(Effect::OpenDigitalEmployees);
            }
            let Some(project) = app.project_path.clone().filter(|path| !path.trim().is_empty())
            else {
                return catalog_error(app, "请先打开项目，再创建新会话".into());
            };
            app.effect(Effect::Launch { project, key })
        }
        AgentsMessage::Save => persist_agents_settings(app),
        AgentsMessage::DiscardChanges => {
            if app.state.save_in_flight {
                return Task::none();
            }
            app.state.dirty = false;
            update(app, SettingsMessage::Agents(AgentsMessage::Refresh))
        }
        AgentsMessage::Refresh => {
            if app.state.refresh_in_flight || app.state.profile_modal.is_some() || app.state.profile_entering_key {
                return Task::none();
            }
            if app.state.dirty || app.state.save_in_flight {
                return app.show_localized_toast(
                    ToastKind::Warning,
                    "请先保存或放弃智能体配置修改，再刷新",
                    vec![],
                );
            }
            app.state.loading = true;
            app.state.refresh_in_flight = true;
            app.state.refresh_generation = app.state.refresh_generation.wrapping_add(1);
            app.state.catalog_cached |= app.state.config_ready;
            app.state.config_ready = false;
            app.state.registered_tools = None;
            app.state.save_error = None;
            app.state.project_path = None;
            refresh_catalog_task(access, client, app.state.refresh_generation, !app.state.catalog_cached)
        }
        AgentsMessage::Loaded(res) => {
            // Catalog normalization is part of loading, not a user edit.
            match res {
                Ok((providers, provider_models, available_tools)) => {
                    app.state.providers = providers;
                    app.state.provider_models = provider_models;
                    if !available_tools.is_empty() {
                        return update(
                            app,
                            SettingsMessage::Agents(AgentsMessage::ToolsLoaded(Ok(
                                available_tools,
                            ))),
                        );
                    }
                }
                Err(error) if app.state.config_ready => {
                    app.state.save_error = Some(error);
                }
                Err(_) => {}
            }
            Task::none()
        }
        AgentsMessage::ToolsLoaded(result) => {
            match result {
                Ok(available_tools) => {
                    if available_tools.is_empty() {
                        return Task::none();
                    }
                    let registered_tools =
                        crate::state::normalize_available_tool_catalog(available_tools);
                    let available_tools = crate::state::filter_mcp_from_available_tools(
                        registered_tools.clone(),
                    );
                    if !app.state.refresh_in_flight && !app.state.dirty && !app.state.save_in_flight {
                        if app.state.available_tools.is_empty()
                            && !available_tools.is_empty()
                        {
                            crate::state::apply_default_allowed_tools(
                                &mut app.state.entries,
                                &available_tools,
                            );
                        }
                        crate::state::retain_available_allowed_tools(
                            &mut app.state.entries,
                            &registered_tools,
                        );
                    }
                    app.state.available_tools = available_tools;
                    app.state.registered_tools = Some(registered_tools);
                }
                Err(error) => {
                    return app.show_localized_toast(
                        ToastKind::Error,
                        "加载工具列表失败：%s",
                        vec![error.into()],
                    );
                }
            }
            Task::none()
        }
        AgentsMessage::CatalogPreviewLoaded { generation, entries } => {
            if app.state.refresh_in_flight && app.state.refresh_generation == generation {
                app.state.catalog_preview = Some(entries);
            }
            Task::none()
        }
        AgentsMessage::CatalogConfigLoaded { generation, result } => {
            if !app.state.refresh_in_flight || app.state.refresh_generation != generation {
                return Task::none();
            }
            app.state.refresh_in_flight = false;
            let apply = update(app, SettingsMessage::Agents(AgentsMessage::ConfigLoaded { project_path: None, result }));
            if app.state.config_ready {
                Task::batch([apply, refresh_task(access, client)])
            } else {
                apply
            }
        }
        AgentsMessage::ConfigLoaded { project_path, result } => {
            if app.state.refresh_in_flight || app.state.dirty || app.state.save_in_flight {
                return Task::none();
            }
            if project_path.is_some() {
                return Task::none();
            }

            app.state.loading = false;
            match result {
                Ok(config) => {
                    apply_config(app, config.as_ref());
                    app.state.config_ready = true;
                    app.state.catalog_cached = true;
                    app.state.catalog_preview = None;
                    app.state.save_error = None;
                }
                Err(error) => {
                    app.state.config_ready = false;
                    app.state.save_error = Some(error);
                }
            }
            Task::none()
        }
        AgentsMessage::ProjectSelected(directory) => update(
            app,
            SettingsMessage::Agents(AgentsMessage::SkillDirectorySelected(Some(directory))),
        ),
        AgentsMessage::SkillDirectorySelected(directory) => {
            if directory.is_none()
                && matches!(
                    app.state.skill_directory_scope,
                    SkillsDirectoryScope::Project | SkillsDirectoryScope::Ancestor
                )
            {
                app.state.skill_directory_scope = SkillsDirectoryScope::All;
            }
            app.state.skill_directory = directory;
            refresh_skill_catalog(app)
        }
        AgentsMessage::SkillCatalogRefresh => refresh_skill_catalog(app),
        AgentsMessage::SkillDirectoryScopeChanged(scope) => {
            app.state.skill_directory_scope = scope;
            Task::none()
        }
        AgentsMessage::SkillCatalogLoaded { directory, generation, result } => {
            if directory != app.state.skill_directory
                || generation != app.state.skill_catalog_generation
            {
                return Task::none();
            }
            app.state.skill_catalog_loading = false;
            match result {
                Ok(catalog) => app.state.skill_catalog = catalog,
                Err(error) => app.state.skill_catalog_error = Some(error),
            }
            Task::none()
        }
        AgentsMessage::ProjectChanged(_) => {
            // Application workspace changes never reload or retarget global definitions.
            app.state.project_path = None;
            Task::none()
        }
        AgentsMessage::ProjectConfigLoaded { .. } => Task::none(),
        AgentsMessage::SelectAgent(agent_key) => {
            app.state.selected_agent = agent_key;
            app.state.save_error = None;
            Task::none()
        }
        AgentsMessage::AddAgentOpened => {
            if catalog_can_write(app) {
                app.state.new_agent_key_input.clear();
                app.state.profile_entering_key = true;
            }
            Task::none()
        }
        AgentsMessage::AddAgentKeyChanged(value) => {
            app.state.new_agent_key_input = value;
            if !app.state.profile_entering_key {
                app.state.save_error = None;
            }
            Task::none()
        }
        AgentsMessage::AddAgentRequested => {
            if !catalog_can_write(app) {
                return Task::none();
            }
            let entering_key = app.state.profile_entering_key;
            let key = normalize_agent_key(&app.state.new_agent_key_input);
            if key.is_empty() {
                if entering_key {
                    return app.show_localized_toast(
                        ToastKind::Error,
                        "智能体 key 不能为空，只允许字母、数字、-、_。",
                        vec![],
                    );
                }
                app.state.save_error =
                    Some("智能体 key 不能为空，只允许字母、数字、-、_。".to_string());
                return Task::none();
            }
            if app.state.entries.iter().any(|entry| entry.key == key) {
                if entering_key {
                    return app.show_localized_toast(
                        ToastKind::Error,
                        "智能体 %s 已存在。",
                        vec![key.into()],
                    );
                }
                app.state.save_error = Some(format!("智能体 {key} 已存在。"));
                app.state.save_error_translation = Some(
                    desktop_i18n::format::Message::new("智能体 %s 已存在。", vec![key.into()]),
                );
                return Task::none();
            }

            let mut entry = DelegateAgentSettingsEntry::from_config(&key, None);
            crate::state::apply_default_allowed_tools(
                std::slice::from_mut(&mut entry),
                &app.state.available_tools,
            );
            app.state.profile_icon_picker = false;
            app.state.profile_modal = Some(entry);
            app.state.profile_entering_key = false;
            app.state.new_agent_key_input.clear();
            app.state.selected_agent = key;
            app.state.active_detail_tab =
                crate::state::AGENT_DETAIL_BASIC_TAB.to_string();
            if !entering_key {
                app.state.save_error = None;
            }
            let catalog = if app.acp_agents.is_empty() && !app.acp_loading {
                app.effect(Effect::RefreshAcp)
            } else {
                Task::none()
            };
            Task::batch([refresh_skill_catalog(app), app.effect(Effect::RefreshMcp), catalog])
        }
        AgentsMessage::DetailTabSelected(tab_key) => {
            app.state.profile_icon_picker = false;
            let unsupported = app.state.profile_modal.as_ref().is_some_and(|draft| {
                match tab_key.as_str() {
                    AGENT_DETAIL_TOOLS_TAB => matches!(draft.runtime, config_agent_profile::AgentRuntime::Acp { .. }),
                    AGENT_DETAIL_SKILLS_TAB | AGENT_DETAIL_MCP_TAB => draft.is_employee(),
                    _ => false,
                }
            });
            app.state.active_detail_tab = if unsupported {
                AGENT_DETAIL_BASIC_TAB.to_string()
            } else {
                tab_key
            };
            app.state.save_error = None;
            Task::none()
        }
        AgentsMessage::ProviderChanged(agent_key, provider) => {
            if let Some(entry) = find_entry_mut(app, &agent_key)
                && entry.provider != provider
            {
                entry.provider = provider;
                entry.model.clear();
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::ProviderCleared(agent_key) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.provider.clear();
                entry.model.clear();
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::ModelChanged(agent_key, model) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.model = model;
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::ModelCleared(agent_key) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.model.clear();
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::ForceModelSelectionToggled(agent_key, force_model_selection) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.force_model_selection = false;
                if let config_agent_profile::AgentDefault::Fixed(model) = &entry.defaults.model {
                    entry.provider = model.provider.clone();
                    entry.model = model.model.clone();
                    entry.force_model_selection = force_model_selection;
                }
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::EnabledToggled(agent_key, enabled) => {
            if let Some(entry) = find_entry_mut(app, &agent_key)
                && entry.key != MAIN_AGENT_KEY
            {
                entry.enabled = enabled;
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::AllowAsSubagentToggled(agent_key, allow_as_subagent) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.allow_as_subagent = allow_as_subagent;
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::MaxParallelSubagentsChanged(agent_key, max_parallel_subagents) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.max_parallel_subagents =
                    max_parallel_subagents.clamp(1, config_agent::MAX_PARALLEL_SUBAGENTS as u32);
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::SystemPromptAction(agent_key, action) => {
            let should_persist = matches!(action, text_editor::Action::Edit(_));
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.system_prompt_editor.perform(action);
            }
            if should_persist {
                app.state.save_error = None;
                return mark_agents_settings_dirty(app);
            }
            Task::none()
        }
        AgentsMessage::ApiKeyChanged(agent_key, api_key) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.api_key_input = api_key;
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::TemperatureChanged(agent_key, temperature) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.temperature = temperature.clamp(0.0, 2.0);
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::MaxHistoryMessagesChanged(agent_key, value) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.max_history_messages =
                    value.clamp(1, config_agent::MAX_HISTORY_MESSAGES as u32);
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::ParallelToolsToggled(agent_key, value) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.parallel_tools = value;
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::MaxDepthChanged(agent_key, max_depth) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.max_depth = max_depth.clamp(1, 32);
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::AgenticToggled(agent_key, agentic) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.agentic = agentic;
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::AllowedToolToggled(agent_key, tool_id, enabled) => {
            if config_tools::is_mcp_dynamic_tool_id(&tool_id)
                || (!enabled && config_tools::is_builtin_required_tool_id(&tool_id))
            {
                return Task::none();
            }
            edit_allowed_tools(app, &agent_key, |available_tools, entry| {
                let mut tools = if entry.uses_live_tool_catalog() {
                    if enabled {
                        return None;
                    }
                    available_tools.to_vec()
                } else {
                    entry.allowed_tools.clone()
                };
                if enabled {
                    if !tools.contains(&tool_id) {
                        tools.push(tool_id);
                        tools.sort();
                    }
                } else {
                    tools.retain(|tool| tool != &tool_id);
                    tools = crate::state::merge_builtin_required_tools(&tools, available_tools);
                }
                Some(tools)
            })
        }
        AgentsMessage::AllowedToolsSelectAll(agent_key) => {
            edit_allowed_tools(app, &agent_key, |available_tools, _| {
                Some(crate::state::merge_builtin_required_tools(available_tools, available_tools))
            })
        }
        AgentsMessage::AllowedToolsInvertSelection(agent_key) => {
            edit_allowed_tools(app, &agent_key, |available_tools, entry| {
                let inverted = available_tools
                    .iter()
                    .filter(|tool| {
                        !entry.uses_live_tool_catalog() && !entry.allowed_tools.contains(tool)
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                Some(crate::state::merge_builtin_required_tools(&inverted, available_tools))
            })
        }
        AgentsMessage::AllowedToolsApplyPreset(agent_key, preset_key) => {
            edit_allowed_tools(app, &agent_key, |available_tools, _| {
                let preset_tools = tools_for_preset(available_tools, &preset_key);
                Some(crate::state::merge_builtin_required_tools(&preset_tools, available_tools))
            })
        }
        AgentsMessage::ToolsListTabSelected(tab_key) => {
            app.state.active_tools_list_tab = tab_key;
            Task::none()
        }
        AgentsMessage::SkillPolicyChanged(agent_key, skill_policy) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.skill_policy = skill_policy;
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::AllowedSkillToggled(agent_key, skill_id, enabled) => {
            let available = app
                .state
                .skill_catalog
                .iter()
                .any(|skill| skill.id == skill_id && skill.installed && skill.enabled);
            if let Some(entry) = find_entry_mut(app, &agent_key)
                && let config_agent_profile::AgentDefault::Fixed(ids) = &mut entry.defaults.skills
            {
                if enabled
                    && (!available
                        || (entry.skill_policy
                            == config_agent::DelegateCapabilityPolicy::Strict
                            && !entry.allowed_skills.contains(&skill_id)))
                {
                    return catalog_error(
                        app,
                        "Skill is unavailable or outside the strict skill boundary".into(),
                    );
                }
                ids.retain(|id| id != &skill_id);
                if enabled {
                    ids.push(skill_id);
                }
                ids.sort();
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::AllowedSkillsSelectAll(agent_key, scope)
        | AgentsMessage::AllowedSkillsInvertSelection(agent_key, scope) => {
            let invert = invert_skill_selection;
            let available = app
                .state
                .skill_catalog
                .iter()
                .filter(|skill| skill.installed && skill.enabled)
                .filter(|skill| match scope {
                    crate::state::SkillsDirectoryScope::Project => skill.source == "workspace",
                    crate::state::SkillsDirectoryScope::Ancestor => skill.source == "ancestor",
                    crate::state::SkillsDirectoryScope::Global => skill.source == "global",
                    crate::state::SkillsDirectoryScope::Bundled => skill.source == "bundled",
                    crate::state::SkillsDirectoryScope::All => true,
                })
                .map(|skill| skill.id.clone())
                .collect::<Vec<_>>();
            if let Some(entry) = find_entry_mut(app, &agent_key)
                && let config_agent_profile::AgentDefault::Fixed(ids) = &mut entry.defaults.skills
            {
                for id in available {
                    if entry.skill_policy
                        == config_agent::DelegateCapabilityPolicy::Strict
                        && !entry.allowed_skills.contains(&id)
                    {
                        continue;
                    }
                    if invert && ids.contains(&id) {
                        ids.retain(|selected| selected != &id);
                    } else if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                ids.sort();
                ids.dedup();
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        AgentsMessage::MaxIterationsChanged(agent_key, max_iterations) => {
            if let Some(entry) = find_entry_mut(app, &agent_key) {
                entry.max_iterations = max_iterations.max(1);
            }
            app.state.save_error = None;
            mark_agents_settings_dirty(app)
        }
        message => profile::update(app, message),
    }
}


#[path = "agents_profile.rs"] mod profile;

#[cfg(test)]
#[path = "agents_update_tests.rs"]
mod tests;
