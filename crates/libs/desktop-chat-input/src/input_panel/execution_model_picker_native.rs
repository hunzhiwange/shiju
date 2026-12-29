use super::{Action, Picker, focus, focusable_trigger};
use crate::input_panel::{acp_options::model_source_option, model_views};
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::{
    Element, Length,
    widget::{column, row, text},
};
use vw_api_acp_model::native_options::*;

pub use desktop_session::message::chat::native::{Native, NativeAction, NativeRequest, is_model};

impl Picker {
    pub fn for_chat(native: &Native, query: &str) -> Self {
        Self { native: native.clone(), query: query.into(), ..Self::default() }
    }

    pub fn acp_native_selection(&self) -> Option<&AcpNativeSelection> {
        self.native.acp_native_selection()
    }

    pub fn native_catalog(&self) -> Option<&AcpNativeCatalog> {
        self.native.native_catalog()
    }

    pub fn restore_native(&mut self, selection: Option<AcpNativeSelection>) {
        self.native.restore_native(selection);
    }

    pub fn take_native_request(&mut self) -> Option<NativeRequest> {
        self.native.take_native_request()
    }

    pub fn native_error(&self) -> Option<AcpNativeError> {
        self.native.native_error()
    }

    pub fn native_pending(&self) -> bool {
        self.native.native_pending()
    }

    pub fn invalidate_native(&mut self) {
        self.native.invalidate_native();
    }

    pub fn apply_native_response(&mut self, generation: u64, response: AcpNativeResponse) -> bool {
        self.native.apply_native_response(generation, response)
    }
}

// Catalog validation rejects control characters. Also strip bidi overrides
// from presentation strings without changing the original protocol values.
fn display(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect()
}

fn current(option: &AcpNativeOption, i18n: I18n) -> Option<String> {
    match option.current.as_ref()? {
        AcpNativeValue::Boolean(value) => Some(i18n.__(if *value { "开启" } else { "关" }).into()),
        AcpNativeValue::Select(id) => {
            let AcpNativeKind::Select(choices) = &option.kind else { return None };
            choices.iter().find(|c| c.id == *id).map(|c| display(&c.name))
        }
    }
}

impl Picker {
    fn waiting_for_session(&self) -> bool {
        self.native_error() == Some(AcpNativeError::ConnectionRequired)
            && self.acp_native_selection().is_none()
    }

