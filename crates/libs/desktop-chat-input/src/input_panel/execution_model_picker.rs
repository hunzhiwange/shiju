//! 任务草稿和步骤交接表单共用的执行模型选择器。
use desktop_i18n::I18n;
use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{Space, button, column, container, keyed_column, row, scrollable, text};
use iced::{Alignment, Element, Length, Task};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpSessionModelSelection,
};
use vw_api_chat_identity::ReasoningEffortDto;

use super::icons::{auto_icon, provider_logo_handle, themed_svg_handle};
use super::model_views::composer_model_button;
use super::reasoning_message;
use super::reasoning_selector::{
    localized_reasoning_effort_label, model_reasoning_effort_options, reasoning_effort_control,
    reasoning_effort_options,
};
use super::surface_styles::{BOTTOM_BAR_ICON_SIZE, popover_style, selectable_list_button_style};

#[path = "execution_model_picker_focus.rs"]
mod focus;
use focus::Focus;

#[derive(Clone, Copy)]
pub enum Agent<'a> {
    ShiJu {
        /// Effective default as reported for this agent, in provider/model form.
        default_model: Option<&'a str>,
    },
    Acp {
        backend: &'a str,
        /// None while the gateway capability response is pending.
        sources: Option<&'a [AcpModelSourceCapability]>,
        /// Gateway-reported CLI levels when available, including an explicit empty set.
        native_efforts: Option<&'a [ReasoningEffortDto]>,
    },
}

#[derive(Clone, Copy)]
pub enum Catalog<'a> {
    Loading,
    Unavailable,
    Ready(&'a [ProviderModelsSummary]),
}

#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub agent: Agent<'a>,
    pub catalog: Catalog<'a>,
}

#[derive(Clone, Debug, Default)]
pub struct Picker {
    /// None inherits the ShiJu default. ShiJu catalog choices store the full provider/model
    /// reference. ACP requires an explicit supported source.
    pub model: Option<AcpSessionModelSelection>,
    pub reasoning_effort: Option<ReasoningEffortDto>,
    pub open: bool,
    invalid_model: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Close,
    Source(AcpModelSource),
    Model { provider_id: String, model: String },
    DefaultModel,
    Reasoning(Option<ReasoningEffortDto>),
}

impl Context<'_> {
    fn source_supported(self, source: AcpModelSource) -> bool {
        match self.agent {
            Agent::ShiJu { .. } => source == AcpModelSource::SessionModel,
            Agent::Acp { sources, .. } => sources.is_some_and(|items| {
                items.contains(&AcpModelSourceCapability::Supported { source })
            }),
        }
    }

    fn models(&self) -> impl Iterator<Item = (&ProviderModelsSummary, &ModelSummary)> {
        let providers = match self.catalog {
            Catalog::Ready(providers) => providers,
            _ => &[],
        };
        providers.iter().filter(|provider| !provider.catalog_unavailable()).flat_map(
            move |provider| {
                provider
                    .models
                    .iter()
                    .filter(move |model| {
                        model.enabled
                            && model.detail["status"] != "unavailable"
                            && (matches!(self.agent, Agent::ShiJu { .. })
                                || acp_catalog_model(provider, model))
                    })
                    .map(move |model| (provider, model))
            },
        )
    }

    fn lookup(&self, selection: &AcpSessionModelSelection) -> Option<&ModelSummary> {
        let model = selection.model.as_deref()?;
        let (provider_id, _) = model.split_once('/')?;
        if selection.provider_id.as_deref().is_some_and(|id| id != provider_id) {
            return None;
        }
        self.model(model)
    }

    fn model(&self, reference: &str) -> Option<&ModelSummary> {
        let (provider_id, model_id) = reference.split_once('/')?;
        self.models().find_map(|(provider, model)| {
            (provider.id == provider_id && model.id == model_id).then_some(model)
        })
    }

    fn cli_efforts(self) -> Vec<Option<ReasoningEffortDto>> {
        match self.agent {
            Agent::Acp { native_efforts: Some(values), .. } => {
                std::iter::once(None).chain(values.iter().copied().map(Some)).collect()
            }
            Agent::Acp { backend, .. } => reasoning_effort_options(backend).to_vec(),
            Agent::ShiJu { .. } => vec![None],
        }
    }
}

