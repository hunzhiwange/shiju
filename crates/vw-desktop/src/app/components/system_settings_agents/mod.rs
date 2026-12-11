//! 智能体设置页的桌面状态投影与交互消息映射。

#[cfg(test)]
#[path = "basic_profile_ui_refresh_15_tests.rs"]
mod basic_profile_ui_refresh_15_tests;
#[cfg(test)]
mod catalog_tests;
pub(crate) mod defaults;
pub(super) mod domain;
mod profile_modal;
mod shared;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

use crate::app::components::system_settings_common::{settings_error_banner, settings_tab_row};
use crate::app::components::system_settings_search::SettingsTabDescriptor;
use crate::app::i18n::settings_extensions::text as tr;
use crate::app::message::settings::{AgentConfigTabMessage, SettingsMessage};
use crate::app::state::AgentConfigTab;
use crate::app::{App, Message, Screen};
use crate::app::message::ViewMessage;
use desktop_settings_shell::{SETTINGS_CONTENT_BOTTOM_PADDING, SETTINGS_SCROLL_GUTTER};
use desktop_ui_controls::settings_navigation::AgentManagementPage;
use desktop_ui_controls::system_settings_common::{
    help::{settings_click_help, settings_help_with_details},
    tabs::settings_tab_button_with_trailing,
};
use iced::widget::{
    column, container, scrollable,
    scrollable::{Direction, Scrollbar},
};
use iced::{Element, Length, Padding};

pub(super) use profile_modal::overlay as view_overlays;

pub(super) const AGENT_CONFIG_TABS: &[SettingsTabDescriptor<AgentConfigTab>] = &[
    SettingsTabDescriptor::new(
        AgentConfigTab::Agents,
        "智能体",
        &[
            "Agent 工作台",
            "新增智能体",
            "模型",
            "工具",
            "系统提示词",
            "提供商",
            "API 密钥",
            "最大深度",
            "并行调用子智能体",
            "并行子智能体数量",
        ],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::Channels,
        "通道",
        &["channels", "message", "CLI", "外部消息", "飞书", "钉钉", "企业微信"],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::DialogueFlow,
        "对话流",
        &["dialogue flow", "permission", "时间线", "推理摘要", "reasoning summary", "edit patch"],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::Runtime,
        "运行时",
        &["runtime", "native", "docker", "wasm", "隔离", "工作区挂载"],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::Acp,
        "ACP",
        &[
            "agent client protocol",
            "后端",
            "初始化",
            "codex",
            "claude",
            "gemini",
            "copilot",
            "pi",
            "npx",
        ],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::Mcp,
        "MCP",
        &["model context protocol", "mcpServers", "server"],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::Plugins,
        "插件",
        &["plugin", "plugins", "插件目录", "启用"],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::Reliability,
        "可靠性",
        &["reliability", "retry", "Provider 重试次数", "退避", "频道重连", "调度器重试"],
    ),
    SettingsTabDescriptor::new(
        AgentConfigTab::QuickMessages,
        "快捷消息",
        &["quick messages", "chat", "输入框", "Git 操作", "创建新会话", "自定义消息"],
    ),
];

pub(super) fn agent_project_options(app: &App) -> Vec<String> {
    desktop_settings_agents::agents_view::agent_project_options(
        app.navigation_tabs.project_path.as_deref(),
        &app.workspace_state.recent_projects,
    )
}

/// 装配智能体配置标签栏和当前标签页。
pub fn view(app: &App) -> Element<'_, Message> {
    let active_tab = app.agents_settings.active_config_tab;
    let tabs = AGENT_CONFIG_TABS
        .iter()
        .filter(|descriptor| crate::app::message::settings::management_page(descriptor.tab).is_none())
        .map(|descriptor| {
            let label = tr(app.general_settings.desktop_locale, descriptor.label);
            let selected = descriptor.tab == active_tab;
            let on_press = Message::Settings(SettingsMessage::AgentConfigTab(
                AgentConfigTabMessage::Selected(descriptor.tab),
            ));
            if selected && let Some(help) = tab_help(app, descriptor.tab, label) {
                return settings_tab_button_with_trailing(label, help, true, on_press).into();
            }
            shared::agent_tab_button(label, selected, on_press).into()
        });
    let tabs = settings_tab_row(tabs).wrap();

    tab_content(app, tabs.into(), active_tab, 16)
}

