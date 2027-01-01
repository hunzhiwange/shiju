use super::*;
use vw_api_acp_model::native_options::*;

fn choices(option: &AcpNativeOption) -> Vec<(String, AcpNativeValue, bool)> {
    match &option.kind {
        AcpNativeKind::Boolean => [true, false]
            .into_iter()
            .map(|v| (v.to_string(), AcpNativeValue::Boolean(v), false))
            .collect(),
        AcpNativeKind::Select(values) => values
            .iter()
            .map(|v| {
                let name = if let Some(group) = &v.group {
                    format!("{} / {}", group.name, v.name)
                } else {
                    v.name.clone()
                };
                (name, AcpNativeValue::Select(v.id.clone()), v.unavailable)
            })
            .collect(),
        AcpNativeKind::Unsupported(_) => Vec::new(),
    }
}

impl V3GatewayApp {
    fn fetch_native(
        &self,
        update: Option<AcpNativeSessionUpdate>,
    ) -> Result<AcpNativeCatalog, String> {
        let session = &self.state.session_options;
        let backend = session
            .acp_backend
            .as_deref()
            .filter(|_| session.uses_native())
            .ok_or("请先选择智能体原生模型")?;
        let client = self.runtime.client();
        let response = if self.model_and_agent_locked() {
            let id = self.state.session.session_id.as_deref().ok_or("请先连接会话")?;
            let directory = self.runtime.directory_value();
            match update {
                Some(update) => {
                    block_on_gateway(client.acp_native_update(id, directory.as_deref(), &update))
                }
                None => block_on_gateway(client.acp_native_options(id, directory.as_deref())),
            }
        } else {
            let project =
                self.runtime.resolve_project_directory_blocking(self.runtime.directory(), false)?;
            let draft = AcpNativeDraft {
                project_id: project.id.as_ref().to_owned(),
                agent: session.delegate_agent.clone().unwrap_or_else(|| format!("acp-{backend}")),
            };
            let intent = match update {
                Some(AcpNativeSessionUpdate::Set { acp_native_selection }) => {
                    Some(acp_native_selection)
                }
                Some(AcpNativeSessionUpdate::Clear) => None,
                None => session.acp_native_selection.clone(),
            };
            let request = match intent {
                Some(acp_native_selection) => {
                    AcpNativeDraftRequest::Preview { draft, acp_native_selection }
                }
                None => AcpNativeDraftRequest::Query(draft),
            };
            block_on_gateway(
                client.acp_native_draft(&super::super::next_stream_request_id(), &request),
            )
        }
        .map_err(|_| "无法读取 ACP 原生选项，请重试")?;
        match response {
            AcpNativeResponse::Catalog(catalog) if catalog.backend == backend => Ok(catalog),
            AcpNativeResponse::NoCapability => {
                Err("智能体没有声明原生选项，将跟随智能体默认".into())
            }
            AcpNativeResponse::Failed(
                AcpNativeError::ConnectionRequired | AcpNativeError::PreviewUnavailable,
            ) => Err("请先发送消息连接 ACP 会话".into()),
            AcpNativeResponse::Failed(AcpNativeError::LoginRequired) => {
                Err("请先登录 ACP 智能体".into())
            }
            AcpNativeResponse::Failed(error) => {
                Err(format!("ACP 原生选项不可用（{error}），请重试或重选"))
            }
            _ => Err("ACP 后端已变更，请重选".into()),
        }
    }

    fn sync_native(
        &mut self,
        mut catalog: AcpNativeCatalog,
        selection: Option<AcpNativeSelection>,
    ) -> Result<(), String> {
        if let Some(intent) = &selection {
            catalog.validate_picker_selection(intent).map_err(|_| "原生选项失效，请重选")?;
            for entry in &intent.values {
                let option = catalog
                    .options
                    .iter_mut()
                    .find(|o| o.address == entry.address)
                    .ok_or("原生选项失效，请重选")?;
                if option.current.as_ref() != Some(&entry.value)
                    || option.state == AcpNativeState::Invalidated
                {
                    return Err("智能体未确认此选项，请重选".into());
                }
                if !self.model_and_agent_locked() {
                    option.state = AcpNativeState::Pending;
                }
            }
        }
        if self.model_and_agent_locked() {
            self.state.session_options.restore_native(catalog);
        } else {
            if selection.is_some() {
                self.state.session_options.acp_session_mode =
                    cli_interaction_model::session_mode::AcpSessionMode::ForceNew;
            }
            self.state.session_options.native_catalog = Some(catalog);
            self.state.session_options.acp_native_selection = selection;
        }
        self.widget
            .set_session_header(GatewayV3Bridge::session_display_data(&self.runtime, &self.state));
        Ok(())
    }

    pub(in crate::app) fn refresh_native(&mut self) -> Result<(), String> {
        let catalog = self.fetch_native(None)?;
        let intent = if self.model_and_agent_locked() {
            None
        } else {
            self.state.session_options.acp_native_selection.clone()
        };
        self.sync_native(catalog, intent)
    }