// Mirror the catalog-level checks that can be evaluated without opening an ACP session.
fn acp_catalog_model(provider: &ProviderModelsSummary, model: &ModelSummary) -> bool {
    model.toolcall
        && provider.id != "acp"
        && model
            .detail
            .pointer("/capabilities/catalog_execution/tool_calls_unsupported")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        && !matches!(
            model.detail.pointer("/api/adapter").and_then(serde_json::Value::as_str).map(str::trim),
            Some("acp" | "agent-client-protocol" | "agent_client_protocol")
        )
}

impl Picker {
    pub fn new(
        model: Option<AcpSessionModelSelection>,
        reasoning_effort: Option<ReasoningEffortDto>,
    ) -> Self {
        Self { model, reasoning_effort, ..Self::default() }
    }

    /// Call when the draft is loaded or its agent, gateway capabilities or catalog changes.
    pub fn reconcile(&mut self, context: Context<'_>) {
        let sources_pending = matches!(context.agent, Agent::Acp { sources: None, .. });
        if sources_pending {
            return;
        }

        if self.model.as_ref().is_some_and(|model| !context.source_supported(model.source)) {
            self.model = None;
            self.reasoning_effort = None;
            self.invalid_model = true;
        }
        if self.model.is_none() && context.source_supported(AcpModelSource::CliLocal) {
            self.model = Some(AcpSessionModelSelection {
                source: AcpModelSource::CliLocal,
                ..Default::default()
            });
        }
        if let Some(selection) = self.model.as_mut() {
            if selection.source == AcpModelSource::CliLocal {
                selection.provider_id = None;
                selection.model = None;
            } else if matches!(context.catalog, Catalog::Ready(_))
                && (selection.model.is_some() || selection.provider_id.is_some())
                && context.lookup(selection).is_none()
            {
                self.invalid_model = true;
                self.reasoning_effort = None;
                match context.agent {
                    Agent::ShiJu { .. } => self.model = None,
                    Agent::Acp { .. } => *selection = AcpSessionModelSelection::default(),
                }
            } else if let Some((provider_id, _)) =
                selection.model.as_deref().and_then(|model| model.split_once('/'))
                && selection.provider_id.is_none()
            {
                selection.provider_id = Some(provider_id.to_owned());
            } else if selection.model.is_none()
                && selection.provider_id.is_none()
                && matches!(context.agent, Agent::ShiJu { .. })
            {
                self.model = None;
            }
        }
        if !self.efforts_pending(context) && !self.efforts(context).contains(&self.reasoning_effort)
        {
            self.reasoning_effort = None;
        }
    }

    /// Whether the current model can be submitted. Pending and failed catalog reads preserve
    /// the saved value for revalidation when data returns.
    pub fn can_submit(&self, context: Context<'_>) -> bool {
        let model_valid = match self.model.as_ref() {
            None => matches!(context.agent, Agent::ShiJu { .. }),
            Some(selection) if !context.source_supported(selection.source) => false,
            Some(selection) if selection.source == AcpModelSource::CliLocal => true,
            Some(selection) => context.lookup(selection).is_some(),
        };
        model_valid && self.efforts(context).contains(&self.reasoning_effort)
    }

    fn source(&self) -> Option<AcpModelSource> {
        self.model.as_ref().map(|selection| selection.source)
    }

    fn show_models(&self, context: Context<'_>) -> bool {
        context.source_supported(AcpModelSource::SessionModel)
            && (matches!(context.agent, Agent::ShiJu { .. })
                || self.source() == Some(AcpModelSource::SessionModel))
    }