fn tab_help(app: &App, tab: AgentConfigTab, label: &'static str) -> Option<Element<'static, Message>> {
    let description = match tab {
        AgentConfigTab::DialogueFlow => "配置时间线中的推理摘要、工具展开和跟进行为。",
        AgentConfigTab::QuickMessages => "配置聊天输入框上方的常用消息、摘要接力与 Git 动作。",
        AgentConfigTab::Runtime => "配置 native、docker 执行环境及推理覆盖项。",
        AgentConfigTab::Reliability => {
            "统一配置 provider 重试、频道重连退避和调度重试策略。"
        }
        _ => return None,
    };
    let summary = tab_description(app, label, description);
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let details = match tab {
        AgentConfigTab::Runtime => Some(SettingsMessage::SystemHelpOpen(
            super::system_settings::SystemTab::Runtime,
        )),
        AgentConfigTab::Reliability => Some(SettingsMessage::ReliabilityHelpOpen),
        _ => None,
    };
    Some(match details {
        Some(details) => settings_help_with_details(summary, i18n, Message::Settings(details)),
        None => settings_click_help(summary),
    })
}

fn tab_description(
    app: &App,
    label: &'static str,
    description: &'static str,
) -> Element<'static, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    crate::app::components::chat_panel::message_view::selectable_titled_text(
        label,
        i18n.__(description),
        Some(app.appearance.app_theme.palette().text),
        i18n,
    )
}

pub(crate) fn visible_page(app: &App) -> Option<AgentManagementPage> {
    if app.navigation_panels.show_system_settings
        || (app.mobile_layout.mode() == crate::app::state::LayoutMode::Mobile
            && (app.mobile_layout.drawer_open || app.mobile_layout.mine_open))
    {
        return None;
    }
    match app.navigation_tabs.screen {
        Screen::AgentManagement(page) => Some(page),
        _ => None,
    }
}

pub(crate) fn management_view(app: &App, page: AgentManagementPage) -> Element<'_, Message> {
    let locale = app.general_settings.desktop_locale;
    let tabs = settings_tab_row(AgentManagementPage::ALL.map(|tab| {
        let label = tr(locale, tab.label());
        let on_press = Message::View(ViewMessage::OpenAgentManagement(Some(tab)));
        if tab == page && let Some(help) = management_tab_help(app, tab, label) {
            return settings_tab_button_with_trailing(label, help, true, on_press).into();
        }
        shared::agent_tab_button(label, tab == page, on_press).into()
    }));

    let tab = match page {
        AgentManagementPage::Agents => AgentConfigTab::Agents,
        AgentManagementPage::Acp => AgentConfigTab::Acp,
        AgentManagementPage::Mcp => AgentConfigTab::Mcp,
        AgentManagementPage::Plugins => AgentConfigTab::Plugins,
        AgentManagementPage::Channels => AgentConfigTab::Channels,
    };
    let mobile = app.mobile_layout.mode() == crate::app::state::LayoutMode::Mobile;
    let (side_padding, section_spacing) = if mobile {
        (0, 16)
    } else {
        (28 - desktop_settings_shell::SETTINGS_SCROLL_GUTTER, 12)
    };
    let content = desktop_settings_shell::content_page(
        column![tab_content(app, tabs.wrap().into(), tab, section_spacing)],
        true,
        true,
    );
    container(content)
        .padding([24, side_padding])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn management_tab_help(
    app: &App,
    page: AgentManagementPage,
    label: &'static str,
) -> Option<Element<'static, Message>> {
    let description = match page {
        AgentManagementPage::Agents => {
            desktop_settings_agents::profile_modal::AGENT_CONFIGURATION_HELP
        }
        AgentManagementPage::Acp => "查看可用 ACP 智能体，按需初始化本机环境，并通过网关更新启用状态。",
        AgentManagementPage::Mcp => "管理 MCP 服务器、运行时连接和第三方同步。",
        AgentManagementPage::Plugins => desktop_settings_skills::plugins::PLUGINS_HELP,
        AgentManagementPage::Channels => {
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let summary = tab_description(app, label, "管理外部消息通道及其连接。");
            let details = Message::Settings(SettingsMessage::SystemHelpOpen(
                super::system_settings::SystemTab::Channels,
            ));
            return Some(settings_help_with_details(summary, i18n, details));
        }
    };
    Some(settings_click_help(tab_description(app, label, description)))
}

