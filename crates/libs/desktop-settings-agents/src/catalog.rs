use crate::message::{AgentsMessage, Event};
use crate::state::*;
use config_agent_profile::AgentRuntime;
use desktop_assets::assets::Icon;
use desktop_i18n::settings_extensions::text as tr;
use desktop_ui_controls::system_settings_common::{tabs::sidebar_action, *};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CatalogFilter {
    #[default]
    All,
    Official,
    Enabled,
    Disabled,
}

pub fn entries<'a>(
    entries: &'a [DelegateAgentSettingsEntry],
    filter: CatalogFilter,
    query: &str,
) -> Vec<&'a DelegateAgentSettingsEntry> {
    let query = query.trim().to_lowercase();
    let mut visible = entries
        .iter()
        .filter(|entry| entry.visible_in_ui())
        .filter(|entry| match filter {
            CatalogFilter::All => true,
            CatalogFilter::Official => entry.builtin,
            CatalogFilter::Enabled => entry.enabled,
            CatalogFilter::Disabled => !entry.enabled,
        })
        .filter(|entry| {
            query.is_empty()
                || [&entry.key, &entry.label, &entry.description]
                    .iter()
                    .any(|value| value.to_lowercase().contains(&query))
        })
        .collect::<Vec<_>>();
    visible.sort_by_key(|entry| match entry.key.as_str() {
        MAIN_AGENT_KEY => 0,
        crate::acp::EMPLOYEE_ACP_PROFILE => 1,
        _ => 2,
    });
    visible
}

fn message(value: AgentsMessage) -> Event {
    Event::Agents(value)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FilterChoice(CatalogFilter, &'static str);

impl std::fmt::Display for FilterChoice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.1)
    }
}

fn catalog_filters(input: Input<'_>) -> Element<'_, Event> {
    let i18n = desktop_i18n::I18n::new(input.locale);
    let choices = [
        FilterChoice(CatalogFilter::All, i18n.__("全部")),
        FilterChoice(CatalogFilter::Official, i18n.__("官方智能体")),
        FilterChoice(CatalogFilter::Enabled, i18n.__("已启用")),
        FilterChoice(CatalogFilter::Disabled, i18n.__("未启用")),
    ];
    let selected = choices.iter().copied().find(|choice| choice.0 == input.catalog_filter);
    column![
        settings_text_input(i18n.__("搜索名称、描述或标识"), input.catalog_query)
            .on_input(|value| message(AgentsMessage::CatalogQueryChanged(value)))
            .width(Length::Fill),
        settings_select(choices, selected, |choice| {
            message(AgentsMessage::CatalogFilterChanged(choice.0))
        })
        .width(Length::Fill),
    ]
    .spacing(8)
    .into()
}

fn catalog_scroll<'a>(content: impl Into<Element<'a, Event>>) -> Element<'a, Event> {
    scrollable(container(content).padding([0, 7]).width(Length::Fill))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub(crate) fn sidebar<'a>(
    filters: impl Into<Element<'a, Event>>,
    tabs: iced::widget::Column<'a, Event>,
    width: f32,
) -> Element<'a, Event> {
    container(column![container(filters).padding([0, 7]), catalog_scroll(tabs)].spacing(8))
        .padding([10, 8])
        .height(Length::Fill)
        .width((width / 3.0).min(214.0))
        .style(|theme: &iced::Theme| {
            container::Style::default().background(theme.palette().text.scale_alpha(0.035))
        })
        .into()
}

pub(crate) fn panes<'a>(
    sidebar: Element<'a, Event>,
    key: Option<usize>,
    content: impl Into<Element<'a, Event>>,
) -> Element<'a, Event> {
    row![
        sidebar,
        iced::widget::rule::vertical(1),
        iced::widget::keyed::Column::with_children([(key, catalog_scroll(content))])
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn identity_icon<'a>(
    input: Input<'a>,
    entry: &'a DelegateAgentSettingsEntry,
    size: f32,
) -> Element<'a, Event> {
    let backend = match &entry.runtime {
        AgentRuntime::Native => None,
        AgentRuntime::Acp { backend } => Some(backend.as_str()),
    };
    let backend_icon = backend.and_then(|key| input.acp_icons.get(key)).map(String::as_str);
    desktop_ui_controls::agent_icons::profile(
        entry.icon.as_deref(),
        &entry.key,
        backend,
        backend_icon,
        size,
    )
    .unwrap_or_else(|| match backend {
        Some(backend) => desktop_ui_controls::agent_icons::acp(None, backend, size),
        None => desktop_ui_controls::agent_icons::glyph(Icon::Hexagon, size),
    })
}

