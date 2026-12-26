use super::{Action, Picker, focus, focusable_trigger};
use crate::input_panel::{acp_options::model_source_option, model_views};
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::{
    Element, Length,
    widget::{column, row, text},
};
use vw_api_acp_model::native_options::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeAction {
    Load,
    Retry,
    Select(AcpNativeEntry),
    Reset,
}

/// The host binds this request to its window, draft or session before dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeRequest {
    pub generation: u64,
    pub backend: String,
    pub action: NativeAction,
    pub acp_native_selection: Option<AcpNativeSelection>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Native {
    backend: Option<String>,
    catalog: Option<AcpNativeCatalog>,
    pub(super) selection: Option<AcpNativeSelection>,
    generation: u64,
    pending: Option<NativeAction>,
    request: Option<NativeRequest>,
    error: Option<AcpNativeError>,
    retry_reset: bool,
}

impl Native {
    pub(super) fn clear(&mut self) {
        *self = Self { generation: self.generation.wrapping_add(1), ..Self::default() };
    }

    pub(super) fn bind(&mut self, backend: &str) {
        if self.backend.as_deref().is_some_and(|old| old != backend) {
            self.clear();
        }
        self.backend = Some(backend.into());
    }

    pub(super) fn ready(&self, backend: &str) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let Some(selection) = &self.selection else { return true };
        self.error.is_none()
            && selection.backend == backend
            && self.catalog.as_ref().is_some_and(|catalog| {
                selection.values.iter().all(|entry| {
                    catalog.options.iter().any(|option| {
                        option.address == entry.address
                            && option.state == AcpNativeState::Confirmed
                            && option.current.as_ref() == Some(&entry.value)
                    })
                })
            })
    }

    pub(super) fn start(&mut self, action: NativeAction) {
        let Some(backend) = self.backend.clone() else { return };
        if self.pending.is_some() {
            return;
        }
        let action = if action == NativeAction::Retry && self.retry_reset {
            NativeAction::Reset
        } else {
            action
        };
        match &action {
            NativeAction::Load if self.catalog.is_some() || self.error.is_some() => return,
            NativeAction::Select(entry) => {
                let Some(catalog) = &self.catalog else { return };
                if self.error.is_some() {
                    return;
                }
                let mut values =
                    self.selection.as_ref().map(|s| s.values.clone()).unwrap_or_default();
                if let Some(current) = values.iter_mut().find(|v| v.address == entry.address) {
                    *current = entry.clone();
                } else {
                    values.push(entry.clone());
                }
                let selection = AcpNativeSelection { backend: backend.clone(), values };
                if catalog.validate_selection(&selection).is_err() {
                    return;
                }
                self.selection = Some(selection);
            }
            NativeAction::Reset if self.selection.is_none() => return,
            _ => {}
        }
        self.generation = self.generation.wrapping_add(1);
        self.pending = Some(action.clone());
        self.request = Some(NativeRequest {
            backend,
            generation: self.generation,
            acp_native_selection: if action == NativeAction::Reset {
                None
            } else {
                self.selection.clone()
            },
            action,
        });
    }
}

impl Picker {
    pub fn acp_native_selection(&self) -> Option<&AcpNativeSelection> {
        self.native.selection.as_ref()
    }

    pub fn native_catalog(&self) -> Option<&AcpNativeCatalog> {
        self.native.catalog.as_ref()
    }

    pub fn restore_native(&mut self, selection: Option<AcpNativeSelection>) {
        self.native.clear();
        self.native.backend = selection.as_ref().map(|s| s.backend.clone());
        self.native.selection = selection;
    }

    /// Drain after update. A non-empty selection requires preview or live confirmation.
    pub fn take_native_request(&mut self) -> Option<NativeRequest> {
        self.native.request.take()
    }

    pub fn native_error(&self) -> Option<AcpNativeError> {
        self.native.error
    }

    pub fn native_pending(&self) -> bool {
        self.native.pending.is_some()
    }

    pub fn invalidate_native(&mut self) {
        self.restore_native(self.native.selection.clone());
        self.native.error = Some(AcpNativeError::Stale);
    }