pub(crate) fn management_overlays<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    match visible_page(app) {
        Some(AgentManagementPage::Agents) => view_overlays(app, base),
        Some(AgentManagementPage::Acp) => super::system_settings_acp::cli::overlay(app, base),
        Some(AgentManagementPage::Mcp) => super::system_settings_mcp::view_overlays(app, base),
        Some(AgentManagementPage::Channels) => {
            let base = super::system_settings_channels::view_overlays(app, base);
            super::system_settings_help::with_help_modal(
                app,
                base,
                super::system_settings::SystemTab::Channels,
                app.navigation_panels.system_settings_help_tab,
            )
        }
        _ => base,
    }
}

fn tab_content<'a>(
    app: &'a App,
    tabs: Element<'a, Message>,
    active_tab: AgentConfigTab,
    spacing: u32,
) -> Element<'a, Message> {
    let bottom_padding = Padding::ZERO.bottom(SETTINGS_CONTENT_BOTTOM_PADDING);
    let gutter = f32::from(SETTINGS_SCROLL_GUTTER);
    let form_padding = bottom_padding.left(gutter).right(gutter);
    let content = match active_tab {
        AgentConfigTab::Agents => agents_view(app),
        AgentConfigTab::Channels => scrollable(
            container(super::system_settings_channels::embedded_view(app)).padding(bottom_padding),
        )
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill)
        .into(),
        AgentConfigTab::Runtime => scrollable(
            container(crate::app::components::system_settings_runtime::embedded_view(app))
                .padding(form_padding),
        )
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill)
        .into(),
        AgentConfigTab::Acp => crate::app::components::system_settings_acp::view(app),
        AgentConfigTab::Mcp => scrollable(
            container(crate::app::components::system_settings_mcp::view(app))
                .padding(bottom_padding),
        )
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill)
        .into(),
        AgentConfigTab::Plugins => scrollable(
            container(super::system_settings_skills::plugins::embedded_view(app)).padding(form_padding),
        )
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill)
        .into(),
        AgentConfigTab::Reliability => scrollable(
            container(crate::app::components::system_settings_reliability::view(app))
                .padding(form_padding),
        )
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill)
        .into(),
        AgentConfigTab::DialogueFlow => scrollable(
            container(crate::app::components::system_settings_dialogue_flow::view(app))
                .padding(form_padding),
        )
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(0)))
        .height(Length::Fill)
        .into(),
        AgentConfigTab::QuickMessages => scrollable(
            container(crate::app::components::system_settings_quick_messages::view(app))
                .padding(form_padding),
        )
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(0)))
        .height(Length::Fill)
        .into(),
    };

    let mut page = column![tabs].spacing(spacing).width(Length::Fill).height(Length::Fill);
    if let Some(error) = tab_save_error(app, active_tab) {
        let rendered = app
            .agents_settings
            .save_error_translation
            .as_ref()
            .filter(|message| {
                message
                    .render(crate::app::i18n::I18n::new(
                        config_ui::DesktopLocale::SimplifiedChinese,
                    ))
                    .is_ok_and(|source| source == error)
            })
            .map(|message| {
                message
                    .render(crate::app::i18n::I18n::new(app.general_settings.desktop_locale))
                    .expect("valid agent error template")
            })
            .unwrap_or_else(|| {
                desktop_i18n::settings_extensions::feedback(
                    crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
                    error,
                )
            });
        page = page.push(settings_error_banner(rendered));
    }
    page.push(content).into()
}

fn tab_save_error(app: &App, tab: AgentConfigTab) -> Option<&str> {
    match tab {
        AgentConfigTab::Agents if app.agents_settings.loading && !app.agents_settings.config_ready => {
            None
        }
        AgentConfigTab::Agents => app.agents_settings.save_error.as_deref(),
        AgentConfigTab::Runtime => app.runtime_settings.save_error.as_deref(),
        AgentConfigTab::Acp if app.acp_settings.loading => None,
        AgentConfigTab::Acp => app.acp_settings.save_error.as_deref(),
        AgentConfigTab::Reliability => app.reliability_settings.save_error.as_deref(),
        AgentConfigTab::Channels
        | AgentConfigTab::Mcp
        | AgentConfigTab::Plugins
        | AgentConfigTab::DialogueFlow
        | AgentConfigTab::QuickMessages => None,
    }
}

fn agents_view(app: &App) -> Element<'_, Message> {
    desktop_settings_agents::agents_view::agents_view(desktop_settings_agents::agents_view::Input {
        state: &app.agents_settings,
        catalog: domain::catalog_input(app),
        theme: &app.appearance.app_theme,
        frame: app.status_animation_frame,
    })
    .map(domain::event)
}

#[cfg(test)]
mod profile_modal_tests;

#[cfg(test)]
mod defaults_tests;