    fn native_status(&self, i18n: I18n) -> Option<&'static str> {
        let state = &self.native;
        Some(i18n.__(if self.native_pending() {
            "加载中…"
        } else if state.native_error() == Some(AcpNativeError::Stale)
            && state.native_catalog().is_some_and(|c| {
                c.options.iter().any(|o| {
                    matches!(o.state, AcpNativeState::Pending | AcpNativeState::Acknowledged)
                })
            })
        {
            "原生选项待确认"
        } else if let Some(error) = state.native_error() {
            match error {
                AcpNativeError::LoginRequired => "请先登录智能体",
                AcpNativeError::ConnectionRequired if self.waiting_for_session() => {
                    "可先使用默认设置，连接会话后再查看原生选项"
                }
                AcpNativeError::ConnectionRequired => "连接会话后可读取后端支持的选项",
                AcpNativeError::NotInstalled => "后端未安装",
                AcpNativeError::MissingDirectory => "项目目录不可用，请重新选择项目",
                AcpNativeError::Timeout => "读取超时",
                AcpNativeError::Busy => "会话忙碌，请稍后重试",
                AcpNativeError::BackendMismatch => "智能体不可用，请重新加载",
                AcpNativeError::SourceMismatch => "后端未确认所选模型来源",
                AcpNativeError::PreviewUnavailable => "当前选项无法预览，请连接会话后再调整",
                AcpNativeError::Stale | AcpNativeError::InvalidChoice => "原生选项目录已过期",
                AcpNativeError::ReadOnly => "只读",
                AcpNativeError::Rejected => "原生选项请求失败，请检查智能体连接后重试",
                AcpNativeError::InvalidText
                | AcpNativeError::LimitExceeded
                | AcpNativeError::Duplicate
                | AcpNativeError::EmptySelection
                | AcpNativeError::InvalidType => "原生选项数据无效，请刷新后重试",
            }
        } else if state.native_catalog().is_some_and(|c| c.options.is_empty()) {
            "当前会话没有可调整的选项"
        } else if state.acp_native_selection().is_some() && state.native_catalog().is_none() {
            "原生选项待确认"
        } else {
            return None;
        }))
    }

    pub fn saved_native_summary(selection: &AcpNativeSelection, i18n: I18n) -> String {
        selection.values.iter().map(|entry| {
            let value = match &entry.value {
                AcpNativeValue::Boolean(value) => i18n.__(if *value { "开启" } else { "关" }).to_owned(),
                AcpNativeValue::Select(value) => display(value),
            };
            match &entry.address {
                AcpNativeAddress::Model => value,
                AcpNativeAddress::Mode => format!("{} = {value}", i18n.__("模式")),
                AcpNativeAddress::Config(id) => format!("{} = {value}", display(id)),
            }
        }).collect::<Vec<_>>().join(" · ")
    }

    pub fn native_summary(&self, i18n: I18n) -> (String, Option<String>) {
        if !self.native_pending() && self.waiting_for_session() {
            return (i18n.__("跟随智能体默认模型").into(), None);
        }
        if self.native_catalog().is_none() && let Some(saved) = self.acp_native_selection() {
            return (Self::saved_native_summary(saved, i18n), self.native_status(i18n).map(str::to_owned));
        }
        let options = self.native_catalog().map(|c| c.options.as_slice()).unwrap_or_default();
        let label = options
            .iter()
            .find(|o| is_model(o))
            .and_then(|o| current(o, i18n))
            .unwrap_or_else(|| i18n.__("跟随智能体默认模型").into());
        let levels = options
            .iter()
            .filter(|o| {
                matches!(
                    o.category.as_deref(),
                    Some("thought_level" | "speed" | "model_config" | "context")
                )
            })
            .filter_map(|o| current(o, i18n))
            .collect::<Vec<_>>()
            .join(" · ");
        (
            label,
            self.native_status(i18n)
                .map(str::to_owned)
                .or_else(|| (!levels.is_empty()).then_some(levels)),
        )
    }

    /// Chat supplies its locked source switch. Forms use the same controls and actions.
    pub fn native_popover<'a, M: Clone + 'static>(
        &self,
        i18n: I18n,
        id: &str,
        editable: bool,
        source: Option<Element<'a, M>>,
        emit: impl Fn(Action) -> M + Copy + 'static,
    ) -> Element<'a, M> {
        let controls = self.native_controls(i18n, id, editable).map(emit);
        super::Focus::scope(model_views::model_picker_panel(
            i18n,
            None,
            Some((&self.query, id)),
            None,
            Some(controls),
            source,
            |_, _| false,
            move |action| emit(Action::from(action)),
        ))
    }

    pub fn native_controls(&self, i18n: I18n, id: &str, editable: bool) -> Element<'static, Action> {
        let enabled = editable && !self.native_pending();
        let control = |target: &str, label: &str, selected, action: NativeAction, allowed| {
            let width = if action == NativeAction::Retry { Length::Shrink } else { Length::Fill };
            let action = Action::Native(action);
            let button =
                model_source_option(label, selected, (enabled && allowed).then(|| action.clone()))
                    .width(width)
                    .into();
            if enabled && allowed {
                focusable_trigger(button, focus::id(id, target), action)
            } else {
                button
            }
        };
        let mut body = column![].spacing(5).width(Length::Fill);
        if let Some(status) = self.native_status(i18n) {
            body = body.push(text(status).size(12).style(settings_muted_text_style));
        }
        let retry = self.native_error().is_some();
        body = body.push(
            row![
                control(
                    "native-default",
                    i18n.__("使用智能体默认设置"),
                    self.acp_native_selection().is_none(),
                    NativeAction::Reset,
                    self.acp_native_selection().is_some()
                ),
                control(
                    "native-refresh",
                    i18n.__(if retry && !self.waiting_for_session() { "重试" } else { "刷新" }),
                    false,
                    NativeAction::Retry,
                    true
                )
            ]
            .spacing(4),
        );
        let query = self.query.trim().to_lowercase();
        let mut found = false;
        if let Some(catalog) = self.native_catalog() {
            let mut options = catalog.options.iter().enumerate().collect::<Vec<_>>();
            options.sort_by_key(|(_, option)| {
                if is_model(option) {
                    0
                } else {
                    match option.category.as_deref() {
                        Some("thought_level") => 1,
                        Some("speed") => 2,
                        Some("model_config" | "context") => 3,
                        _ => 4,
                    }
                }
            });
            for (index, option) in options {
                let matches = option.name.to_lowercase().contains(&query);
                let writable = !retry && option.read_only.is_none();
                let mut rows = column![].spacing(3);
                let mut count = 0;
                let mut group = None;
                let mut add = |position, name: &str, value, section: Option<&AcpNativeGroup>| {
                    let selected = option.current.as_ref() == Some(&value);
                    let entry = AcpNativeEntry { address: option.address.clone(), value };
                    let button = control(
                        &format!("native:{index}:{position}"),
                        name,
                        selected,
                        NativeAction::Select(entry),
                        writable,
                    );
                    let mut parts = Vec::new();
                    if group.as_ref() != section.map(|s| &s.id) {
                        group = section.map(|s| s.id.clone());
                        if let Some(section) = section {
                            parts.push(
                                text(display(&section.name))
                                    .size(12)
                                    .style(settings_muted_text_style)
                                    .into(),
                            );
                        }
                    }
                    parts.push(button);
                    count += 1;
                    column(parts).spacing(3)
                };
                match &option.kind {
                    AcpNativeKind::Boolean if matches => {
                        for (i, value) in [false, true].into_iter().enumerate() {
                            rows = rows.push(add(
                                i,
                                i18n.__(if value { "开启" } else { "关" }),
                                AcpNativeValue::Boolean(value),
                                None,
                            ));
                        }
                    }
                    AcpNativeKind::Select(choices) => {
                        for (i, choice) in choices.iter().enumerate() {
                            if matches
                                || choice.name.to_lowercase().contains(&query)
                                || choice.id.to_lowercase().contains(&query)
                                || choice
                                    .group
                                    .as_ref()
                                    .is_some_and(|s| s.name.to_lowercase().contains(&query))
                            {
                                rows = rows.push(add(
                                    i,
                                    &display(&choice.name),
                                    AcpNativeValue::Select(choice.id.clone()),
                                    choice.group.as_ref(),
                                ));
                            }
                        }
                    }
                    _ => {}
                }
                if count == 0 && !matches {
                    continue;
                }
                found = true;
                let mut heading = display(&option.name);
                if let Some(value) = current(option, i18n) {
                    heading.push_str(&format!(" · {value}"));
                }
                if option.read_only.is_some() || !editable || count == 0 {
                    heading.push_str(&format!(" · {}", i18n.__("只读")));
                }
                body = body.push(text(heading).size(13).wrapping(text::Wrapping::WordOrGlyph));
                if let Some(description) = option.description.as_deref().filter(|s| !s.is_empty()) {
                    body = body.push(
                        text(display(description))
                            .size(12)
                            .wrapping(text::Wrapping::WordOrGlyph)
                            .style(settings_muted_text_style),
                    );
                }
                body = body.push(rows);
            }
        }
        if !found && !query.is_empty() {
            body = body.push(text(i18n.__("无匹配选项")).size(12));
        }
        body.into()
    }
}

