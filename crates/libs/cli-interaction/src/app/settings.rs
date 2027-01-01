mod native;
use super::{
    GatewayV3Bridge, PermissionMode, ReasoningEffort, Result, SETTINGS_ACCESS_SURFACE,
    SETTINGS_ACP_OPTIONS_SURFACE, SETTINGS_ACP_SURFACE, SETTINGS_DELEGATE_SURFACE,
    SETTINGS_EFFORT_SURFACE, SETTINGS_MODEL_SURFACE, SETTINGS_PERMISSION_SURFACE,
    SETTINGS_SOURCE_SURFACE, SETTINGS_SUBAGENT_SURFACE, SETTINGS_SURFACE, SettingKey,
    SettingsPanel, SettingsTarget, SettingsValues, UiConfirmIntent, UiConfirmOverlay,
    V3DisplayEvent, V3GatewayApp, V3SelectionItem, effort_id, encode_acp_option_selection,
    parse_effort, permission_mode_id, push_runner_error, setting_item,
};

use cli_gateway_transport::gateway::block_on_gateway;
use cli_interaction_model::session_mode::{managed_reasoning_effort_option, visible_effort_id};
use gateway_session::GatewaySessionClient;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason, AcpModelSourceUpdate,
    AcpSessionModelSelection,
};
use vw_api_acp_model::acp_session::{AcpOptionKind, AcpSessionOptions, AcpSessionSelection};

const CLI_LOCAL_MODEL: &str = "acp-cli-local";

fn supports_source(options: &AcpSessionOptions, source: AcpModelSource) -> bool {
    options.model_source_capabilities.iter().any(|capability| {
        matches!(capability, AcpModelSourceCapability::Supported { source: supported } if *supported == source)
    })
}

fn source_unsupported_reason(
    options: &AcpSessionOptions,
    source: AcpModelSource,
) -> Option<&'static str> {
    options.model_source_capabilities.iter().find_map(|capability| match capability {
        AcpModelSourceCapability::Unsupported { source: rejected, reason }
            if *rejected == source =>
        {
            if *reason == AcpModelSourceRejectionReason::UnsupportedCli
                && source == AcpModelSource::SessionModel
                && options.verified_cli_release.is_some()
            {
                Some("网关当前未提供客户端模型能力，请检查平台和 ACP 安装。")
            } else {
                Some(reason.message())
            }
        }
        _ => None,
    })
}

fn model_source_label(source: AcpModelSource) -> &'static str {
    match source {
        AcpModelSource::SessionModel => "客户端模型",
        AcpModelSource::CliLocal => "智能体原生模型",
    }
}

fn model_source_id(source: AcpModelSource) -> &'static str {
    match source {
        AcpModelSource::SessionModel => "session_model",
        AcpModelSource::CliLocal => "cli_local",
    }
}

impl V3GatewayApp {
    fn model_and_agent_locked(&self) -> bool {
        self.state.session.session_id.is_some()
            && self.state.session.fork_execution_started != Some(false)
            && (!self.pending_first_response
                || matches!(
                    self.state.status.turn_terminal,
                    cli_interaction_model::UiTurnTerminal::Done { .. }
                ))
    }

    fn acp_model_capabilities(&self, backend: &str) -> Result<AcpSessionOptions, String> {
        let client = GatewaySessionClient::new(self.runtime.client().transport().clone());
        block_on_gateway(client.acp_model_source_capabilities(backend))
    }

    fn load_live_acp_options(&mut self, session_id: &str) -> Result<AcpSessionOptions, String> {
        let client = GatewaySessionClient::new(self.runtime.client().transport().clone());
        let directory = self.runtime.directory_value();
        let options =
            block_on_gateway(client.acp_session_options(session_id, directory.as_deref()))?;
        self.state.session_options.sync_acp_options(&options);
        if options.selected_model.is_some() {
            self.state.session_options.acp_model_source = options.acp_model_source;
        }
        let display = GatewayV3Bridge::session_display_data(&self.runtime, &self.state);
        self.widget.set_session_header(display);
        Ok(options)
    }

    fn settings_values(&self) -> SettingsValues {
        SettingsValues {
            model: self.state.session_options.model.clone(),
            acp_model_source: self.state.session_options.acp_model_source,
            delegate_agent: self.state.session_options.delegate_agent.clone(),
            acp_backend: self.state.session_options.acp_backend.clone(),
            full_access_enabled: self.state.session_options.explicit_full_access_enabled(),
            subagent_mode_enabled: self.state.session_options.subagent_mode_enabled(),
            workflow_mode: self.state.session_options.workflow_mode,
            goal_mode: self.state.session_options.goal_mode,
            effort: self.state.session_options.effort,
            fast: self.state.session_options.fast,
            theme: self.state.theme_name.clone(),
            permission_mode: self.state.session_options.permission_mode,
            vim_mode: if self.widget.is_vim_enabled() {
                cli_interaction_model::vim::VimMode::Normal
            } else {
                cli_interaction_model::vim::VimMode::Disabled
            },
        }
    }

