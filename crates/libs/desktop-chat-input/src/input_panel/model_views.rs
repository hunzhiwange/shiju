use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use std::collections::BTreeSet;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::svg;
use iced::widget::{
    Id, Space, button, column, container, mouse_area, row, scrollable, stack, text, text_input,
};
use iced::{Alignment, Element, Length, Padding, Theme};

use desktop_assets::assets::Icon;
use super::composer_icons::ComposerIcon;
use super::surface_styles::{BOTTOM_BAR_ICON_BUTTON_SIZE, BOTTOM_BAR_ICON_SIZE, composer_selector_button_style};
use super::icons::{
    icon_svg, provider_logo_handle, themed_svg_handle,
};
use super::styles::{
    popover_style,
    selectable_list_button_style, selector_chevron_color, selector_label_font,
    square_icon_button_style,
};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, SettingsSelectLabel, settings_divider,
    settings_muted_text_style, settings_text_input_style,
};
use desktop_ui_controls::tooltip::{ModelCapabilities, model_tooltip};
use desktop_i18n::I18n;
use super::session_lock_tooltip;
use super::model_popover::*;


#[derive(Debug, Clone)]
pub enum Action {
    ToggleModelPopover, ModelQueryChanged(String), ToggleInputModelProvider(String),
    ModelSelected(String), OpenSystemSettingsModelDetail(String, String),
    ManageModels, ConnectProvider,
}
pub struct ModelPopoverInput<'a> {
    pub settings: &'a desktop_settings_providers::state::ModelSettingsState,
    pub i18n: I18n, pub cli_local: bool, pub started: bool,
    pub can_select: bool, pub is_acp: bool,
}
pub fn model_toggle_button<Message: Clone + 'static>(
    i18n: I18n, providers: &[desktop_settings_providers::state::ProviderModelsSummary],
    cli_local: bool, model: &str, expanded: bool,
    reasoning_label: Option<&str>,
    emit: fn(Action) -> Message,
) -> Element<'static, Message> {
    let (model_icon_svg, toggle_label) = model_toggle_content(i18n, providers, cli_local, model);
    composer_model_button(
        model_icon_svg.into(),
        toggle_label,
        reasoning_label,
        expanded,
        emit(Action::ToggleModelPopover),
    )
}

fn model_toggle_content(
    i18n: I18n,
    providers: &[ProviderModelsSummary],
    cli_local: bool,
    model: &str,
) -> (iced::widget::Svg<'static>, String) {
    let toggle_label = if cli_local {
        i18n.__("智能体原生模型").to_owned()
    } else if model.is_empty() {
        i18n.__("选择模型").to_owned()
    } else {
        model_toggle_label(providers, model)
    };

    let model_icon_svg = if cli_local {
        ComposerIcon::Agent.svg(BOTTOM_BAR_ICON_SIZE)
    } else {
        let provider_id = model_provider_icon_id(providers, model);
        themed_svg_handle(provider_logo_handle(&provider_id), BOTTOM_BAR_ICON_SIZE)
    };

    (model_icon_svg, toggle_label)
}

pub fn compact_model_button<Message: Clone + 'static>(
    i18n: I18n,
    providers: &[ProviderModelsSummary],
    cli_local: bool,
    model: &str,
    expanded: bool,
    reasoning_label: Option<&str>,
    emit: fn(Action) -> Message,
) -> Element<'static, Message> {
    let (icon, mut label) = model_toggle_content(i18n, providers, cli_local, model);
    if let Some(level) = reasoning_label {
        label.push_str(" · ");
        label.push_str(level);
    }
    super::panel::composer_icon_toggle(icon, label, expanded, Some(emit(Action::ToggleModelPopover)))
}

/// Both chat layouts use the same confirmed names as the form trigger.
pub fn native_model_button<M: Clone + 'static>(
    picker: &super::execution_model_picker::Picker,
    i18n: I18n, compact: bool, expanded: bool, toggle: M,
) -> Element<'static, M> {
    let (mut label, detail) = picker.native_summary(i18n);
    let icon = ComposerIcon::Agent.svg(BOTTOM_BAR_ICON_SIZE);
    if compact {
        if let Some(detail) = detail {
            label.push_str(" · ");
            label.push_str(&detail);
        }
        super::panel::composer_icon_toggle(icon, label, expanded, Some(toggle))
    } else {
        composer_model_button(icon.into(), label, detail.as_deref(), expanded, toggle)
    }
}

