use super::{Action, Picker, focus, focusable_trigger};
use crate::input_panel::{
    acp_options::model_source_option,
    model_views,
    reasoning_selector::{ReasoningSlider, effort_card, localized_reasoning_effort_label},
};
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_muted_text_style,
    settings_segment_button_style,
};
use iced::{
    Element, Length,
    widget::{button, column, container, row, svg, text, tooltip},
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

struct NativeParts {
    reasoning: Option<Element<'static, Action>>,
    body: Element<'static, Action>,
    modes: Option<Element<'static, Action>>,
}

// Only turn ordered effort levels into a slider. Other thought controls can
// include modes like "auto" that don't have a position on a strength scale.
fn native_effort(
    catalog: &AcpNativeCatalog,
    id: &str,
    i18n: I18n,
    editable: bool,
    ready: bool,
) -> Option<(usize, Element<'static, Action>)> {
    use vw_api_chat_identity::ReasoningEffortDto as Effort;

    let mut efforts = catalog
        .options
        .iter()
        .enumerate()
        .filter(|(_, option)| option.category.as_deref() == Some("thought_level"));
    let (index, option) = efforts.next()?;
    if efforts.next().is_some() {
        return None;
    }
    let AcpNativeKind::Select(choices) = &option.kind else { return None };
    // A draft preset has no readback yet. The agent default is the lowest level.
    let current = match option.current.as_ref() {
        Some(AcpNativeValue::Select(id)) => Some(id),
        None if option.state == AcpNativeState::Preset => None,
        _ => return None,
    };
    let order = [
        ("none", Some(Effort::None)),
        ("off", Some(Effort::None)),
        ("minimal", Some(Effort::Minimal)),
        ("low", Some(Effort::Low)),
        ("medium", Some(Effort::Medium)),
        ("normal", None),
        ("high", Some(Effort::High)),
        ("xhigh", Some(Effort::Xhigh)),
        ("max", Some(Effort::Max)),
        ("ultra", None),
        ("persistent", None),
    ];
    let mut levels = Vec::new();
    for choice in choices.iter().filter(|choice| !choice.unavailable) {
        let rank = order.iter().position(|(level, _)| choice.id.eq_ignore_ascii_case(level))?;
        levels.push((rank, choice));
    }
    levels.sort_by_key(|(rank, _)| *rank);
    let selected = match current {
        Some(current) => levels.iter().position(|(_, choice)| &choice.id == current)?,
        None => 0,
    };
    let count = levels.len();
    let read_only = !editable || option.read_only.is_some();
    let enabled = ready && !read_only && count > 1;
    let (rank, choice) = levels[selected];
    let mut label = if selected == 0 && count > 1 {
        localized_reasoning_effort_label(i18n, None).to_owned()
    } else if let Some(level) = order[rank].1 {
        localized_reasoning_effort_label(i18n, Some(level)).to_owned()
    } else {
        display(&choice.name)
    };
    if read_only {
        label.push_str(&format!(" · {}", i18n.__("只读")));
    }
    let model = catalog.options.iter().find(|o| is_model(o)).and_then(|o| o.current.as_ref());
    let address = option.address.clone();
    let ids: Vec<_> = levels.into_iter().map(|(_, choice)| choice.id.clone()).collect();
    let slider = ReasoningSlider {
        selected,
        options: (0..count).collect(),
        highest: Some(count - 1),
        identity: format!("{id}:{}:{model:?}:{address:?}:{ids:?}:{enabled}", catalog.backend),
        enabled,
    };
    let card = effort_card(i18n, label, slider, 0);
    let card = if enabled {
        focus::Focus::target(card, focus::id(id, "reasoning"), move |key| {
            super::effort_key(key, selected, count)
        })
    } else {
        card
    };
    let card = card.map(move |position| {
        Action::Native(NativeAction::Select(AcpNativeEntry {
            address: address.clone(),
            value: AcpNativeValue::Select(ids[position].clone()),
        }))
    });
    Some((index, card))
}

struct NativeMode {
    speed: bool,
    selected: usize,
    values: [Option<AcpNativeValue>; 3],
    unavailable: [bool; 3],
}

const SPEED_LABELS: [&str; 3] = ["标准", "快速", "极速"];

fn speed_index(id: &str) -> Option<usize> {
    match id {
        "standard" | "off" | "false" => Some(0),
        "fast" | "priority" | "on" | "true" => Some(1),
        "ultrafast" => Some(2),
        _ => None,
    }
}

// Keep the peer's exact value IDs and wire types. Leave unfamiliar sets in the list.
fn native_mode(option: &AcpNativeOption) -> Option<NativeMode> {
    let AcpNativeAddress::Config(id) = &option.address else { return None };
    let speed = match (option.category.as_deref(), id.as_str()) {
        (
            Some("speed"),
            "fast" | "speed" | "fast-mode" | "fast_mode" | "fastMode" | CLAUDE_FAST_MODE,
        ) => true,
        (Some("speed"), _)
            if matches!(&option.kind, AcpNativeKind::Select(items)
            if items.iter().any(|item| item.id == "standard")) =>
        {
            true
        }
        (Some("ultracode"), "ultracode" | "ultra-code" | CLAUDE_ULTRACODE) => false,
        _ => return None,
    };
    let mut values = [None, None, None];
    let mut unavailable = [false; 3];
    match &option.kind {
        AcpNativeKind::Boolean => {
            values[0] = Some(AcpNativeValue::Boolean(false));
            values[1] = Some(AcpNativeValue::Boolean(true));
        }
        AcpNativeKind::Select(items) => {
            for item in items {
                let index = speed_index(&item.id)?;
                if values[index].is_some() || (!speed && index == 2) {
                    return None;
                }
                values[index] = Some(AcpNativeValue::Select(item.id.clone()));
                unavailable[index] = item.unavailable;
            }
        }
        _ => return None,
    }
    values[0].as_ref()?;
    let selected = match &option.current {
        Some(current) => values.iter().position(|value| value.as_ref() == Some(current))?,
        None => 0,
    };
    if !speed && (values[1].is_none() || unavailable[1 - selected]) {
        return None;
    }
    Some(NativeMode { speed, selected, values, unavailable })
}

fn mode_hint(option: &AcpNativeOption, i18n: I18n) -> String {
    if option.read_only == Some(AcpNativeReadOnly::UnsupportedType) {
        i18n.__("当前智能体版本不支持此模式").into()
    } else if option.read_only.is_some() {
        i18n.__("只读").into()
    } else if matches!(option.state, AcpNativeState::Scheduled | AcpNativeState::Preset)
        || matches!(&option.address, AcpNativeAddress::Config(id) if matches!(id.as_str(), CLAUDE_FAST_MODE | CLAUDE_ULTRACODE))
    {
        if option.category.as_deref() == Some("speed") {
            i18n.__("下一轮尝试加速，可能增加用量").into()
        } else {
            i18n.__("下一轮请求此模式，实际可用性取决于模型和账号，可能增加用量").into()
        }
    } else {
        option
            .description
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(display)
            .unwrap_or_else(|| i18n.__("启用后可能增加用量").to_owned())
    }
}

fn speed_icon(double: bool, selected: bool, unavailable: bool) -> Element<'static, Action> {
    let bolt = || {
        svg(svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/lightning-charge-fill.svg"
        )))
        .width(11)
        .height(12)
        .style(move |theme: &iced::Theme, _| svg::Style {
            color: Some(if unavailable {
                theme.palette().text.scale_alpha(0.4)
            } else if selected {
                theme.palette().primary
            } else {
                theme.palette().text
            }),
        })
    };
    let mut bolts = iced::widget::stack![bolt()];
    if double {
        bolts = bolts.push(container(bolt()).padding(iced::Padding::default().left(5)));
    }
    bolts.width(if double { 16 } else { 11 }).into()
}