    pub(super) fn open_settings(&mut self) {
        let panel = SettingsPanel::for_capabilities(
            self.settings_values(),
            &self.state.session_capabilities,
        );
        let items = panel
            .rows
            .iter()
            .filter_map(|row| {
                let id = match row.key {
                    SettingKey::Model => "model",
                    SettingKey::ModelSource => "source",
                    SettingKey::DelegateAgent => "delegate",
                    SettingKey::AcpBackend => "acp",
                    SettingKey::AcpOptions => "acp_options",
                    SettingKey::FullAccess => "full_access",
                    SettingKey::SubagentMode => "subagents",
                    SettingKey::Vim => "vim",
                    SettingKey::Effort => "effort",
                    SettingKey::Permissions => "permissions",
                    _ => return None,
                };
                let current = if row.key == SettingKey::Model
                    && self.state.session_options.acp_backend.is_some()
                    && self.state.session_options.acp_model_source == AcpModelSource::CliLocal
                {
                    self.state.session_options.native_summary()
                } else if row.key == SettingKey::Effort
                    && self.state.session_options.acp_backend.is_some()
                {
                    self.state
                        .session_options
                        .acp_reasoning_label()
                        .unwrap_or("ACP 会话提供")
                        .to_string()
                } else if row.key == SettingKey::Effort && panel.pending.effort == ReasoningEffort::Auto {
                    self.state.session_capabilities.visible_efforts(panel.pending.model.as_deref())
                        .next().map(effort_id).unwrap_or("—").to_owned()
                } else {
                    panel.value_label(row.key)
                };
                let unavailable_reason = match row.key {
                    SettingKey::Model | SettingKey::Effort | SettingKey::AcpOptions
                        if self.state.session_options.uses_native() =>
                    {
                        None
                    }
                    SettingKey::Model | SettingKey::DelegateAgent | SettingKey::AcpBackend
                        if self.model_and_agent_locked() =>
                    {
                        Some("会话开始后不能切换".to_string())
                    }
                    SettingKey::ModelSource if self.state.session_options.acp_backend.is_none() => {
                        Some("仅在选中 ACP 智能体后可切换模型来源".to_string())
                    }
                    SettingKey::ModelSource if self.model_and_agent_locked() => {
                        Some("会话开始后不能切换".to_string())
                    }
                    SettingKey::Model => None,
                    SettingKey::AcpBackend
                        if self.state.session_options.acp_backend.is_some()
                            || self.state.session_capabilities.delegate_agents.len() > 1
                            || !self.state.session_capabilities.acp_backend_by_agent.is_empty() =>
                    {
                        None
                    }
                    SettingKey::Effort if self.state.session_options.acp_backend.is_some() => self
                        .state
                        .session
                        .session_id
                        .is_none()
                        .then(|| "发送首条消息连接 ACP 会话后可读取与调整".to_string()),
                    SettingKey::AcpOptions if self.state.session_options.acp_backend.is_none() => {
                        Some("仅在选中 ACP 智能体后可查看会话选项".to_string())
                    }
                    SettingKey::AcpOptions if self.state.session.session_id.is_none() => {
                        Some("发送首条消息连接 ACP 会话后可查看与调整".to_string())
                    }
                    _ => row.unavailable_reason.clone(),
                };
                Some(V3SelectionItem {
                    id: id.to_string(),
                    label: row.label.to_string(),
                    description: Some(
                        unavailable_reason.clone().unwrap_or_else(|| format!("当前：{current}")),
                    ),
                    disabled: unavailable_reason.is_some(),
                    disabled_reason: unavailable_reason,
                    ..V3SelectionItem::default()
                })
            })
            .collect();
        self.widget.show_selection_overlay(SETTINGS_SURFACE, "会话设置", items);
    }

    pub(super) fn open_settings_target(&mut self, target: SettingsTarget) {
        match target {
            SettingsTarget::Model => self.open_model_picker(),
            SettingsTarget::ModelSource => self.open_source_picker(),
            SettingsTarget::Effort => self.open_effort_picker(),
            SettingsTarget::Permissions => self.open_permission_picker(),
            SettingsTarget::AcpBackend => self.open_acp_picker(),
            SettingsTarget::AcpOptions => self.open_acp_options_picker(),
            SettingsTarget::DelegateAgent => self.open_delegate_picker(),
            SettingsTarget::FullAccess => self.open_access_picker(),
            SettingsTarget::SubagentMode => self.open_subagent_picker(),
            SettingsTarget::Vim => {
                let enabled = self.widget.is_vim_enabled();
                self.widget.show_selection_overlay(
                    "session_settings_vim",
                    "Vim 编辑（仅当前终端）",
                    vec![
                        setting_item("disabled", "关闭", !enabled),
                        setting_item("enabled", "开启", enabled),
                    ],
                );
            }
        }
    }