pub fn composer_model_button<Message: Clone + 'static>(
    icon: Element<'static, Message>,
    label: String,
    reasoning_label: Option<&str>,
    expanded: bool,
    on_press: Message,
) -> Element<'static, Message> {
    model_control(icon, label, reasoning_label, expanded, Some(on_press))
}

pub fn fixed_model<Message: Clone + 'static>(
    i18n: I18n,
    providers: &[ProviderModelsSummary],
    cli_local: bool,
    model: Option<&str>,
    reasoning_label: Option<&str>,
) -> Element<'static, Message> {
    let (icon, label) = if cli_local {
        (ComposerIcon::Agent.svg(BOTTOM_BAR_ICON_SIZE), i18n.__("智能体原生模型").to_owned())
    } else if let Some(model) = model {
        let provider = model_provider_icon_id(providers, model);
        (
            themed_svg_handle(provider_logo_handle(&provider), BOTTOM_BAR_ICON_SIZE),
            model_toggle_label(providers, model),
        )
    } else {
        (ComposerIcon::Agent.svg(BOTTOM_BAR_ICON_SIZE), i18n.__("客户端模型").to_owned())
    };
    model_control(icon.into(), label, reasoning_label, false, None)
}

fn model_control<Message: Clone + 'static>(
    icon: Element<'static, Message>,
    label: String,
    reasoning_label: Option<&str>,
    expanded: bool,
    on_press: Option<Message>,
) -> Element<'static, Message> {
    const MODEL_LABEL_MAX_WIDTH: f32 = 148.0;
    const LEVEL_LABEL_MAX_WIDTH: f32 = 64.0;
    const CHEVRON_SIZE: f32 = 11.0;
    const GAP: f32 = 6.0;
    let model_name = container(
        SingleLineLabel::new(label, 12.0)
            .font(selector_label_font())
            .shrink(),
    )
    .max_width(MODEL_LABEL_MAX_WIDTH)
    .padding(Padding::ZERO.top(2.0));
    let (label_content, label_max_width): (Element<'static, Message>, f32) =
        if let Some(level) = reasoning_label {
            let level = container(SingleLineLabel::new(level.to_owned(), 11.0).shrink())
                .max_width(LEVEL_LABEL_MAX_WIDTH)
                .style(|theme: &Theme| container::Style {
                    text_color: Some(theme.palette().text.scale_alpha(0.62)),
                    ..Default::default()
                });
            (
                row![model_name, level]
                    .spacing(GAP)
                    .align_y(Alignment::Center)
                    .into(),
                MODEL_LABEL_MAX_WIDTH + GAP + LEVEL_LABEL_MAX_WIDTH,
            )
        } else {
            (model_name.into(), MODEL_LABEL_MAX_WIDTH)
        };
    let label: Element<'_, Message> = if on_press.is_some() {
        let chevron = icon_svg(
            if expanded { Icon::ChevronUp } else { Icon::ChevronDown },
            CHEVRON_SIZE,
        )
        .style(move |theme: &Theme, _| svg::Style {
            color: Some(selector_chevron_color(theme, expanded)),
        });
        let trailing_width = CHEVRON_SIZE + GAP;
        stack![
            container(label_content)
                .max_width(label_max_width + trailing_width)
                .padding(Padding { right: trailing_width, ..Padding::ZERO }),
            container(chevron).align_right(Length::Fill).center_y(Length::Fill),
        ]
        .into()
    } else {
        label_content
    };

    button(container(row![icon, label].spacing(GAP).align_y(Alignment::Center))
        .center_y(BOTTOM_BAR_ICON_BUTTON_SIZE))
        .style(move |theme: &Theme, status| composer_selector_button_style(theme, status, expanded))
        .padding([0, 10])
        .on_press_maybe(on_press)
        .into()
}

pub fn model_search_id() -> iced::widget::Id {
    iced::widget::Id::new("composer-model-search")
}