    fn efforts_pending(&self, context: Context<'_>) -> bool {
        if matches!(context.catalog, Catalog::Ready(_)) {
            return false;
        }
        match self.model.as_ref() {
            Some(selection) => {
                selection.source == AcpModelSource::SessionModel && selection.model.is_some()
            }
            None => matches!(context.agent, Agent::ShiJu { default_model: Some(_) }),
        }
    }

    fn efforts(&self, context: Context<'_>) -> Vec<Option<ReasoningEffortDto>> {
        let providers = match context.catalog {
            Catalog::Ready(providers) => providers,
            _ => &[],
        };
        if self.source() == Some(AcpModelSource::CliLocal)
            && context.source_supported(AcpModelSource::CliLocal)
        {
            return context.cli_efforts();
        }

        let model = match self.model.as_ref() {
            Some(selection) if context.source_supported(selection.source) => {
                context.lookup(selection).and(selection.model.as_deref())
            }
            None => match context.agent {
                Agent::ShiJu { default_model } => {
                    default_model.filter(|model| context.model(model).is_some())
                }
                Agent::Acp { .. } => None,
            },
            _ => None,
        };
        let Some(model) = model else { return vec![None] };
        let mut levels = model_reasoning_effort_options(providers, model);
        if let Agent::Acp { backend, .. } = context.agent {
            levels.retain(|effort| reasoning_effort_options(backend).contains(effort));
        }
        levels
    }