    pub(super) fn open_source_picker(&mut self) {
        let Some(backend) = self.state.session_options.acp_backend.as_deref() else {
            push_runner_error(self, "请先通过 /agent 选择 ACP 智能体");
            return;
        };
        let options = match self.acp_model_capabilities(backend) {
            Ok(options) => options,
            Err(error) => {
                push_runner_error(self, error);
                return;
            }
        };
        let locked = self.model_and_agent_locked();
        let current = self.state.session_options.acp_model_source;
        let items = [AcpModelSource::SessionModel, AcpModelSource::CliLocal]
            .into_iter()
            .map(|source| {
                let id = model_source_id(source);
                let label = model_source_label(source);
                let selected = current == source;
                let base_hint = match source {
                    AcpModelSource::SessionModel => "使用当前供应商与客户端模型，无需重复填写密钥",
                    AcpModelSource::CliLocal => "使用执行主机上的 ACP 智能体配置与登录状态",
                };
                let unsupported = source_unsupported_reason(&options, source);
                let supported = supports_source(&options, source);
                let disabled_reason = if let Some(reason) = unsupported {
                    Some(reason.to_string())
                } else if !supported {
                    Some("此智能体暂不支持该模型来源".to_string())
                } else if locked {
                    Some("会话开始后不能切换模型来源，请使用 /new".to_string())
                } else {
                    None
                };
                let description = if let Some(reason) = disabled_reason.as_ref() {
                    if selected { format!("当前值 · {reason}") } else { reason.clone() }
                } else if selected {
                    format!("当前值 · {base_hint}")
                } else {
                    base_hint.to_string()
                };
                V3SelectionItem {
                    id: id.to_string(),
                    label: label.to_string(),
                    description: Some(description),
                    search_value: Some(format!("{id} {label} {base_hint}")),
                    disabled: disabled_reason.is_some(),
                    disabled_reason,
                    is_current: selected,
                    ..V3SelectionItem::default()
                }
            })
            .collect();
        self.widget.show_selection_overlay(SETTINGS_SOURCE_SURFACE, "选择模型来源", items);
    }

    pub(super) fn open_model_picker(&mut self) {
        if self.state.session_options.uses_native() {
            self.open_native(SettingKey::Model, None);
            return;
        }
        if self.model_and_agent_locked() {
            push_runner_error(self, "会话开始后不能切换模型，请使用 /new");
            return;
        }
        let session = &self.state.session_options;
        let capabilities = match session.acp_backend.as_deref() {
            Some(backend) => match self.acp_model_capabilities(backend) {
                Ok(options) => Some(options),
                Err(error) => {
                    push_runner_error(self, error);
                    return;
                }
            },
            None => None,
        };
        let local =
            session.acp_backend.is_some() && session.acp_model_source == AcpModelSource::CliLocal;
        let mut items = Vec::new();
        if let Some(options) = capabilities.as_ref() {
            if supports_source(options, AcpModelSource::CliLocal) {
                let mut item = setting_item(CLI_LOCAL_MODEL, "使用 ACP 智能体模型", local);
                item.description = Some(if local {
                    "当前值 · 使用智能体原生模型与登录状态".to_string()
                } else {
                    "使用智能体原生模型与登录状态".to_string()
                });
                item.search_value = Some(
                    "acp-cli-local cli_local native 使用 ACP 智能体模型 智能体原生模型".to_string(),
                );
                items.push(item);
            } else if let Some(reason) =
                source_unsupported_reason(options, AcpModelSource::CliLocal)
            {
                items.push(V3SelectionItem {
                    id: CLI_LOCAL_MODEL.to_string(),
                    label: "使用 ACP 智能体模型".to_string(),
                    description: Some(reason.to_string()),
                    search_value: Some(
                        "acp-cli-local cli_local native 使用 ACP 智能体模型 智能体原生模型"
                            .to_string(),
                    ),
                    disabled: true,
                    disabled_reason: Some(reason.to_string()),
                    ..V3SelectionItem::default()
                });
            }
        }
        if capabilities
            .as_ref()
            .is_none_or(|options| supports_source(options, AcpModelSource::SessionModel))
        {
            let current = session.model.as_deref();
            items.extend(self.state.session_capabilities.models.iter().map(|model| {
                setting_item(model, model, !local && current == Some(model.as_str()))
            }));
        } else if let Some(reason) = capabilities
            .as_ref()
            .and_then(|options| source_unsupported_reason(options, AcpModelSource::SessionModel))
        {
            items.push(V3SelectionItem {
                id: "session_model_unavailable".to_string(),
                label: "客户端模型不可用".to_string(),
                description: Some(reason.to_string()),
                search_value: Some("client session_model 客户端模型".to_string()),
                disabled: true,
                disabled_reason: Some(reason.to_string()),
                ..V3SelectionItem::default()
            });
        }
        if items.is_empty() {
            push_runner_error(self, "当前智能体没有已确认可用的模型来源");
            return;
        }
        self.widget.show_selection_overlay(SETTINGS_MODEL_SURFACE, "选择模型", items);
    }