impl Picker {
    /// After update, map this task into the owning form message. On disposal
    /// call cancel_native before reusing the picker.
    pub fn native_task(
        &mut self,
        scope: desktop_session::message::chat::native::NativeScope,
        client: Result<desktop_session::message::chat::native::GatewayClient, String>,
    ) -> iced::Task<desktop_session::message::chat::native::NativeReply> {
        self.native.task(scope, client)
    }

    pub fn cancel_native(&mut self) {
        self.restore_native(self.acp_native_selection().cloned());
    }

    pub fn finish_native(
        &mut self,
        current: &desktop_session::message::chat::native::NativeScope,
        reply: desktop_session::message::chat::native::NativeReply,
    ) -> bool {
        self.native.apply_reply(current, reply)
    }
}

impl Picker {
    pub fn for_task(
        state: &desktop_session::message::chat::input::task_mode::TaskPicker,
        model: &str,
        effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    ) -> Self {
        use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpSessionModelSelection};
        let model = match model.trim() {
            "" | "auto" => None,
            desktop_task_model::TASK_MODEL_ACP_NATIVE => Some(AcpSessionModelSelection {
                source: AcpModelSource::CliLocal, ..Default::default()
            }),
            value => Some(AcpSessionModelSelection {
                model: Some(value.into()), ..Default::default()
            }),
        };
        Self {
            model, reasoning_effort: effort, open: state.open,
            native: state.native.clone(), query: state.query.clone(),
            collapsed: state.collapsed.clone(), ..Default::default()
        }
    }

    pub fn save_task<R>(self, runtime: &mut desktop_session::session::agent::SessionRuntimeState<R>) {
        runtime.task_mode_model = match self.model {
            Some(model) if model.source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal =>
                desktop_task_model::TASK_MODEL_ACP_NATIVE.into(),
            other => other.and_then(|selection| selection.model).unwrap_or_default(),
        };
        runtime.task_mode_reasoning_effort = self.reasoning_effort;
        let state = &mut runtime.task_picker;
        state.native = self.native;
        state.open = self.open;
        state.query = self.query;
        state.collapsed = self.collapsed;
        state.edited = true;
    }
}