fn model_option<'a, M: Clone + 'a>(
    i18n: I18n,
    model: &ModelSummary,
    selected: bool,
    on_pick: Option<M>,
) -> iced::widget::Button<'a, M> {
    let metadata =
        model_media_labels(model).map(|label| i18n.__(label)).collect::<Vec<_>>().join(" · ");
    let mut label = column![SettingsSelectLabel::new(truncated_model_name(&model.name))]
        .spacing(2)
        .width(Length::Fill);
    let height = if metadata.is_empty() {
        Length::Fixed(36.0)
    } else {
        label = label.push(text(metadata).size(11).style(settings_muted_text_style));
        Length::Shrink
    };
    let mark: Element<'_, M> =
        if selected { icon_svg(Icon::Check, 14.0).into() } else { Space::new().width(14).into() };
    let enabled = on_pick.is_some();
    button(row![label, mark].spacing(8).align_y(Alignment::Center))
        .padding([6, 8])
        .height(height)
        .width(Length::Fill)
        .style(move |theme: &Theme, status: iced::widget::button::Status| {
            let mut style = selectable_list_button_style(theme, status, selected);
            if !enabled && !selected {
                style.text_color = theme.palette().text.scale_alpha(0.55);
            }
            style
        })
        .on_press_maybe(on_pick)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelSettingsAction {
    Detail(String, String),
    ConnectProvider,
    ManageModels,
}

pub(super) enum CatalogAction {
    Search(String),
    ToggleProvider(String),
    Select { provider_id: String, model: String },
    Settings(ModelSettingsAction),
}

pub(super) struct CatalogBrowser<'a> {
    pub providers: &'a [ProviderModelsSummary],
    pub query: &'a str,
    pub collapsed: &'a BTreeSet<String>,
    pub loading: bool,
    pub unavailable: Option<&'static str>,
    pub selected: Option<&'a str>,
    pub can_select: bool,
    pub started: bool,
    pub search_id: Id,
    pub scroll_id: Id,
    pub focus_prefix: Option<&'a str>,
}

pub fn model_popover_content<'a, Message: Clone + 'static>(
    input: ModelPopoverInput<'a>,
    model: &str,
    source: Element<'a, Message>,
    reasoning: Option<Element<'a, Message>>,
    emit: fn(Action) -> Message,
) -> Element<'a, Message> {
    let i18n = input.i18n;
    let catalog = (!input.cli_local).then(|| CatalogBrowser {
        providers: &input.settings.providers,
        query: &input.settings.query,
        collapsed: &input.settings.input_collapsed_provider_ids,
        loading: input.settings.loading,
        unavailable: None,
        selected: (!model.is_empty()).then_some(model),
        can_select: input.can_select,
        started: input.started,
        search_id: model_search_id(),
        scroll_id: Id::new("input_panel_model_popover_scroll"),
        focus_prefix: None,
    });
    model_picker_panel(
        i18n,
        catalog,
        None,
        reasoning,
        None,
        input.is_acp.then_some(source),
        |_, model| model.supports_text_chat(),
        move |action| {
            emit(match action {
                CatalogAction::Search(query) => Action::ModelQueryChanged(query),
                CatalogAction::ToggleProvider(provider) => {
                    Action::ToggleInputModelProvider(provider)
                }
                CatalogAction::Select { provider_id, model } => {
                    Action::ModelSelected(format!("{provider_id}/{model}"))
                }
                CatalogAction::Settings(ModelSettingsAction::Detail(provider, model)) => {
                    Action::OpenSystemSettingsModelDetail(provider, model)
                }
                CatalogAction::Settings(ModelSettingsAction::ConnectProvider) => {
                    Action::ConnectProvider
                }
                CatalogAction::Settings(ModelSettingsAction::ManageModels) => Action::ManageModels,
            })
        },
    )
}