fn speed_segments(
    picker: &str,
    index: usize,
    option: &AcpNativeOption,
    mode: NativeMode,
    codex: bool,
    enabled: bool,
    i18n: I18n,
) -> Element<'static, Action> {
    let mut segments = row![].align_y(iced::Alignment::Center);
    for (tier, value) in mode.values.into_iter().enumerate() {
        if value.is_none() && !(codex && tier == 2) {
            continue;
        }
        let selected = tier == mode.selected;
        let unavailable = value.is_none() || mode.unavailable[tier];
        let muted = unavailable || (!selected && option.read_only.is_some());
        let label = i18n.__(SPEED_LABELS[tier]);
        let hint = if unavailable {
            i18n.__("不可用").to_owned()
        } else if tier == 0 && option.read_only.is_none() {
            i18n.__("标准速度").to_owned()
        } else {
            mode_hint(option, i18n)
        };
        let action = value.filter(|_| enabled && !selected && !unavailable).map(|value| {
            Action::Native(NativeAction::Select(AcpNativeEntry {
                address: option.address.clone(),
                value,
            }))
        });
        let mut content = row![].align_y(iced::Alignment::Center);
        if tier > 0 {
            content = content.push(speed_icon(tier == 2, selected, muted)).spacing(2);
        }
        let trigger = button(content.push(text(label).size(11)))
            .padding([4, 5])
            .style(move |theme: &iced::Theme, status| {
                let mut style = settings_segment_button_style(theme, status, selected);
                style.border = iced::Border::default().rounded(5.0);
                if !selected && matches!(status, button::Status::Active | button::Status::Disabled)
                {
                    style.background = None;
                }
                if muted {
                    style.text_color = theme.palette().text.scale_alpha(0.4);
                }
                style
            })
            .on_press_maybe(action.clone())
            .into();
        let trigger = if let Some(action) = action {
            focusable_trigger(
                trigger,
                focus::id(picker, &format!("native:{index}:speed:{tier}")),
                action,
            )
        } else {
            trigger
        };
        segments = segments.push(
            tooltip(trigger, container(text(hint).size(12)).max_width(245), tooltip::Position::Top)
                .gap(6)
                .padding(6)
                .style(desktop_ui_controls::tooltip::tooltip_dark_style),
        );
    }
    container(segments)
        .padding(2)
        .style(|theme: &iced::Theme| container::Style {
            background: Some(theme.palette().text.scale_alpha(0.08).into()),
            border: iced::Border::default().rounded(7.0),
            ..Default::default()
        })
        .into()
}