pub(crate) fn view(input: Input<'_>, width: f32) -> Element<'_, Event> {
    let i18n = desktop_i18n::I18n::new(input.locale);
    let visible = entries(input.entries, input.catalog_filter, input.catalog_query);
    let selected = visible
        .iter()
        .copied()
        .find(|entry| entry.key == input.selected_agent)
        .or_else(|| visible.first().copied());
    let mut tabs = column![].spacing(2);
    for entry in visible {
        tabs = tabs.push(sidebar_action(
            identity_icon(input, entry, 18.0),
            i18n.__(&entry.label),
            entry.enabled.then(|| i18n.__("已启用").to_owned()),
            selected.is_some_and(|current| current.key == entry.key),
            message(AgentsMessage::SelectAgent(entry.key.clone())),
        ));
    }
    let sidebar = sidebar(catalog_filters(input), tabs, width);
    let key =
        selected.and_then(|agent| input.entries.iter().position(|entry| entry.key == agent.key));
    let content = match selected {
        Some(entry) => detail(input, entry),
        None => settings_panel(
            text(tr(input.locale, "没有匹配的智能体")).style(settings_muted_text_style),
        )
        .width(Length::Fill)
        .into(),
    };
    let add = button(text(i18n.__("新增智能体")).size(SETTINGS_CONTROL_TEXT_SIZE))
        .padding([8, 14])
        .style(primary_action_btn_style)
        .on_press_maybe((!input.busy()).then_some(message(AgentsMessage::AddAgentOpened)));
    panes(sidebar, key, column![container(add).align_right(Length::Fill), content].spacing(14))
}

fn detail<'a>(input: Input<'a>, entry: &'a DelegateAgentSettingsEntry) -> Element<'a, Event> {
    let label = |source| tr(input.locale, source);
    let i18n = desktop_i18n::I18n::new(input.locale);
    let busy = input.busy();
    let engine = match &entry.runtime {
        AgentRuntime::Native => label("识矩原生").to_string(),
        AgentRuntime::Acp { backend } => format!("ACP · {backend}"),
    };
    let header = row![
        container(identity_icon(input, entry, 26.0))
            .center_x(44.0)
            .center_y(44.0)
            .style(settings_icon_tile_style),
        column![
            text(i18n.__(&entry.label)).size(16).wrapping(text::Wrapping::WordOrGlyph),
            text(&entry.key)
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        ]
        .spacing(4)
        .width(Length::Fill),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let metadata = row![
        settings_value_badge(label(if entry.enabled { "已启用" } else { "已停用" })),
        text(format!("{engine} · {}", label(super::shared::entry_kind_label(entry))))
            .size(12)
            .wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .wrap();
    let mut body = column![header, metadata].spacing(10);
    let employee = entry.is_employee();
    let status = match &entry.runtime {
        AgentRuntime::Native => label("原生运行引擎").to_string(),
        AgentRuntime::Acp { backend } => input
            .diagnostic_results
            .get(backend)
            .map(|status| match status {
                crate::acp_state::AcpDiagnosticStatus::Connected if employee => {
                    label(status.description()).to_string()
                }
                crate::acp_state::AcpDiagnosticStatus::Connected => {
                    label("已安装 · 已连接").to_string()
                }
                crate::acp_state::AcpDiagnosticStatus::AuthenticationRequired => {
                    label("已安装 · 需要认证").to_string()
                }
                _ => label(status.description()).to_string(),
            })
            .unwrap_or_else(|| {
                label(if employee {
                    crate::acp::EMPLOYEE_ACP_HINT
                } else {
                    "网关安装 / 认证状态待检测"
                })
                .into()
            }),
    };
    let action = |label, value| {
        button(text(label).size(SETTINGS_CONTROL_TEXT_SIZE))
            .padding([8, 11])
            .style(rounded_action_btn_style)
            .on_press_maybe((!busy).then_some(message(value)))
    };
    let mut actions =
        row![action(label("编辑配置"), AgentsMessage::ProfileOpen(entry.key.clone()))]
            .spacing(8)
            .align_y(Alignment::Center);
    if !employee {
        actions =
            actions.push(action(label("复制"), AgentsMessage::CatalogCopy(entry.key.clone())));
    }
    if entry.can_disable {
        actions = actions.push(action(
            label(if entry.enabled { "停用智能体" } else { "启用智能体" }),
            AgentsMessage::CatalogToggle(entry.key.clone(), !entry.enabled),
        ));
    }
    if let AgentRuntime::Acp { backend } = &entry.runtime {
        actions = actions.push(
            button(text(label("运行设置")).size(SETTINGS_CONTROL_TEXT_SIZE))
                .padding([8, 11])
                .style(rounded_action_btn_style)
                .on_press(message(AgentsMessage::CatalogRuntimeSettings(backend.clone()))),
        );
    }
    if entry.can_start_session() {
        actions = actions.push(
            button(text(label("开始会话")).size(SETTINGS_CONTROL_TEXT_SIZE))
                .padding([8, 11])
                .style(primary_action_btn_style)
                .on_press_maybe(
                    (!busy && !input.new_session_creating)
                        .then(|| message(AgentsMessage::CatalogLaunch(entry.key.clone()))),
                ),
        );
    }
    if !entry.description.trim().is_empty() {
        body = body
            .push(text(i18n.__(&entry.description)).size(13).wrapping(text::Wrapping::WordOrGlyph));
    }
    body = body.push(
        text(status)
            .size(12)
            .wrapping(text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
    );
    body = body.push(settings_divider()).push(actions.wrap());
    container(body).padding([14, 16]).width(Length::Fill).style(settings_panel_style).into()
}

#[derive(Clone, Copy)]
pub struct Input<'a> {
    pub locale: config_ui::DesktopLocale,
    pub entries: &'a [DelegateAgentSettingsEntry],
    pub selected_agent: &'a str,
    pub catalog_filter: CatalogFilter,
    pub catalog_query: &'a str,
    pub catalog_busy: bool,
    pub save_in_flight: bool,
    pub profile_saving: bool,
    pub dirty: bool,
    pub diagnostic_results:
        &'a std::collections::BTreeMap<String, crate::acp_state::AcpDiagnosticStatus>,
    pub new_session_creating: bool,
    pub acp_icons: &'a std::collections::BTreeMap<String, String>,
}

impl Input<'_> {
    fn busy(&self) -> bool {
        self.catalog_busy || self.save_in_flight || self.profile_saving || self.dirty
    }
}

#[cfg(test)]
mod tests;