pub(super) fn model_picker_panel<'a, M: Clone + 'a>(
    i18n: I18n,
    catalog: Option<CatalogBrowser<'_>>,
    native: Option<(&str, &str)>,
    reasoning: Option<Element<'a, M>>,
    controls: Option<Element<'a, M>>,
    footer_leading: Option<Element<'a, M>>,
    eligible: impl Fn(&ProviderModelsSummary, &ModelSummary) -> bool,
    emit: impl Fn(CatalogAction) -> M + Clone + 'a,
) -> Element<'a, M> {
    let footer_button = |icon, label, action, horizontal_padding| {
        button(
            row![icon_svg(icon, 12.0), text(i18n.__(label)).size(12)]
                .spacing(3)
                .align_y(Alignment::Center),
        )
        .padding([5, horizontal_padding])
        .style(|theme, status| square_icon_button_style(theme, status, true))
        .on_press(emit(CatalogAction::Settings(action)))
    };
    let footer = (catalog.is_some() || footer_leading.is_some()).then(|| {
        let settings = row![
            footer_button(Icon::Plus, "供应商", ModelSettingsAction::ConnectProvider, 3),
            footer_button(Icon::Sliders, "模型", ModelSettingsAction::ManageModels, 6),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .wrap()
        .align_x(Alignment::End);
        row(footer_leading)
            .push(container(settings).align_right(Length::Fill))
            .spacing(2)
            .into()
    });
    let mut content = column![].spacing(10);
    let (query, search_id, scroll_id) = if let Some(catalog) = &catalog {
        (catalog.query, catalog.search_id.clone(), catalog.scroll_id.clone())
    } else if let Some((query, id)) = native {
        use super::execution_model_picker::control_id;
        (query, control_id(id, "search"), control_id(id, "scroll"))
    } else {
        content = content.extend(reasoning).extend(controls.map(|controls| model_scroll(controls).into()));
        return container(content.extend(footer))
            .style(popover_style)
            .padding(10)
            .width(320)
            .max_height(420)
            .into();
    };
    if let Some(reasoning) = reasoning {
        content = content.push(container(reasoning).padding([0, 7]).width(Length::Fill));
    }

    let search_action = emit.clone();
    let search = text_input(i18n.__("搜索模型…"), query)
        .id(search_id)
        .on_input(move |query| search_action(CatalogAction::Search(query)))
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .width(Length::Fill);
    let mut body = column![].spacing(10);
    if let Some(catalog) = &catalog {
        body = body.push(catalog_rows(i18n, catalog, eligible, &emit));
        if controls.is_some() { body = body.push(settings_divider()); }
    }
    if let Some(controls) = controls {
        body = body.push(controls);
    }
    let body = model_scroll(body.into()).height(Length::Fill).id(scroll_id);
    container(content.push(search).push(body).extend(footer))
        .style(popover_style)
        .padding(10)
        .width(320)
        .height(500)
        .into()
}