    pub(super) fn open_effort_picker(&mut self) {
        if self.state.session_options.uses_native() {
            self.open_native(SettingKey::Effort, None);
            return;
        }
        if self.state.session_options.acp_backend.is_some() {
            let Some(session_id) = self.state.session.session_id.clone() else {
                push_runner_error(
                    self,
                    "ACP 智能体的推理强度需在发送首条消息建立会话连接后读取与调整",
                );
                return;
            };
            let loaded = match self.load_live_acp_options(session_id.as_str()) {
                Ok(loaded) => loaded,
                Err(error) => {
                    push_runner_error(self, error);
                    return;
                }
            };
            let Some(option) = managed_reasoning_effort_option(&loaded.options) else {
                let message = if !loaded.connected {
                    "ACP 会话当前未连接，发送消息建立连接后可读取后端支持的推理强度"
                } else {
                    "当前 ACP 智能体未声明可调整的推理强度选项"
                };
                push_runner_error(self, message);
                return;
            };
            let AcpOptionKind::Config { id: ref config_id } = option.kind else {
                push_runner_error(self, "当前 ACP 智能体未声明可调整的推理强度选项");
                return;
            };
            let items: Vec<_> = option
                .choices
                .iter()
                .filter(|choice| visible_effort_id(&choice.id))
                .map(|choice| {
                    let selected = choice.id == option.current;
                    let label = if choice.name.eq_ignore_ascii_case(&choice.id) {
                        choice.name.clone()
                    } else {
                        format!("{} ({})", choice.name, choice.id)
                    };
                    let mut item = setting_item(
                        &encode_acp_option_selection(config_id, &choice.id),
                        &label,
                        selected,
                    );
                    item.search_value = Some(format!("{} {}", choice.id, choice.name));
                    item
                })
                .collect();
            if items.is_empty() {
                push_runner_error(self, "当前 ACP 智能体未声明可调整的推理强度选项");
                return;
            }
            self.widget.show_selection_overlay(
                SETTINGS_ACP_OPTIONS_SURFACE,
                format!("选择{}（ACP）", option.name),
                items,
            );
            return;
        }
        let efforts = self.state.session_capabilities
            .visible_efforts(self.state.session_options.model.as_deref()).collect::<Vec<_>>();
        let Some(&lowest) = efforts.first() else {
            push_runner_error(self, "当前 provider 没有声明推理强度能力");
            return;
        };
        let current = match self.state.session_options.effort {
            ReasoningEffort::Auto => lowest,
            effort => effort,
        };
        let items = efforts.into_iter()
            .map(|effort| {
                let id = effort_id(effort);
                setting_item(id, id, effort == current)
            })
            .collect();
        self.widget.show_selection_overlay(SETTINGS_EFFORT_SURFACE, "选择推理强度", items);
    }

    pub(super) fn open_acp_options_picker(&mut self) {
        if self.state.session_options.uses_native() {
            self.open_native(SettingKey::AcpOptions, None);
            return;
        }
        if self.state.session_options.acp_backend.is_none() {
            push_runner_error(self, "请先通过 /agent 选择 ACP 智能体");
            return;
        }
        let Some(session_id) = self.state.session.session_id.clone() else {
            push_runner_error(self, "ACP 会话选项需在发送首条消息建立会话连接后读取与调整");
            return;
        };
        let loaded = match self.load_live_acp_options(session_id.as_str()) {
            Ok(loaded) => loaded,
            Err(error) => {
                push_runner_error(self, error);
                return;
            }
        };
        let mut items = Vec::new();
        for option in &loaded.options {
            let AcpOptionKind::Config { id: ref config_id } = option.kind else {
                continue;
            };
            if config_id == "model"
                || option.choices.is_empty()
                || managed_reasoning_effort_option(&loaded.options) == Some(option)
            {
                continue;
            }
            for choice in &option.choices {
                let selected = option.current == choice.id;
                let label = format!("{} · {}", option.name, choice.name);
                let mut item = setting_item(
                    &encode_acp_option_selection(config_id, &choice.id),
                    &label,
                    selected,
                );
                item.search_value =
                    Some(format!("{config_id} {} {} {}", option.name, choice.id, choice.name));
                items.push(item);
            }
        }
        if items.is_empty() {
            let hint = if !loaded.connected {
                "ACP 会话当前未连接，连接会话后可读取后端支持的选项"
            } else {
                "当前 ACP 会话没有可调整的选项"
            };
            push_runner_error(self, hint);
            return;
        }
        self.widget.show_selection_overlay(SETTINGS_ACP_OPTIONS_SURFACE, "ACP 会话选项", items);
    }

    pub(super) fn open_permission_picker(&mut self) {
        let current = self.state.session_options.permission_mode;
        let items = self
            .state
            .session_capabilities
            .permission_modes
            .iter()
            .copied()
            .map(|mode| {
                let id = permission_mode_id(mode);
                setting_item(id, id, mode == current)
            })
            .collect();
        self.widget.show_selection_overlay(SETTINGS_PERMISSION_SURFACE, "选择权限模式", items);
    }

