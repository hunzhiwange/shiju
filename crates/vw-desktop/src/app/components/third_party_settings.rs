use super::system_settings_common::{icon_btn, icon_svg};
use crate::app::{
    App, Message,
    message::{SettingsMessage, ViewMessage, settings::AppsCatalogMessage},
    views::usage::center as usage,
};
use desktop_assets::assets::Icon;
use desktop_settings_agents::acp::{
    built_in_agent_display_name, native_cli_app_id, third_party_agents,
};
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, settings_panel, settings_value_badge,
    tabs::{sidebar_action, sidebar_button},
};
use desktop_ui_controls::{settings_navigation::ThirdPartyPage, tooltip::tooltip_dark_style};
use iced::{
    Alignment, Element, Length, Task, Theme,
    widget::{button, column, container, row, rule, scrollable, text, tooltip},
};

fn message(event: AppsCatalogMessage) -> Message {
    Message::Settings(Box::new(SettingsMessage::AppsCatalog(event)))
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    view_at(app, app.apps_catalog.third_party_page)
}

pub(crate) fn view_at(app: &App, page: ThirdPartyPage) -> Element<'_, Message> {
    if usage::is_visible(app) && app.apps_catalog.third_party_page == page {
        return workspace(app, page, container(usage::view(app)).padding([12, 16]).into());
    }

    let body = match page {
        ThirdPartyPage::Agents => agent_workspace(app),
        ThirdPartyPage::Sessions => container(super::third_party_resources::sessions(app))
            .padding(24)
            .height(Length::Fill)
            .into(),
        #[cfg(target_arch = "wasm32")]
        ThirdPartyPage::Skills => {
            container(super::system_settings_skills::view(app)).padding(24).into()
        }
    };
    workspace(app, page, body)
}

pub(crate) fn selected(app: &App) -> Option<&str> {
    app.apps_catalog
        .selected_acp
        .as_deref()
        .filter(|key| desktop_ui_controls::shiju_cloud_enabled() || *key != desktop_settings_agents::acp::EMPLOYEE_ACP_BACKEND)
        .filter(|key| {
            built_in_agent_display_name(key).is_some()
                || app.acp_settings.catalog.contains_key(*key)
        })
        .or_else(|| third_party_agents(&app.acp_settings).first().copied())
}

fn agent_workspace(app: &App) -> Element<'_, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let Some(key) = selected(app) else {
        return text(i18n.__("没有匹配的智能体")).into();
    };
    let acp = &app.acp_settings;
    let status = |value: Option<bool>, checking| {
        i18n.__(match value {
            Some(true) => "已安装",
            Some(false) => "未安装",
            None if checking => "检测中",
            None => "未知",
        })
    };
    let cli = match native_cli_app_id(key) {
        Some(product) => app.native_cli.summary_label(product),
        None => "不适用",
    };
    let title = built_in_agent_display_name(key).map(|name| i18n.__(name)).unwrap_or(key);
    let header = row![
        desktop_ui_controls::agent_icons::acp(acp.icons.get(key).map(String::as_str), key, 24.0),
        text(title).size(18).width(Length::Fill),
        button(text(i18n.__("去管理")).size(13))
            .padding([7, 14])
            .style(primary_action_btn_style)
            .on_press(message(AppsCatalogMessage::ManageAcp(key.to_owned()))),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let line = |label: &'static str, value: &str| {
        row![text(label).size(14).width(Length::Fill), settings_value_badge(value),]
            .align_y(Alignment::Center)
    };
    let details = column![
        line("ACP", status(acp.installation(key), acp.checking_installation())),
        rule::horizontal(1),
        line(i18n.__("原生 CLI"), i18n.__(cli)),
    ]
    .spacing(14);
    container(column![header, settings_panel(details)].spacing(18)).padding(24).into()
}

pub(crate) fn refresh(app: &mut App) -> Task<Message> {
    let catalog = crate::app::message::settings::update(
        app,
        SettingsMessage::Acp(crate::app::message::settings::AcpMessage::Refresh),
    );
    Task::batch([catalog, refresh_cli(app)])
}

fn refresh_cli(app: &mut App) -> Task<Message> {
    use super::system_settings_acp::cli;
    let product = selected(app).and_then(native_cli_app_id);
    cli::update(app, cli::Event::CheckSummary(product))
}