fn mode_button(
    focus_id: iced::widget::Id,
    option: &AcpNativeOption,
    value: AcpNativeValue,
    label: &'static str,
    selected: bool,
    enabled: bool,
    hint: String,
) -> Element<'static, Action> {
    let action = Action::Native(NativeAction::Select(AcpNativeEntry {
        address: option.address.clone(),
        value,
    }));
    let trigger = button(text(label).size(12))
        .padding([5, 9])
        .style(move |theme, status| {
            let mut style = if selected {
                primary_action_btn_style(theme, status)
            } else {
                rounded_action_btn_style(theme, status)
            };
            style.border.radius = 7.0.into();
            style
        })
        .on_press_maybe(enabled.then(|| action.clone()))
        .into();
    let trigger = if enabled { focusable_trigger(trigger, focus_id, action) } else { trigger };
    tooltip(trigger, container(text(hint).size(12)).max_width(270), tooltip::Position::Top)
        .gap(5)
        .padding(7)
        .style(desktop_ui_controls::tooltip::tooltip_dark_style)
        .into()
}

fn current(option: &AcpNativeOption, i18n: I18n) -> Option<String> {
    match option.current.as_ref()? {
        AcpNativeValue::Boolean(value) => Some(i18n.__(if *value { "开启" } else { "关" }).into()),
        AcpNativeValue::Select(id) => {
            let AcpNativeKind::Select(choices) = &option.kind else { return None };
            choices
                .iter()
                .find(|c| c.id == *id)
                .map(|c| display(&c.name))
                .or_else(|| is_model(option).then(|| display(id)))
        }
    }
}