fn model_scroll<'a, M: 'a>(content: Element<'a, M>) -> iced::widget::Scrollable<'a, M> {
    scrollable(container(content).padding([0, 7]))
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
}

fn catalog_rows<'a, M: Clone + 'a>(
    i18n: I18n,
    catalog: &CatalogBrowser<'_>,
    eligible: impl Fn(&ProviderModelsSummary, &ModelSummary) -> bool,
    emit: impl Fn(CatalogAction) -> M,
) -> Element<'a, M> {
    let query = catalog.query.trim().to_ascii_lowercase();
    let mut rows = column![].spacing(8);
    let mut any_models = false;
    for provider in catalog.providers {
        if !desktop_settings_providers::provider_state::provider_visible(&provider.id) {
            continue;
        }
        if provider.catalog_unavailable() {
            if model_matches_query(&query, &provider.id, &provider.name, "", "") {
                any_models = true;
                rows = rows.push(
                    container(
                        row![
                            themed_svg_handle(provider_logo_handle(&provider.id), 16.0),
                            column![
                                text(provider.name.clone()).size(14),
                                text(i18n.__("账号已连接，模型暂不可用"))
                                    .size(11)
                                    .style(settings_muted_text_style),
                            ]
                            .spacing(3),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([4, 8]),
                );
            }
            continue;
        }
        let mut models = provider
            .models
            .iter()
            .filter(|model| model.enabled && eligible(provider, model))
            .filter(|model| {
                model_matches_query(&query, &provider.id, &provider.name, &model.id, &model.name)
                    || model_media_labels(model).any(|label| {
                        let operation = match label {
                            "图片输出" => "生图",
                            "视频输出" => "生视频",
                            _ => label,
                        };
                        [label, operation].into_iter().any(|key| {
                            key.contains(query.as_str())
                                || i18n.__(key).to_ascii_lowercase().contains(query.as_str())
                        })
                    })
            })
            .collect::<Vec<_>>();
        if models.is_empty() {
            continue;
        }
        models.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        any_models = true;
        let collapsed = query.is_empty() && catalog.collapsed.contains(&provider.id);
        let header = row![
            icon_svg(if collapsed { Icon::ChevronRight } else { Icon::ChevronDown }, 14.0),
            themed_svg_handle(provider_logo_handle(&provider.id), 16.0),
            text(provider.name.clone())
                .size(14)
                .width(Length::Fill)
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let toggle =
            query.is_empty().then(|| emit(CatalogAction::ToggleProvider(provider.id.clone())));
        let header = button(header)
            .padding([4, 8])
            .width(Length::Fill)
            .style(|theme, status| selectable_list_button_style(theme, status, false))
            .on_press_maybe(toggle.clone());
        rows = rows.push(catalog_target(
            catalog,
            format!("provider:{}", provider.id),
            header.into(),
            toggle,
        ));
        if collapsed {
            continue;
        }

        for model in models {
            let selected = catalog
                .selected
                .is_some_and(|current| model_is_selected(current, &provider.id, &model.id));
            let pick = catalog.can_select.then(|| {
                emit(CatalogAction::Select {
                    provider_id: provider.id.clone(),
                    model: model.id.clone(),
                })
            });
            let option = model_option(i18n, model, selected, pick.clone());
            let option = catalog_target(
                catalog,
                format!("model:{}/{}", provider.id, model.id),
                option.into(),
                pick,
            );
            let detail = mouse_area(
                container(icon_svg(Icon::QuestionCircle, 14.0).style(|theme: &Theme, _| {
                    svg::Style { color: Some(theme.palette().text.scale_alpha(0.45)) }
                }))
                .center_x(22)
                .center_y(22),
            )
            .on_press(emit(CatalogAction::Settings(ModelSettingsAction::Detail(
                provider.id.clone(),
                model.id.clone(),
            ))));
            let option = session_lock_tooltip(option, i18n, catalog.started);
            rows = rows.push(model_tooltip(
                row![option, detail].spacing(4).align_y(Alignment::Center),
                i18n,
                model.name.clone(),
                format!("{} / {}", provider.name, provider.id),
                ModelCapabilities {
                    toolcall: model.toolcall,
                    attachment: model.attachment,
                    context_limit: model.context_limit,
                },
            ));
        }
    }

    if !any_models {
        let feedback = if catalog.loading && catalog.providers.is_empty() {
            i18n.__("加载中…")
        } else {
            catalog
                .unavailable
                .unwrap_or_else(|| i18n.__("暂无可选模型（请先在系统设置里启用模型）"))
        };
        rows = rows.push(text(feedback).size(13).style(settings_muted_text_style));
    }
    rows.into()
}

fn catalog_target<'a, M: Clone + 'a>(
    catalog: &CatalogBrowser<'_>,
    target: String,
    element: Element<'a, M>,
    action: Option<M>,
) -> Element<'a, M> {
    match (catalog.focus_prefix, action) {
        (Some(prefix), Some(action)) => super::execution_model_picker::focusable_trigger(
            element,
            super::execution_model_picker::control_id(prefix, &target),
            action,
        ),
        _ => element,
    }
}

pub fn can_edit_native(runtime: &super::acp_options::OptionsState<'_>) -> bool {
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    runtime.acp_agent.is_some() && runtime.acp_model_source == AcpModelSource::CliLocal
        && runtime.acp_options.model_source_capabilities.contains(
            &vw_api_acp_model::acp_model_source::AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal })
        && super::acp_options::options_editable(runtime)
}

pub fn can_select_model(runtime: &super::acp_options::OptionsState<'_>, started: bool) -> bool {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
    if runtime.acp_model_source == AcpModelSource::CliLocal && runtime.acp_agent.is_some() {
        return can_edit_native(runtime);
    }
    !started && super::acp_options::options_editable(runtime)
        && (runtime.acp_agent.is_none() || runtime.acp_options.model_source_capabilities.iter().any(|c| matches!(c, AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel })))
}

pub fn with_model_popover<'a, Message: Clone + 'a>(toggle: Element<'a, Message>, content: Element<'a, Message>, expanded: bool, close: Message) -> Element<'a, Message> {
    super::composer::Picker::new(expanded.then_some(content), close).align_right().view(toggle)
}