    /// Map the view's actions into the owning form and return this task from its update handler.
    /// Use a stable, unique id for each picker in the form. Model selection keeps the popup
    /// open so the user can adjust the newly selected model's reasoning effort.
    pub fn update<Message: 'static>(
        &mut self,
        context: Context<'_>,
        id: &str,
        action: Action,
    ) -> Task<Message> {
        self.reconcile(context);
        match action {
            Action::Open => {
                self.open = true;
                return focus::focus(self.initial_focus(context, id));
            }
            Action::Close => {
                self.open = false;
                return focus::focus(focus::id(id, "trigger"));
            }
            Action::Source(source)
                if matches!(context.agent, Agent::Acp { .. })
                    && context.source_supported(source)
                    && self.source() != Some(source) =>
            {
                self.model = Some(AcpSessionModelSelection { source, ..Default::default() });
                self.invalid_model = false;
            }
            Action::DefaultModel if matches!(context.agent, Agent::ShiJu { .. }) => {
                self.model = None;
                self.invalid_model = false;
            }
            Action::Model { provider_id, model } if self.show_models(context) => {
                let selection = AcpSessionModelSelection {
                    source: AcpModelSource::SessionModel,
                    model: Some(format!("{provider_id}/{model}")),
                    provider_id: Some(provider_id),
                };
                if context.lookup(&selection).is_some() {
                    self.model = Some(selection);
                    self.invalid_model = false;
                }
            }
            Action::Reasoning(effort) if self.efforts(context).contains(&effort) => {
                self.reasoning_effort = effort;
            }
            _ => {}
        }

        self.reconcile(context);
        Task::none()
    }

    fn initial_focus(&self, context: Context<'_>, id: &str) -> iced::widget::Id {
        let target = if self.efforts(context).len() > 1 {
            "reasoning"
        } else if context.source_supported(AcpModelSource::CliLocal) {
            "native"
        } else if matches!(context.agent, Agent::Acp { .. })
            && context.source_supported(AcpModelSource::SessionModel)
        {
            "shiju"
        } else if matches!(context.agent, Agent::ShiJu { .. }) {
            "default"
        } else {
            "trigger"
        };
        focus::id(id, target)
    }

    pub fn view(&self, context: Context<'_>, i18n: I18n, id: &str) -> Element<'static, Action> {
        let efforts = self.efforts(context);
        let (model_label, icon) = match self.model.as_ref() {
            Some(selection) if selection.source == AcpModelSource::CliLocal => (
                i18n.__("智能体原生模型").to_owned(),
                super::composer_icons::ComposerIcon::Agent.svg(BOTTOM_BAR_ICON_SIZE),
            ),
            Some(selection) => {
                let provider = selection.provider_id.as_deref().unwrap_or_default();
                let label = context.lookup(selection).map_or_else(
                    || selection.model.as_deref().unwrap_or(i18n.__("选择模型")).to_owned(),
                    |model| model.name.clone(),
                );
                (label, themed_svg_handle(provider_logo_handle(provider), BOTTOM_BAR_ICON_SIZE))
            }
            None => (
                i18n.__(if matches!(context.agent, Agent::ShiJu { .. }) {
                    "默认模型"
                } else {
                    "选择模型"
                })
                .to_owned(),
                themed_svg_handle(auto_icon(), BOTTOM_BAR_ICON_SIZE),
            ),
        };
        let current = self.reasoning_effort.filter(|effort| efforts.contains(&Some(*effort)));
        let label = (efforts.len() > 1).then(|| localized_reasoning_effort_label(i18n, current));
        let toggle = if self.open { Action::Close } else { Action::Open };
        let trigger =
            composer_model_button(icon.into(), model_label, label, self.open, toggle.clone());
        let trigger = Focus::target(trigger, focus::id(id, "trigger"), move |key| {
            focus::activate(key).then(|| toggle.clone())
        });
        let panel = if self.open {
            self.panel(context, i18n, id, &efforts, current)
        } else {
            Space::new().into()
        };
        BelowOverlay::new(trigger, panel)
            .show(self.open)
            .within_window()
            .align_right(true)
            .gap(7.0)
            .capture_keyboard()
            .dismiss_on_escape()
            .on_close(Action::Close)
            .into()
    }

    fn panel(
        &self,
        context: Context<'_>,
        i18n: I18n,
        id: &str,
        efforts: &[Option<ReasoningEffortDto>],
        current: Option<ReasoningEffortDto>,
    ) -> Element<'static, Action> {
        use iced::keyboard::key::Named;
        let mut items = keyed_column(Vec::<(&str, Element<'static, Action>)>::new())
            .spacing(6)
            .width(Length::Fill);
        if efforts.len() > 1 {
            let effective = self
                .model
                .as_ref()
                .and_then(|selection| selection.model.as_deref())
                .unwrap_or_else(|| match context.agent {
                    Agent::ShiJu { default_model } => default_model.unwrap_or_default(),
                    Agent::Acp { backend, .. } => backend,
                });
            let reasoning = reasoning_effort_control(i18n, Some(id), effective, efforts, current)
                .map(|reasoning_message::Message::Selected(value)| Action::Reasoning(value));
            let efforts = efforts.to_vec();
            items = items.push(
                "reasoning",
                Focus::target(reasoning, focus::id(id, "reasoning"), move |key| {
                    let index = efforts.iter().position(|effort| *effort == current).unwrap_or(0);
                    let next = match key {
                        Named::ArrowUp | Named::ArrowRight => (index + 1).min(efforts.len() - 1),
                        Named::ArrowDown | Named::ArrowLeft => index.saturating_sub(1),
                        Named::Home => 0,
                        Named::End => efforts.len() - 1,
                        _ => return None,
                    };
                    Some(Action::Reasoning(efforts[next]))
                }),
            );
        }
        if let Agent::Acp { sources, .. } = context.agent {
            items = items.push(
                "source",
                text(i18n.__("模型来源")).size(12).style(settings_muted_text_style),
            );
            for (source, key, reason_key, label) in [
                (AcpModelSource::CliLocal, "native", "native-unavailable", "智能体原生模型"),
                (AcpModelSource::SessionModel, "shiju", "shiju-unavailable", "识矩模型"),
            ] {
                items = items.push(
                    key,
                    choice(
                        focus::id(id, key),
                        text(i18n.__(label)).size(13).into(),
                        self.source() == Some(source),
                        context.source_supported(source).then_some(Action::Source(source)),
                    ),
                );
                if let Some(reason) =
                    sources.unwrap_or_default().iter().find_map(|capability| match capability {
                        AcpModelSourceCapability::Unsupported { source: value, reason }
                            if *value == source =>
                        {
                            Some(*reason)
                        }
                        _ => None,
                    })
                {
                    items = items.push(reason_key, status(i18n.__(reason.message())));
                }
            }
            if sources.is_none() {
                items = items.push("sources-status", status(i18n.__("加载中…")));
            } else if sources.is_some_and(<[_]>::is_empty) {
                items = items.push("sources-status", status(i18n.__("不可用")));
            }
        } else {
            items = items.push(
                "default",
                choice(
                    focus::id(id, "default"),
                    text(i18n.__("默认模型")).size(13).into(),
                    self.model.is_none(),
                    Some(Action::DefaultModel),
                ),
            );
        }
        if self.invalid_model {
            items = items.push("invalid", status(i18n.__("所选模型不可用或已禁用")));
        }
        let header = container(items).padding([0, 7]).width(Length::Fill);
        let mut content = column![header].spacing(6);
        if self.show_models(context) {
            content = content.push(self.model_list(context, i18n, id));
        }
        Focus::scope(
            container(content).padding(8).width(326).max_height(420).style(popover_style).into(),
        )
    }

    fn model_list(&self, context: Context<'_>, i18n: I18n, id: &str) -> Element<'static, Action> {
        let mut items = column![].spacing(6).width(Length::Fill);
        let mut models = context.models().peekable();
        match context.catalog {
            Catalog::Loading => items = items.push(status(i18n.__("加载中…"))),
            Catalog::Unavailable => items = items.push(status(i18n.__("无法读取识矩模型目录"))),
            Catalog::Ready(_) if models.peek().is_none() => {
                items = items.push(status(i18n.__("暂无可选模型（请先在系统设置里启用模型）")));
            }
            Catalog::Ready(_) => {}
        }
        for (provider, model) in models {
            let reference = format!("{}/{}", provider.id, model.id);
            let selected = self
                .model
                .as_ref()
                .is_some_and(|selection| selection.model.as_deref() == Some(reference.as_str()));
            let label = row![
                themed_svg_handle(provider_logo_handle(&provider.id), 16.0),
                column![
                    text(model.name.clone()).size(13).wrapping(text::Wrapping::WordOrGlyph),
                    text(provider.name.clone())
                        .size(11)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .style(settings_muted_text_style),
                ]
                .spacing(2),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            let key = format!("model:{reference}");
            items = items.push(choice(
                focus::id(id, &key),
                label.into(),
                selected,
                Some(Action::Model { provider_id: provider.id.clone(), model: model.id.clone() }),
            ));
        }
        scrollable(container(items).padding([0, 7]).width(Length::Fill))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .into()
    }
}

fn choice(
    id: iced::widget::Id,
    label: Element<'static, Action>,
    selected: bool,
    action: Option<Action>,
) -> Element<'static, Action> {
    let button = button(label)
        .width(Length::Fill)
        .padding([6, 8])
        .style(move |theme, status| {
            let mut style = selectable_list_button_style(theme, status, selected);
            if status == button::Status::Disabled {
                style.text_color = theme.palette().text.scale_alpha(0.55);
            }
            style
        })
        .on_press_maybe(action.clone());
    match action {
        Some(action) => Focus::target(button.into(), id, move |key| {
            focus::activate(key).then(|| action.clone())
        }),
        None => button.into(),
    }
}

fn status(label: &'static str) -> Element<'static, Action> {
    container(text(label).size(12).style(settings_muted_text_style)).padding([4, 8]).into()
}