impl Picker {
    fn native_status(&self, i18n: I18n) -> Option<&'static str> {
        let state = &self.native;
        Some(i18n.__(if self.native_pending() && self.native_catalog().is_none() {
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
                AcpNativeError::ConnectionRequired if state.waiting_for_session() => {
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
                AcpNativeAddress::Config(id) if matches!(id.as_str(), CLAUDE_FAST_MODE | "fast-mode")
                    && matches!(entry.value, AcpNativeValue::Boolean(_)) => {
                    i18n.__(if entry.value == AcpNativeValue::Boolean(true) { "快速" } else { "标准" }).to_owned()
                }
                AcpNativeAddress::Config(id) if id == "fast-mode" && selection.backend == "codex" => {
                    speed_index(&value).map(|i| i18n.__(SPEED_LABELS[i]).to_owned()).unwrap_or(value)
                }
                AcpNativeAddress::Config(id) if id.as_str() == CLAUDE_ULTRACODE => format!("Ultracode = {value}"),
                AcpNativeAddress::Config(id) => format!("{} = {value}", display(id)),
            }
        }).collect::<Vec<_>>().join(" · ")
    }

    pub fn native_summary(&self, i18n: I18n) -> (String, Option<String>) {
        self.native_button_summary(i18n, false)
    }