    pub(super) fn open_acp_picker(&mut self) {
        let locked = self.model_and_agent_locked();
        let lock_reason = locked.then(|| "会话开始后不能切换智能体，请使用 /new".to_string());
        let current = self.state.session_options.acp_backend.as_deref();
        let capabilities = &self.state.session_capabilities;
        let delegate = self.state.session_options.delegate_agent.as_deref();
        let mut items: Vec<_> = capabilities
            .acp_backends
            .iter()
            .map(|backend| {
                let id = backend.key.as_deref().unwrap_or("default");
                let selected = match backend.key.as_deref() {
                    None => current.is_none() && delegate.is_none(),
                    Some(backend_key) => {
                        current == Some(backend_key)
                            && delegate
                                .is_none_or(|key| key.strip_prefix("acp-") == Some(backend_key))
                    }
                };
                let label = match backend.key.as_deref() {
                    Some(key) if !backend.label.eq_ignore_ascii_case(key) => {
                        format!("{} ({key})", backend.label)
                    }
                    _ => backend.label.clone(),
                };
                let detail = match backend.key.as_deref() {
                    None => capabilities.agent_descriptions.get("main").map_or_else(
                        || "识矩原生主智能体（main）".to_string(),
                        |desc| format!("识矩原生 · {desc}"),
                    ),
                    Some(_) => "ACP 智能体".to_string(),
                };
                let description = if let Some(reason) = lock_reason.as_ref() {
                    if selected { format!("当前值 · {reason}") } else { reason.clone() }
                } else if selected {
                    format!("当前值 · {detail}")
                } else {
                    detail.clone()
                };
                V3SelectionItem {
                    id: id.to_string(),
                    label,
                    description: Some(description),
                    search_value: Some(format!("{id} {} {detail} main native acp", backend.label)),
                    disabled: lock_reason.is_some(),
                    disabled_reason: lock_reason.clone(),
                    is_current: selected,
                    ..V3SelectionItem::default()
                }
            })
            .collect();
        items.extend(capabilities.delegate_agents.iter().filter_map(|agent| {
            let key = agent.key.as_deref()?;
            if let Some(backend) = capabilities.acp_backend_by_agent.get(key)
                && key.strip_prefix("acp-") == Some(backend.as_str())
                && capabilities.acp_backends.iter().any(|entry| entry.key.as_ref() == Some(backend))
            {
                return None;
            }
            let selected = delegate == Some(key);
            let label = if agent.label.eq_ignore_ascii_case(key) {
                agent.label.clone()
            } else {
                format!("{} ({key})", agent.label)
            };
            let runtime_tag = capabilities
                .acp_backend_by_agent
                .get(key)
                .map_or_else(|| "识矩原生".to_string(), |backend| format!("ACP · {backend}"));
            let detail = capabilities
                .agent_descriptions
                .get(key)
                .map_or_else(|| runtime_tag.clone(), |desc| format!("{runtime_tag} · {desc}"));
            let description = if let Some(reason) = lock_reason.as_ref() {
                if selected { format!("当前值 · {reason}") } else { reason.clone() }
            } else if selected {
                format!("当前值 · {detail}")
            } else {
                detail.clone()
            };
            Some(V3SelectionItem {
                id: format!("profile:{key}"),
                label,
                description: Some(description),
                search_value: Some(format!("{key} {} {detail}", agent.label)),
                disabled: lock_reason.is_some(),
                disabled_reason: lock_reason.clone(),
                is_current: selected,
                ..V3SelectionItem::default()
            })
        }));
        self.widget.show_selection_overlay(SETTINGS_ACP_SURFACE, "选择智能体", items);
    }

    fn open_delegate_picker(&mut self) {
        let current = self.state.session_options.delegate_agent.as_deref();
        let items = self
            .state
            .session_capabilities
            .delegate_agents
            .iter()
            .map(|agent| {
                let id = agent.key.as_deref().unwrap_or("main");
                setting_item(id, agent.label.as_str(), current == agent.key.as_deref())
            })
            .collect();
        self.widget.show_selection_overlay(SETTINGS_DELEGATE_SURFACE, "选择委托 Agent", items);
    }

    fn open_access_picker(&mut self) {
        let full = self.state.session_options.full_access_enabled();
        self.widget.show_selection_overlay(
            SETTINGS_ACCESS_SURFACE,
            "选择访问范围",
            vec![
                setting_item("standard", "工作区写入", !full),
                setting_item("full", "完整访问（危险）", full),
            ],
        );
    }

    fn open_subagent_picker(&mut self) {
        let enabled = self.state.session_options.subagent_mode_enabled();
        self.widget.show_selection_overlay(
            SETTINGS_SUBAGENT_SURFACE,
            "选择子智能体模式",
            vec![
                setting_item("disabled", "关闭", !enabled),
                setting_item("enabled", "开启", enabled),
            ],
        );
    }

    pub(super) fn apply_model(&mut self, model: String) {
        if self.state.session_options.uses_native() && model == CLI_LOCAL_MODEL {
            self.open_model_picker();
            return;
        }
        if self.model_and_agent_locked() {
            push_runner_error(self, "会话开始后不能切换模型，请使用 /new");
            return;
        }
        let mut values = self.settings_values();
        let source = if model == CLI_LOCAL_MODEL {
            AcpModelSource::CliLocal
        } else {
            values.model = Some(model);
            AcpModelSource::SessionModel
        };
        if let Err(error) = self
            .validate_settings_values(&values)
            .and_then(|()| self.confirm_model_source(&values, source))
        {
            push_runner_error(self, error);
            return;
        }
        if !self
            .state
            .session_capabilities
            .efforts_for_model(values.model.as_deref())
            .contains(&values.effort)
        {
            values.effort = ReasoningEffort::Auto;
        }
        self.state.session_options.model = values.model;
        self.state.status.model_name.clone_from(&self.state.session_options.model);
        self.state.session_options.effort = values.effort;
        self.state.session_options.acp_model_source = source;
        if self.state.session_options.acp_backend.is_some() {
            self.state.session_options.acp_session_mode =
                cli_interaction_model::session_mode::AcpSessionMode::ForceNew;
            self.state.session_options.reset_acp_options();
        }
        self.show_settings_updated();
    }

