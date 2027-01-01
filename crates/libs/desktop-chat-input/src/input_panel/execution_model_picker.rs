use desktop_i18n::I18n;
use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{Id, column, container, operation, text};
use iced::{Element, Length, Task};
use std::collections::BTreeSet;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpSessionModelSelection,
};
use vw_api_chat_identity::ReasoningEffortDto;

use super::acp_options::{model_source_description, model_source_label, model_source_switch};
use super::agent_models::Agents;
use super::icons::{icon_svg, provider_logo_handle, themed_svg_handle};
use super::model_views::{
    CatalogAction, CatalogBrowser, ModelSettingsAction, composer_model_button, model_picker_panel,
};
use super::reasoning_message;
use super::reasoning_selector::{
    model_reasoning_effort_options, reasoning_effort_control, reasoning_effort_options,
    selected_effort_label,
};
use super::surface_styles::BOTTOM_BAR_ICON_SIZE;

#[path = "execution_model_picker_focus.rs"]
mod focus;
#[path = "execution_model_picker_native.rs"]
mod native;
use focus::Focus;
pub use native::{NativeAction, NativeRequest};
pub use desktop_session::message::chat::native::{NativeReply, NativeScope};
pub fn control_id(picker: &str, target: &str) -> Id {
    focus::id(picker, target)
}

pub(super) fn picker_scope<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    Focus::scope(content)
}

fn effort_key(key: iced::keyboard::key::Named, index: usize, count: usize) -> Option<usize> {
    use iced::keyboard::key::Named;
    let last = count.checked_sub(1)?;
    match key {
        Named::ArrowUp | Named::ArrowRight => Some((index + 1).min(last)),
        Named::ArrowDown | Named::ArrowLeft => Some(index.saturating_sub(1)),
        Named::Home => Some(0),
        Named::End => Some(last),
        _ => None,
    }
}

pub(super) fn focusable_trigger<'a, M: Clone + 'a>(
    trigger: Element<'a, M>,
    id: iced::widget::Id,
    activation: M,
) -> Element<'a, M> {
    Focus::target(trigger, id, move |key| focus::activate(key).then(|| activation.clone()))
}

#[derive(Clone, Copy)]
pub enum Agent<'a> {
    ShiJu { default_model: Option<&'a str> },
    Acp { backend: &'a str, sources: Option<&'a [AcpModelSourceCapability]> },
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
    pub model: Option<AcpSessionModelSelection>,
    pub reasoning_effort: Option<ReasoningEffortDto>,
    pub open: bool,
    native: native::Native,
    invalid_model: bool,
    query: String,
    collapsed: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Native(NativeAction),
    Open,
    Close,
    Source(AcpModelSource),
    Model { provider_id: String, model: String },
    Search(String),
    ToggleProvider(String),
    Settings(ModelSettingsAction),
    DefaultModel,
    Reasoning(Option<ReasoningEffortDto>),
}