    pub(in crate::input_panel) fn native_button_summary(
        &self,
        i18n: I18n,
        expanded: bool,
    ) -> (String, Option<String>) {
        if !self.native_pending() && self.native.waiting_for_session() {
            return (i18n.__("跟随智能体默认模型").into(), None);
        }
        if self.native_catalog().is_none()
            && let Some(saved) = self.acp_native_selection()
        {
            return (
                Self::saved_native_summary(saved, i18n),
                self.native_status(i18n).map(str::to_owned),
            );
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
                    Some("thought_level" | "speed" | "ultracode" | "model_config" | "context")
                )
            })
            .filter_map(|o| {
                if let Some(mode) = native_mode(o) {
                    // The open picker already shows the speed. Keep its anchor width stable.
                    if expanded && mode.speed {
                        return None;
                    }
                    return (mode.selected != 0).then(|| {
                        let label = if mode.speed {
                            i18n.__(SPEED_LABELS[mode.selected])
                        } else {
                            "Ultracode"
                        };
                        label.to_owned()
                    });
                }
                current(o, i18n)
            })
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
        permissions: Option<Element<'a, M>>,
        emit: impl Fn(Action) -> M + Copy + 'static,
    ) -> Element<'a, M> {
        let NativeParts { reasoning, body, modes } = self.native_parts(i18n, id, editable);
        let footer = match modes {
            Some(modes) => Some(
                row(source)
                    .push(modes.map(emit))
                    .spacing(6)
                    .align_y(iced::Alignment::Center)
                    .wrap()
                    .vertical_spacing(4)
                    .into(),
            ),
            None => source,
        };
        let controls = match permissions {
            Some(access) => column![body.map(emit), access].spacing(10).into(),
            None => body.map(emit),
        };
        model_views::model_picker_panel(
            i18n,
            None,
            Some((&self.query, id)),
            reasoning.map(|card| card.map(emit)),
            Some(controls),
            footer,
            |_, _| false,
            move |action| emit(Action::from(action)),
        )
    }

    pub fn native_controls(
        &self,
        i18n: I18n,
        id: &str,
        editable: bool,
    ) -> Element<'static, Action> {
        let NativeParts { reasoning, body, modes } = self.native_parts(i18n, id, editable);
        column(reasoning).push(body).extend(modes).spacing(6).into()
    }

    fn native_parts(&self, i18n: I18n, id: &str, editable: bool) -> NativeParts {
        let mut modes = Vec::new();
        let pending = self.native_pending();
        let enabled = editable && !pending;
        // A native write temporarily blocks input. Keep the confirmed layout
        // and labels in place until the gateway returns the new catalog.
        let read_only = !editable && !pending;
        let control = |target: &str, label: &str, selected, action: NativeAction, allowed| {
            let width =
                if action == NativeAction::Retry { Length::Fixed(72.0) } else { Length::Fill };
            let action = Action::Native(action);
            let mut button =
                model_source_option(label, selected, (enabled && allowed).then(|| action.clone()))
                    .width(width);
            if pending && allowed {
                let refreshing = target == "native-refresh";
                button = button.style(move |theme, status| {
                    let mut style = crate::input_panel::styles::selectable_list_button_style(
                        theme, status, selected,
                    );
                    if refreshing {
                        style.text_color = theme.palette().primary;
                    }
                    style
                });
            }
            let button = button.into();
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
        let reasoning = self
            .native_catalog()
            .and_then(|catalog| native_effort(catalog, id, i18n, !read_only, enabled && !retry));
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
                    if pending && self.native_catalog().is_some() {
                        "…"
                    } else if retry && !self.native.waiting_for_session() {
                        i18n.__("重试")
                    } else {
                        i18n.__("刷新")
                    },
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
                        Some("ultracode") => 2,
                        Some("speed") => 3,
                        Some("model_config" | "context") => 4,
                        _ => 5,
                    }
                }
            });
            for (index, option) in options {
                // Access is owned by the session. Redacted controls are never UI choices.
                if option.read_only == Some(AcpNativeReadOnly::Permission) {
                    continue;
                }
                // Codex's default collaboration mode carries no permission information.
                // Keep non-default modes (e.g. Plan) visible independently of access.
                if catalog.backend == "codex"
                    && option.read_only.is_some()
                    && matches!(&option.address, AcpNativeAddress::Config(id) if id == "collaboration_mode")
                    && matches!(&option.current, Some(AcpNativeValue::Select(id)) if id == "default")
                {
                    continue;
                }
                if reasoning.as_ref().is_some_and(|(effort, _)| *effort == index) {
                    continue;
                }
                if let Some(mode) = native_mode(option) {
                    let allowed = enabled && !retry && option.read_only.is_none();
                    if mode.speed {
                        modes.push(speed_segments(
                            id,
                            index,
                            option,
                            mode,
                            catalog.backend == "codex",
                            allowed,
                            i18n,
                        ));
                        continue;
                    }
                    let Some(next) = mode.values[1 - mode.selected].clone() else { continue };
                    modes.push(mode_button(
                        focus::id(id, &format!("native:{index}:ultracode")),
                        option,
                        next,
                        "Ultracode",
                        mode.selected != 0,
                        allowed,
                        mode_hint(option, i18n),
                    ));
                    continue;
                }
                let name = if option.state == AcpNativeState::Preset {
                    i18n.__("预设模型（连接时验证可用性）")
                } else if is_model(option) && option.name == "Model" {
                    i18n.__("模型")
                } else {
                    &option.name
                };
                let matches = name.to_lowercase().contains(&query);
                let writable = !retry && option.read_only.is_none();
                let mut rows = column![].spacing(3);
                let mut count = 0;
                let mut group = None;
                let mut add = |position,
                               name: &str,
                               value,
                               section: Option<&AcpNativeGroup>,
                               available: bool| {
                    let selected = option.current.as_ref() == Some(&value);
                    let entry = AcpNativeEntry { address: option.address.clone(), value };
                    let button = control(
                        &format!("native:{index}:{position}"),
                        name,
                        selected,
                        NativeAction::Select(entry),
                        writable && available,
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
                                true,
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
                                    !choice.unavailable,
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
                let mut heading = display(name);
                if let Some(value) = current(option, i18n) {
                    heading.push_str(&format!(" · {value}"));
                }
                if option.read_only.is_some() || read_only || count == 0 {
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
        let modes = (!modes.is_empty()).then(|| {
            row(modes).spacing(5).align_y(iced::Alignment::Center).wrap().vertical_spacing(4).into()
        });
        NativeParts { reasoning: reasoning.map(|(_, card)| card), body: body.into(), modes }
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