    pub(super) fn apply_model_source(&mut self, source: AcpModelSource) {
        if self.model_and_agent_locked() {
            push_runner_error(self, "会话开始后不能切换模型来源，请使用 /new");
            return;
        }
        if self.state.session_options.acp_backend.is_none() {
            push_runner_error(self, "请先选择 ACP 智能体");
            return;
        }
        let mut values = self.settings_values();
        if source == AcpModelSource::CliLocal && self.state.session_options.uses_native() {
            return;
        }
        if source == AcpModelSource::SessionModel && values.model.is_none() {
            values.model = self.state.session_capabilities.models.first().cloned();
            if values.model.is_none() {
                push_runner_error(
                    self,
                    "当前没有可用的客户端模型，请先连接供应商或切换到智能体原生模型",
                );
                return;
            }
        }
        if let Err(error) = self
            .validate_settings_values(&values)
            .and_then(|()| self.confirm_model_source(&values, source))
        {
            push_runner_error(self, error);
            return;
        }
        self.state.session_options.model = values.model;
        self.state.status.model_name.clone_from(&self.state.session_options.model);
        self.state.session_options.acp_model_source = source;
        self.state.session_options.acp_session_mode =
            cli_interaction_model::session_mode::AcpSessionMode::ForceNew;
        self.state.session_options.reset_acp_options();
        self.show_settings_updated();
    }

    fn confirm_model_source(
        &self,
        values: &SettingsValues,
        source: AcpModelSource,
    ) -> Result<(), String> {
        let Some(backend) = values.acp_backend.as_deref() else {
            return if source == AcpModelSource::SessionModel {
                Ok(())
            } else {
                Err("请先选择 ACP 智能体".to_string())
            };
        };
        if self.state.session.fork_execution_started == Some(false)
            && let Some(session_id) = self.state.session.session_id.as_deref()
        {
            let update = AcpModelSourceUpdate {
                agent: backend.to_owned(),
                selection: AcpSessionModelSelection {
                    source,
                    provider_id: None,
                    model: if source == AcpModelSource::SessionModel {
                        values.model.clone()
                    } else {
                        None
                    },
                },
            };
            let client = GatewaySessionClient::new(self.runtime.client().transport().clone());
            let directory = self.runtime.directory_value();
            let options = block_on_gateway(client.acp_session_model_source(
                session_id,
                directory.as_deref(),
                &update,
            ))?;
            if options.acp_model_source != source {
                return Err("Gateway 未确认所选模型来源".to_string());
            }
        } else {
            let capabilities = self.acp_model_capabilities(backend)?;
            if let Some(reason) = source_unsupported_reason(&capabilities, source) {
                return Err(reason.to_string());
            }
            if !supports_source(&capabilities, source) {
                return Err("此智能体不支持所选模型来源".to_string());
            }
        }
        Ok(())
    }

    pub(super) fn apply_effort(&mut self, effort: ReasoningEffort) {
        if self.state.session_options.acp_backend.is_some() {
            self.apply_effort_query(effort_id(effort).to_string());
            return;
        }
        let mut values = self.settings_values();
        values.effort = effort;
        self.apply_settings_or_report(values);
    }