fn workspace<'a>(app: &'a App, page: ThirdPartyPage, content: Element<'a, Message>) -> Element<'a, Message> {
    row![
        sidebar(app, page),
        rule::vertical(1),
        container(content).width(Length::Fill).height(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}

fn sidebar(app: &App, page: ThirdPartyPage) -> Element<'_, Message> {
    let state = &app.apps_catalog;
    let locale = app.general_settings.desktop_locale;
    let i18n = desktop_i18n::I18n::new(locale);
    let showing_usage = usage::is_visible(app) && state.third_party_page == page;
    let mut agents = column![].spacing(2);
    let selected = selected(app);
    for key in third_party_agents(&app.acp_settings) {
        let active = !showing_usage
            && page == ThirdPartyPage::Agents
            && selected == Some(key);
        let icon = desktop_ui_controls::agent_icons::acp(
            app.acp_settings.icons.get(key).map(String::as_str),
            key,
            18.0,
        );
        agents = agents.push(sidebar_action(
            icon,
            built_in_agent_display_name(key).map(|name| i18n.__(name)).unwrap_or(key),
            (app.acp_settings.installation(key) == Some(true)).then(|| i18n.__("已安装").to_owned()),
            active,
            message(AppsCatalogMessage::SelectAcp(key.to_owned())),
        ));
    }

    let sessions = sidebar_action(
        navigation_icon(Icon::Clock),
        i18n.__("会话"),
        None,
        !showing_usage && page == ThirdPartyPage::Sessions,
        message(AppsCatalogMessage::Navigate(ThirdPartyPage::Sessions)),
    );
    let today = usage::today_summary(app);
    let statistics = sidebar_action(
        navigation_icon(Icon::BarChartFill),
        i18n.__("用量统计"),
        today.as_ref().map(|(summary, _)| summary.clone()),
        showing_usage,
        Message::View(Box::new(ViewMessage::UsageCenter(usage::Event::Load(
            desktop_usage::center::range_picker::Preset::Month,
        )))),
    );
    let statistics: Element<'_, Message> = match today {
        Some((_, details)) => tooltip(statistics, text(details).size(13), tooltip::Position::Right)
            .style(tooltip_dark_style)
            .gap(6)
            .snap_within_viewport(true)
            .into(),
        None => statistics,
    };

    let header = row![
        text(i18n.__("第三方智能体")).size(15).width(Length::Fill),
        icon_btn(
            Icon::ArrowClockwise,
            i18n.__("刷新目录"),
            (!app.acp_settings.checking_installation())
                .then(|| message(AppsCatalogMessage::RefreshAcp))
        ),
    ]
    .padding([2, 8])
    .spacing(6)
    .align_y(iced::Alignment::Center);

    let shortcut = |icon, label: &'static str, event| {
        let content = row![navigation_icon(icon), text(label).size(13).wrapping(text::Wrapping::None)]
            .spacing(4)
            .align_y(Alignment::Center);
        sidebar_button(container(content).center(Length::Fill), false, event).padding([0, 2])
    };
    #[cfg(not(target_arch = "wasm32"))]
    let skills = Message::SkillHub(Box::new(crate::app::message::SkillHubMessage::OpenLocalSkills));
    #[cfg(target_arch = "wasm32")]
    let skills = message(AppsCatalogMessage::Navigate(ThirdPartyPage::Skills));
    let footer = row![
        shortcut(
            Icon::Grid1x2,
            desktop_i18n::apps::app_catalog_label(locale),
            Message::View(Box::new(ViewMessage::OpenAcpSettings)),
        ),
        shortcut(
            Icon::HddNetwork,
            "MCP",
            Message::View(Box::new(ViewMessage::OpenSystemSettingsTarget(
                super::system_settings_search::SystemSettingsSearchTarget::AgentMcp(
                    crate::app::state::McpSettingsTab::Servers,
                ),
            ))),
        ),
        shortcut(Icon::Box, i18n.__("技能"), skills),
    ]
    .spacing(4)
    .width(Length::Fill);

    container(
        column![
            header,
            scrollable(container(agents).padding([0, 7]))
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().width(4).scroller_width(4)
                ))
                .width(Length::Fill)
                .height(Length::Fill),
            rule::horizontal(1),
            sessions,
            statistics,
            rule::horizontal(1),
            footer,
        ]
        .spacing(7)
        .width(Length::Fill),
    )
    .padding([10, 8])
    .width(214)
    .height(Length::Fill)
    .style(|theme: &Theme| {
        container::Style::default().background(theme.palette().text.scale_alpha(0.035))
    })
    .into()
}

fn navigation_icon(icon: Icon) -> Element<'static, Message> {
    icon_svg(icon, 16.0)
        .style(|theme: &Theme, _| iced::widget::svg::Style {
            color: Some(theme.palette().text.scale_alpha(0.74)),
        })
        .into()
}

pub(crate) fn navigate(app: &mut App, page: ThirdPartyPage) -> Task<Message> {
    if app.usage_center.open {
        app.usage_center.close();
    }
    invalidate(app);
    app.apps_catalog.third_party_page = page;
    #[cfg(target_arch = "wasm32")]
    use crate::app::message::settings;
    match page {
        ThirdPartyPage::Agents => refresh_cli(app),
        #[cfg(target_arch = "wasm32")]
        ThirdPartyPage::Skills => settings::skills::update(app, SettingsMessage::SkillsRefresh),
        ThirdPartyPage::Sessions => {
            app.apps_catalog.external_sessions.open = true;
            super::external_sessions::update(app, super::external_sessions::Event::Refresh)
        }
    }
}

pub(crate) fn invalidate(app: &mut App) {
    app.apps_catalog.external_sessions.invalidate();
}

#[cfg(test)]
#[path = "third_party_settings_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "third_party_settings_integration_tests.rs"]
mod integration_tests;

pub(crate) fn is_visible(app: &App) -> bool {
    crate::app::resource_tabs::apps::content_screen(app) == crate::app::Screen::ThirdPartyAgents
        && !app.navigation_panels.show_system_settings
}