    pub fn apply_native_response(&mut self, generation: u64, response: AcpNativeResponse) -> bool {
        let state = &mut self.native;
        if generation != state.generation {
            return false;
        }
        let Some(action) = state.pending.take() else { return false };
        state.request = None;
        let backend = state.backend.clone().unwrap_or_default();
        state.retry_reset = action == NativeAction::Reset;
        let catalog = match response {
            AcpNativeResponse::Failed(error) => {
                state.error = Some(error);
                return true;
            }
            AcpNativeResponse::NoCapability => {
                AcpNativeCatalog { backend: backend.clone(), options: vec![] }
            }
            AcpNativeResponse::Catalog(catalog) => catalog,
        };
        if catalog.backend != backend || catalog.validate().is_err() {
            state.error = Some(AcpNativeError::Stale);
            return true;
        }
        if action == NativeAction::Reset {
            state.retry_reset = false;
            state.selection = None;
        }
        // A model preview may replace the dependent choices. Never silently drop
        // the requested value itself, or a restored value on refresh.
        if let NativeAction::Select(changed) = action
            && catalog.options.iter().any(|o| {
                is_model(o)
                    && o.address == changed.address
                    && o.state == AcpNativeState::Confirmed
                    && o.current.as_ref() == Some(&changed.value)
            })
            && let Some(selection) = &mut state.selection
        {
            selection.values.retain(|value| {
                value.address == changed.address
                    || catalog
                        .validate_selection(&AcpNativeSelection {
                            backend: backend.clone(),
                            values: vec![value.clone()],
                        })
                        .is_ok()
            });
        }
        state.error = if catalog.options.iter().any(|o| o.state == AcpNativeState::Invalidated) {
            Some(AcpNativeError::Stale)
        } else {
            state.selection.as_ref().and_then(|s| catalog.validate_selection(s).err())
        };
        state.catalog = Some(catalog);
        if !state.ready(&backend) && state.error.is_none() {
            state.error = Some(AcpNativeError::Stale);
        }
        true
    }
}

fn is_model(option: &AcpNativeOption) -> bool {
    option.address == AcpNativeAddress::Model || option.category.as_deref() == Some("model")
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
    fn native_status(&self, i18n: I18n) -> Option<&'static str> {
        let state = &self.native;
        Some(i18n.__(if self.native_pending() {
            "加载中…"
        } else if state.error == Some(AcpNativeError::Stale)
            && state.catalog.as_ref().is_some_and(|c| {
                c.options.iter().any(|o| {
                    matches!(o.state, AcpNativeState::Pending | AcpNativeState::Acknowledged)
                })
            })
        {
            "原生选项待确认"
        } else if let Some(error) = state.error {
            match error {
                AcpNativeError::LoginRequired => "请先登录智能体",
                AcpNativeError::ConnectionRequired => "连接会话后可读取后端支持的选项",
                AcpNativeError::Stale | AcpNativeError::InvalidChoice => "原生选项目录已过期",
                AcpNativeError::ReadOnly => "只读",
                _ => "无法确认原生选项",
            }
        } else if state.catalog.as_ref().is_some_and(|c| c.options.is_empty()) {
            "当前会话没有可调整的选项"
        } else if state.selection.is_some() && state.catalog.is_none() {
            "原生选项待确认"
        } else {
            return None;
        }))
    }

    pub fn native_summary(&self, i18n: I18n) -> (String, Option<String>) {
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

    fn native_controls(&self, i18n: I18n, id: &str, editable: bool) -> Element<'static, Action> {
        let enabled = editable && !self.native_pending();
        let control = |target: &str, label: &str, selected, action: NativeAction, allowed| {
            let action = Action::Native(action);
            let button =
                model_source_option(label, selected, (enabled && allowed).then(|| action.clone()))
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
        let retry = self.native.error.is_some();
        body = body.push(
            row![
                control(
                    "native-default",
                    i18n.__("使用智能体默认设置"),
                    self.native.selection.is_none(),
                    NativeAction::Reset,
                    self.native.selection.is_some()
                ),
                control(
                    "native-refresh",
                    i18n.__(if retry { "重试" } else { "刷新" }),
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