impl From<CatalogAction> for Action {
    fn from(action: CatalogAction) -> Self {
        match action {
            CatalogAction::Search(query) => Self::Search(query),
            CatalogAction::ToggleProvider(provider) => Self::ToggleProvider(provider),
            CatalogAction::Select { provider_id, model } => Self::Model { provider_id, model },
            CatalogAction::Settings(action) => Self::Settings(action),
        }
    }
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
                    .filter(move |model| self.model_allowed(provider, model))
                    .map(move |model| (provider, model))
            },
        )
    }

    fn model_allowed(&self, provider: &ProviderModelsSummary, model: &ModelSummary) -> bool {
        model.enabled
            && model.supports_text_chat()
            && model.detail["status"] != "unavailable"
            && (matches!(self.agent, Agent::ShiJu { .. }) || acp_catalog_model(provider, model))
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
}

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

    pub fn restore_selection(&mut self, saved: Self) {
        self.model = saved.model;
        self.reasoning_effort = saved.reasoning_effort;
        self.invalid_model = saved.invalid_model;
        self.restore_native(saved.native.acp_native_selection().cloned());
    }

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
        match context.agent {
            Agent::Acp { backend, .. }
                if self.source(context) == Some(AcpModelSource::CliLocal) =>
            {
                self.native.bind(backend);
            }
            _ => self.native.clear(),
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

    pub fn can_submit(&self, context: Context<'_>) -> bool {
        let model_valid = match self.model.as_ref() {
            None => matches!(context.agent, Agent::ShiJu { .. }),
            Some(selection) if !context.source_supported(selection.source) => false,
            Some(selection) if selection.source == AcpModelSource::CliLocal => {
                matches!(context.agent, Agent::Acp { backend, .. } if self.native.ready(backend))
            }
            Some(selection) => context.lookup(selection).is_some(),
        };
        model_valid && self.efforts(context).contains(&self.reasoning_effort)
    }

    fn source(&self, context: Context<'_>) -> Option<AcpModelSource> {
        self.model.as_ref().map(|selection| selection.source).or_else(|| {
            matches!(context.agent, Agent::Acp { .. }).then_some(AcpModelSource::SessionModel)
        })
    }

    fn next_source(&self, context: Context<'_>) -> Option<AcpModelSource> {
        [AcpModelSource::CliLocal, AcpModelSource::SessionModel].into_iter().find(|&source| {
            self.source(context) != Some(source) && context.source_supported(source)
        })
    }

    fn show_models(&self, context: Context<'_>) -> bool {
        context.source_supported(AcpModelSource::SessionModel)
            && (matches!(context.agent, Agent::ShiJu { .. })
                || self.source(context) == Some(AcpModelSource::SessionModel))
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
        if self.source(context) == Some(AcpModelSource::CliLocal)
            && context.source_supported(AcpModelSource::CliLocal)
        {
            return vec![None];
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

    pub fn update<Message: iced::advanced::graphics::futures::MaybeSend + 'static>(
        &mut self,
        context: Context<'_>,
        id: &str,
        action: Action,
    ) -> Task<Message> {
        self.reconcile(context);
        let native = self.source(context) == Some(AcpModelSource::CliLocal)
            && context.source_supported(AcpModelSource::CliLocal);
        match action {
            Action::Native(action) if native => {
                self.native.start(action);
            }
            Action::Open => {
                self.open = true;
                if native {
                    self.native.start(NativeAction::Load);
                }
                return focus::focus(self.initial_focus(context, id));
            }
            Action::Close | Action::Settings(_) => {
                self.native.cancel_load();
                self.open = false;
                return focus::unfocus(focus::id(id, "trigger"));
            }
            Action::Search(query) => {
                let changed = self.query != query;
                self.query = query;
                if changed {
                    return operation::snap_to(
                        focus::id(id, "scroll"),
                        operation::RelativeOffset::START,
                    );
                }
                return Task::none();
            }
            Action::ToggleProvider(provider) => {
                if !self.collapsed.remove(&provider) {
                    self.collapsed.insert(provider);
                }
                return Task::none();
            }
            Action::Source(source)
                if matches!(context.agent, Agent::Acp { .. })
                    && context.source_supported(source)
                    && self.source(context) != Some(source) =>
            {
                self.query.clear();
                self.collapsed.clear();
                self.reasoning_effort = None;
                self.native.clear();
                self.model = Some(AcpSessionModelSelection { source, ..Default::default() });
                self.invalid_model = false;
                self.reconcile(context);
                if source == AcpModelSource::CliLocal && self.open {
                    self.native.start(NativeAction::Load);
                }
                return focus::focus(self.initial_focus(context, id));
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
        let target = if self.show_models(context)
            || self.source(context) == Some(AcpModelSource::CliLocal)
        {
            "search"
        } else if self.efforts(context).len() > 2 {
            "reasoning"
        } else if matches!(context.agent, Agent::ShiJu { .. }) {
            "default"
        } else if self.next_source(context).is_some() {
            "source"
        } else {
            "trigger"
        };
        focus::id(id, target)
    }

    pub fn dismiss(&mut self) {
        self.open = false;
        self.native.cancel_load();
    }

    pub fn session_view<M: Clone + 'static>(
        &self,
        i18n: I18n,
        id: &str,
        editable: bool,
        agents: Agents<M>,
        emit: impl Fn(Action) -> M + 'static,
    ) -> Element<'static, M> {
        let toggle = if self.open { Action::Close } else { Action::Open };
        let trigger = super::model_views::native_model_button(
            self,
            agents.badge(),
            i18n,
            false,
            self.open,
            emit(toggle.clone()),
        );
        let trigger = focusable_trigger(trigger, focus::id(id, "trigger"), emit(toggle));
        let close = emit(Action::Close);
        let panel = self.open.then(|| {
            let models = self.native_popover(i18n, id, editable, None, None, |action| action);
            agents.panel(i18n, id, models.map(emit))
        });
        super::composer::Picker::new(panel, close).align_right().view(trigger)
    }

    pub fn view(&self, context: Context<'_>, i18n: I18n, id: &str) -> Element<'static, Action> {
        self.view_with_agents(context, i18n, id, None, |action| action)
    }

    pub fn view_with_agents<M: Clone + 'static>(
        &self,
        context: Context<'_>,
        i18n: I18n,
        id: &str,
        agents: Option<Agents<M>>,
        emit: impl Fn(Action) -> M + 'static,
    ) -> Element<'static, M> {
        let badge = agents.as_ref().and_then(Agents::badge);
        let efforts = self.efforts(context);
        let current = self.reasoning_effort.filter(|effort| efforts.contains(&Some(*effort)));
        let toggle = if self.open { Action::Close } else { Action::Open };
        let trigger = if self.source(context) == Some(AcpModelSource::CliLocal) {
            super::model_views::native_model_button(
                self,
                badge,
                i18n,
                false,
                self.open,
                emit(toggle.clone()),
            )
        } else {
            let (model_label, icon) = match self.model.as_ref() {
                Some(selection) => {
                    let provider = selection.provider_id.as_deref().unwrap_or_default();
                    let label = context.lookup(selection).map_or_else(
                        || selection.model.as_deref().unwrap_or(i18n.__("选择模型")).to_owned(),
                        |model| model.name.clone(),
                    );
                    (label, themed_svg_handle(provider_logo_handle(provider), BOTTOM_BAR_ICON_SIZE))
                }
                None => match context.agent {
                    Agent::ShiJu { default_model: Some(reference) } => {
                        let providers = match context.catalog {
                            Catalog::Ready(providers) => providers,
                            _ => &[],
                        };
                        let provider =
                            super::model_popover::model_provider_icon_id(providers, reference);
                        (
                            super::model_popover::model_toggle_label(providers, reference),
                            themed_svg_handle(
                                provider_logo_handle(&provider),
                                BOTTOM_BAR_ICON_SIZE,
                            ),
                        )
                    }
                    agent => (
                        i18n.__(if matches!(agent, Agent::ShiJu { .. }) {
                            "默认模型"
                        } else {
                            "选择模型"
                        })
                        .to_owned(),
                        icon_svg(desktop_assets::assets::Icon::Sliders, BOTTOM_BAR_ICON_SIZE),
                    ),
                },
            };
            let label = (efforts.len() > 1).then(|| selected_effort_label(i18n, &efforts, current));
            composer_model_button(
                badge.map(|agent| agent.label),
                icon.into(),
                model_label,
                label,
                false,
                self.open,
                emit(toggle.clone()),
            )
        };
        let trigger = focusable_trigger(trigger, focus::id(id, "trigger"), emit(toggle));
        let close = emit(Action::Close);
        let panel = self.open.then(|| {
            let models = self.panel(context, i18n, id, &efforts, current).map(emit);
            match agents {
                Some(agents) => agents.panel(i18n, id, models),
                None => Focus::scope(
                    container(models)
                        .style(super::styles::popover_style)
                        .width(320)
                        .height(500)
                        .into(),
                ),
            }
        });
        super::composer::Picker::new(panel, close).align_right().view(trigger)
    }

    fn panel(
        &self,
        context: Context<'_>,
        i18n: I18n,
        id: &str,
        efforts: &[Option<ReasoningEffortDto>],
        current: Option<ReasoningEffortDto>,
    ) -> Element<'static, Action> {
        let reasoning = (efforts.len() > 1).then(|| {
            let effective = self
                .model
                .as_ref()
                .and_then(|selection| selection.model.as_deref())
                .unwrap_or_else(|| match context.agent {
                    Agent::ShiJu { default_model } => default_model.unwrap_or_default(),
                    Agent::Acp { backend, .. } => backend,
                });
            let control = reasoning_effort_control(i18n, Some(id), effective, efforts, current)
                .map(|reasoning_message::Message::Selected(value)| Action::Reasoning(value));
            let items = super::reasoning_selector::reasoning_effort_items(efforts, current);
            if items.len() <= 1 {
                return control;
            }
            Focus::target(control, focus::id(id, "reasoning"), move |key| {
                let index = items.iter().position(|item| item.selected).unwrap_or(0);
                let next = effort_key(key, index, items.len())?;
                Some(Action::Reasoning(items[next].value))
            })
        });
        let mut controls = Vec::new();
        let source_switch = if let Agent::Acp { sources, .. } = context.agent {
            let current = self.source(context);
            let mut description = model_source_description(i18n).to_owned();
            let mut unavailable_reason = i18n.__("不可用");
            for capability in sources.unwrap_or_default() {
                if let AcpModelSourceCapability::Unsupported { source, reason } = capability {
                    let label = model_source_label(i18n, Some(*source));
                    description.push_str(&format!("\n{label} ({})", i18n.__(reason.message())));
                    if current == Some(*source) {
                        unavailable_reason = i18n.__(reason.message());
                    }
                }
            }
            if sources.is_none() {
                controls.push(status(i18n.__("加载中…")));
            } else if current.is_some_and(|source| !context.source_supported(source)) {
                controls.push(status(unavailable_reason));
            }
            Some(model_source_switch(
                i18n,
                current,
                self.next_source(context).map(Action::Source),
                description,
                Some(focus::id(id, "source")),
            ))
        } else {
            let action = Action::DefaultModel;
            let button = super::acp_options::model_source_option(
                i18n.__("默认模型"),
                self.model.is_none(),
                Some(action.clone()),
            );
            controls.push(focusable_trigger(button.into(), focus::id(id, "default"), action));
            None
        };
        if self.source(context) == Some(AcpModelSource::CliLocal)
            && context.source_supported(AcpModelSource::CliLocal)
        {
            return self.native_popover(i18n, id, true, source_switch, None, |action| action);
        }
        if self.invalid_model {
            controls.push(status(i18n.__("所选模型不可用或已禁用")));
        }
        let controls =
            (!controls.is_empty()).then(|| column(controls).spacing(6).width(Length::Fill).into());

        let catalog = self.show_models(context).then(|| CatalogBrowser {
            providers: match context.catalog {
                Catalog::Ready(providers) => providers,
                _ => &[],
            },
            query: &self.query,
            collapsed: &self.collapsed,
            loading: matches!(context.catalog, Catalog::Loading),
            unavailable: matches!(context.catalog, Catalog::Unavailable)
                .then(|| i18n.__("无法读取识矩模型目录")),
            selected: self.model.as_ref().and_then(|model| model.model.as_deref()),
            can_select: true,
            started: false,
            search_id: focus::id(id, "search"),
            scroll_id: focus::id(id, "scroll"),
            focus_prefix: Some(id),
        });
        model_picker_panel(
            i18n,
            catalog,
            None,
            reasoning,
            controls,
            source_switch,
            |provider, model| context.model_allowed(provider, model),
            Action::from,
        )
    }
}

fn status(label: &'static str) -> Element<'static, Action> {
    container(text(label).size(12).style(settings_muted_text_style)).padding([4, 8]).into()
}