    pub(super) fn open_native(&mut self, target: SettingKey, query: Option<&str>) {
        let reset = |selected| setting_item("native:null", "全部跟随智能体默认", selected);
        if let Err(error) = self.refresh_native() {
            push_runner_error(self, error);
            if target != SettingKey::Effort && self.state.session_options.acp_native_selection.is_some() {
                self.widget.show_selection_overlay(
                    SETTINGS_ACP_OPTIONS_SURFACE,
                    "ACP 原生选项",
                    vec![reset(false)],
                );
            }
            return;
        }
        let session = &self.state.session_options;
        let Some(catalog) = session.native_catalog.as_ref() else { return };
        let mut items = Vec::new();
        let mut matches = Vec::new();
        for option in &catalog.options {
            let section = match option.category.as_deref() {
                Some("model") => SettingKey::Model,
                Some("thought_level") => SettingKey::Effort,
                _ => SettingKey::AcpOptions,
            };
            if target != section {
                continue;
            }
            if let Some(reason) = option.read_only {
                let mut item =
                    setting_item(&format!("readonly:{}", items.len()), &option.name, false);
                item.disabled = true;
                item.disabled_reason = Some(format!("只读（{reason:?}）"));
                item.description = item.disabled_reason.clone();
                items.push(item);
                continue;
            }
            for (label, value, unavailable) in choices(option) {
                let raw = match &value {
                    AcpNativeValue::Select(s) => s.clone(),
                    AcpNativeValue::Boolean(v) => v.to_string(),
                };
                if target == SettingKey::Effort && !super::visible_effort_id(&raw) {
                    continue;
                }
                let entry = AcpNativeEntry { address: option.address.clone(), value };
                if let Some(query) = query {
                    if !unavailable && (query == raw.as_str() || label.eq_ignore_ascii_case(query)) {
                        matches.push(entry);
                    }
                    continue;
                }
                let selected = option.current.as_ref() == Some(&entry.value);
                let id = format!("native:{}", serde_json::json!(entry));
                let mut item = setting_item(&id, &format!("{} · {label}", option.name), selected);
                item.search_value = Some(format!("{} {label} {raw}", option.name));
                if unavailable {
                    item.disabled = true;
                    item.disabled_reason = Some("当前会话不可用".into());
                    item.description = item.disabled_reason.clone();
                } else if selected {
                    let explicit = session
                        .acp_native_selection
                        .as_ref()
                        .is_some_and(|s| s.values.contains(&entry));
                    let state = if explicit || target == SettingKey::Effort { "已选择" } else { "智能体默认" };
                    item.description =
                        Some(if label == raw { state.into() } else { format!("{state} · {raw}") });
                } else if label != raw {
                    item.description = Some(raw);
                }
                items.push(item);
            }
        }
        if query.is_some() {
            if matches.len() == 1 {
                self.apply_native_option(matches.pop());
            } else {
                push_runner_error(self, "未找到唯一的推理强度，请使用 /effort 选择");
            }
            return;
        }
        if items.is_empty() {
            push_runner_error(
                self,
                match target {
                    SettingKey::Effort => "当前智能体未声明推理强度",
                    SettingKey::Model => "当前智能体未声明模型选项",
                    _ => "当前智能体未声明其他选项",
                },
            );
            if target != SettingKey::Model
                || self.state.session_options.acp_native_selection.is_none()
            {
                return;
            }
        }
        if target == SettingKey::Model {
            items.insert(0, reset(self.state.session_options.acp_native_selection.is_none()));
        }
        self.widget.show_selection_overlay(SETTINGS_ACP_OPTIONS_SURFACE, "ACP 原生选项", items);
    }

    pub(in crate::app) fn apply_native_option(&mut self, entry: Option<AcpNativeEntry>) {
        if let Err(err) = self.commit_native(entry) {
            push_runner_error(self, err);
        }
    }

    fn commit_native(&mut self, entry: Option<AcpNativeEntry>) -> Result<(), String> {
        let session = &self.state.session_options;
        if !session.uses_native() {
            return Err("请先选择智能体原生模型".into());
        }
        let selection = if let Some(entry) = entry {
            let catalog = session.native_catalog.as_ref().ok_or("请重新打开原生选项")?;
            let option = catalog
                .options
                .iter()
                .find(|o| o.address == entry.address)
                .ok_or("选项失效，请重选")?;
            let mut values =
                session.acp_native_selection.as_ref().map(|s| s.values.clone()).unwrap_or_default();
            if option.category.as_deref() == Some("model")
                && option.current.as_ref() != Some(&entry.value)
            {
                // Dependent choices belong to the previous model. Replace the
                // catalog from the model-only response before offering them again.
                values.clear();
            }
            values.retain(|old| old.address != entry.address);
            values.push(entry);
            let intent = AcpNativeSelection { backend: catalog.backend.clone(), values };
            catalog.validate_picker_selection(&intent).map_err(|_| "选项不可写或已失效，请重选")?;
            Some(intent)
        } else {
            None
        };
        if selection.is_none() && !self.model_and_agent_locked() {
            self.state.session_options.reset_acp_options();
            self.show_settings_updated();
            return Ok(());
        }
        let update = match &selection {
            Some(s) => AcpNativeSessionUpdate::Set { acp_native_selection: s.clone() },
            None => AcpNativeSessionUpdate::Clear,
        };
        let catalog = self.fetch_native(Some(update))?;
        self.sync_native(catalog, selection)?;
        self.show_settings_updated();
        Ok(())
    }
}