    pub(super) fn apply_effort_query(&mut self, query: String) {
        if self.state.session_options.uses_native() {
            self.open_native(SettingKey::Effort, Some(&query));
            return;
        }
        if self.state.session_options.acp_backend.is_none() {
            match parse_effort(&query) {
                Ok(effort) => self.apply_effort(effort),
                Err(error) => push_runner_error(self, error),
            }
            return;
        }
        let Some(session_id) = self.state.session.session_id.clone() else {
            push_runner_error(self, "ACP 智能体的推理强度需在发送首条消息建立会话连接后读取与调整");
            return;
        };
        let loaded = match self.load_live_acp_options(session_id.as_str()) {
            Ok(loaded) => loaded,
            Err(error) => {
                push_runner_error(self, error);
                return;
            }
        };
        let Some(option) = managed_reasoning_effort_option(&loaded.options) else {
            let message = if !loaded.connected {
                "ACP 会话当前未连接，发送消息建立连接后可读取后端支持的推理强度"
            } else {
                "当前 ACP 智能体未声明可调整的推理强度选项"
            };
            push_runner_error(self, message);
            return;
        };
        let AcpOptionKind::Config { id: ref config_id } = option.kind else {
            push_runner_error(self, "当前 ACP 智能体未声明可调整的推理强度选项");
            return;
        };
        let trimmed = query.trim();
        let Some(choice) = option.choices.iter().find(|choice| {
            choice.id.eq_ignore_ascii_case(trimmed) || choice.name.eq_ignore_ascii_case(trimmed)
        }) else {
            let available = option
                .choices
                .iter()
                .map(|choice| choice.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            push_runner_error(
                self,
                format!("当前 ACP 智能体未声明推理强度 {trimmed}（可选：{available}）"),
            );
            return;
        };
        self.apply_acp_session_option(config_id.clone(), choice.id.clone());
    }

    pub(super) fn apply_acp_session_option(&mut self, config_id: String, value: String) {
        if self.state.session_options.acp_backend.is_none() {
            push_runner_error(self, "请先选择 ACP 智能体");
            return;
        }
        if self.state.session_options.uses_native() {
            push_runner_error(self, "请重新打开原生选项");
            return;
        }
        if config_id == "model" {
            push_runner_error(self, "会话开始后不能切换模型，请使用 /new");
            return;
        }
        let Some(session_id) = self.state.session.session_id.clone() else {
            push_runner_error(self, "ACP 会话选项需在发送首条消息建立会话连接后调整");
            return;
        };
        if self.state.session_options.acp_options.is_empty()
            && let Err(error) = self.load_live_acp_options(session_id.as_str())
        {
            push_runner_error(self, error);
            return;
        }
        let advertised = self.state.session_options.acp_options.iter().any(|option| {
            matches!(&option.kind, AcpOptionKind::Config { id } if id == &config_id)
                && option.choices.iter().any(|choice| choice.id == value)
        });
        if !advertised {
            push_runner_error(self, format!("当前 ACP 会话未声明选项 {config_id}={value}"));
            return;
        }
        let selection =
            AcpSessionSelection { kind: AcpOptionKind::Config { id: config_id }, value };
        let client = GatewaySessionClient::new(self.runtime.client().transport().clone());
        let directory = self.runtime.directory_value();
        let confirmed = match block_on_gateway(client.acp_session_select(
            session_id.as_str(),
            directory.as_deref(),
            &selection,
        )) {
            Ok(confirmed) => confirmed,
            Err(error) => {
                push_runner_error(self, error);
                return;
            }
        };
        self.state.session_options.sync_acp_options(&confirmed);
        if confirmed.selected_model.is_some() {
            self.state.session_options.acp_model_source = confirmed.acp_model_source;
        }
        let display = GatewayV3Bridge::session_display_data(&self.runtime, &self.state);
        self.widget.set_session_header(display);
        self.widget.push_history(V3DisplayEvent::System {
            text: "ACP 会话选项已更新。".to_string(),
        });
    }

    pub(super) fn apply_agent_query(&mut self, query: String) {
        if self.model_and_agent_locked() {
            push_runner_error(self, "会话开始后不能切换智能体，请使用 /new");
            return;
        }
        let trimmed = query.trim();
        if matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "default" | "main" | "native" | "原生智能体" | "主智能体"
        ) {
            self.apply_acp_backend(None);
            return;
        }
        if let Some(profile_key) = trimmed.strip_prefix("profile:") {
            let profile_key = profile_key.trim();
            if profile_key.is_empty() {
                push_runner_error(self, "智能体 profile 标识不能为空");
            } else {
                self.apply_delegate_agent(Some(profile_key.to_string()));
            }
            return;
        }
        let capabilities = &self.state.session_capabilities;
        if let Some(backend_key) = capabilities.acp_backends.iter().find_map(|entry| {
            let key = entry.key.as_deref()?;
            (key.eq_ignore_ascii_case(trimmed)
                || entry.label.eq_ignore_ascii_case(trimmed)
                || trimmed
                    .strip_prefix("acp-")
                    .is_some_and(|stripped| stripped.eq_ignore_ascii_case(key)))
            .then(|| key.to_string())
        }) {
            self.apply_acp_backend(Some(backend_key));
            return;
        }
        if let Some(agent_key) = capabilities.delegate_agents.iter().find_map(|entry| {
            let key = entry.key.as_deref()?;
            (key.eq_ignore_ascii_case(trimmed) || entry.label.eq_ignore_ascii_case(trimmed))
                .then(|| key.to_string())
        }) {
            self.apply_delegate_agent(Some(agent_key));
            return;
        }
        push_runner_error(
            self,
            format!("未找到匹配的智能体：{trimmed}（可使用 /agents 搜索可用智能体）"),
        );
    }

    pub(super) fn apply_permission_mode(&mut self, mode: PermissionMode) {
        let mut values = self.settings_values();
        values.permission_mode = mode;
        self.apply_settings_or_report(values);
    }

    pub(super) fn apply_acp_backend(&mut self, backend: Option<String>) {
        let mut values = self.settings_values();
        if values.acp_backend == backend
            && values
                .delegate_agent
                .as_deref()
                .is_none_or(|key| key.strip_prefix("acp-") == backend.as_deref())
        {
            return;
        }
        values.acp_backend = backend;
        values.delegate_agent = None;
        self.apply_settings_or_report(values);
    }

    pub(super) fn apply_delegate_agent(&mut self, agent: Option<String>) {
        let mut values = self.settings_values();
        values.acp_backend = agent
            .as_ref()
            .and_then(|key| self.state.session_capabilities.acp_backend_by_agent.get(key).cloned());
        values.delegate_agent = agent;
        self.apply_settings_or_report(values);
    }

    pub(super) fn apply_full_access(&mut self, enabled: bool) {
        let mut values = self.settings_values();
        values.full_access_enabled = enabled;
        self.apply_settings_or_report(values);
    }

    pub(super) fn apply_subagent_mode(&mut self, enabled: bool) {
        let mut values = self.settings_values();
        values.subagent_mode_enabled = enabled;
        self.apply_settings_or_report(values);
    }

    fn apply_settings_or_report(&mut self, values: SettingsValues) {
        if let Err(error) = self.apply_settings_values(values, false) {
            push_runner_error(self, error);
        }
    }

    pub(super) fn apply_settings_values(
        &mut self,
        values: SettingsValues,
        dangerous_confirmed: bool,
    ) -> Result<(), String> {
        self.validate_settings_values(&values)?;
        let agent_changed = values.acp_backend != self.state.session_options.acp_backend
            || values.delegate_agent != self.state.session_options.delegate_agent;
        if self.model_and_agent_locked()
            && (agent_changed || values.model != self.state.session_options.model)
        {
            return Err("会话开始后不能切换模型或智能体，请使用 /new".to_string());
        }
        let enables_full_access =
            values.full_access_enabled && !self.state.session_options.full_access_enabled();
        let enables_bypass = values.permission_mode == PermissionMode::Bypass
            && !(self.state.session_options.permission_mode == PermissionMode::Bypass
                && self.state.session_options.bypass_confirmed);
        if !dangerous_confirmed && (enables_full_access || enables_bypass) {
            let mut risks = Vec::new();
            if enables_full_access {
                risks.push("完整文件系统与命令访问");
            }
            if enables_bypass {
                risks.push("绕过常规权限模式");
            }
            self.push_session_confirmation(UiConfirmOverlay {
                request_id: "settings-confirm:apply".to_string(),
                title: "确认危险会话设置".to_string(),
                body: format!("将为后续请求启用：{}。当前请求不会被修改。", risks.join("、")),
                confirm_label: "确认启用".to_string(),
                cancel_label: "保持安全设置".to_string(),
                destructive: true,
                intent: UiConfirmIntent::ApplySessionSettings { values: Box::new(values) },
            });
            return Ok(());
        }

        let source = match (agent_changed, values.acp_backend.as_deref()) {
            (true, Some(backend)) => {
                let options = self.acp_model_capabilities(backend)?;
                if !supports_source(&options, options.acp_model_source) {
                    return Err("此智能体没有已确认可用的模型来源".to_string());
                }
                options.acp_model_source
            }
            (true, None) => AcpModelSource::SessionModel,
            (false, _) => self.state.session_options.acp_model_source,
        };
        self.widget
            .set_vim_enabled(values.vim_mode != cli_interaction_model::vim::VimMode::Disabled);
        self.state.session_options.model.clone_from(&values.model);
        self.state.status.model_name.clone_from(&values.model);
        self.state.session_options.effort = values.effort;
        self.state.session_options.delegate_agent.clone_from(&values.delegate_agent);
        self.state.session_options.select_acp_backend(values.acp_backend.clone());
        self.state.session_options.acp_model_source = source;
        if agent_changed {
            self.state.session_options.reset_acp_options();
        }
        if agent_changed && values.acp_backend.is_some() {
            self.state.session_options.acp_session_mode =
                cli_interaction_model::session_mode::AcpSessionMode::ForceNew;
            self.state.session_options.effort = ReasoningEffort::Auto;
        }
        self.state.session_options.set_full_access(values.full_access_enabled);
        self.state.session_options.set_subagent_mode(values.subagent_mode_enabled);
        self.state.session_options.set_permission_mode(values.permission_mode, dangerous_confirmed);
        self.show_settings_updated();
        Ok(())
    }

    fn show_settings_updated(&mut self) {
        let display = GatewayV3Bridge::session_display_data(&self.runtime, &self.state);
        self.widget.set_session_header(display);
        self.widget.push_history(V3DisplayEvent::System {
            text: "会话设置已更新，将从下一条请求开始生效。".to_string(),
        });
    }

    fn validate_settings_values(&self, values: &SettingsValues) -> Result<(), String> {
        let capabilities = &self.state.session_capabilities;
        if values.model != self.state.session_options.model
            && let Some(model) = values.model.as_ref()
            && !capabilities.models.iter().any(|candidate| candidate == model)
        {
            return Err(format!("Gateway 未声明模型能力：{model}"));
        }
        if values.effort != self.state.session_options.effort
            && values.effort != ReasoningEffort::Auto
            && !capabilities.efforts_for_model(values.model.as_deref()).contains(&values.effort)
        {
            return Err(format!("Gateway 未声明推理强度：{}", effort_id(values.effort)));
        }
        if values.permission_mode != self.state.session_options.permission_mode
            && !capabilities.permission_modes.contains(&values.permission_mode)
        {
            return Err(format!(
                "Gateway 未声明权限模式：{}",
                permission_mode_id(values.permission_mode)
            ));
        }
        if values.full_access_enabled
            && !self.state.session_options.explicit_full_access_enabled()
            && !capabilities.permission_modes.contains(&PermissionMode::Bypass)
        {
            return Err("Gateway 安全配置未声明完整访问能力".to_string());
        }
        if values.acp_backend != self.state.session_options.acp_backend
            && !capabilities
                .acp_backends
                .iter()
                .any(|candidate| candidate.key == values.acp_backend)
            && !values.delegate_agent.as_ref().is_some_and(|key| {
                capabilities.acp_backend_by_agent.get(key) == values.acp_backend.as_ref()
            })
        {
            return Err("Gateway 未声明所选 ACP 后端".to_string());
        }
        if values.delegate_agent != self.state.session_options.delegate_agent
            && !capabilities
                .delegate_agents
                .iter()
                .any(|candidate| candidate.key == values.delegate_agent)
        {
            return Err("Gateway 配置未声明所选委托 Agent".to_string());
        }
        Ok(())
    }
}
