use desktop_ui_controls::system_settings_common::*;
use crate::help::{settings_page_heading_with_help, settings_group_heading_with_help, settings_hover_help_label, with_settings_help_modal, HelpRenderer};
use desktop_i18n::I18n;
use desktop_i18n::settings_models::connection_text::text as connection_text;
use desktop_i18n::settings_models::messages::render as owned_text;
use crate::messages::*;
use crate::Message;
use crate::state::*;
use desktop_ui_controls::number_input::NumberInput;
use iced::widget::{Space, button, column, container, responsive, row, text, text::Wrapping};
use iced::{Alignment, Element, Length, Theme};

#[derive(Clone, Copy)]
pub struct View<'a> {
    pub gateway_client_settings: &'a GatewayClientSettingsState,
    pub desktop_locale: config_ui::DesktopLocale,
    pub app_theme: &'a iced::Theme,
    pub last_copied_code_hash: Option<u64>,
    pub render_help: HelpRenderer,
}

fn field_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    control: impl Fn() -> Element<'a, Message> + 'a,
) -> Element<'a, Message> {
    responsive(move |size| {
        let title = settings_hover_help_label(
            app.render_help, I18n::new(app.desktop_locale), app.app_theme,
            label, settings_field_label(label), description,
        );
        let fields: Element<'_, Message> = if size.width < 440.0 {
            column![title.wrap(), control()].spacing(6).into()
        } else {
            row![container(title.wrap()).width(154), control()]
                .spacing(12)
                .align_y(Alignment::Center)
                .into()
        };
        container(fields).width(Length::Fill).padding([9, 0]).into()
    })
    .height(Length::Shrink)
    .into()
}

fn text_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    placeholder: &'static str,
    value: &'a str,
    on_input: fn(String) -> Message,
) -> Element<'a, Message> {
    field_row(
        app,
        label,
        description,
        move || settings_text_input(placeholder, value).on_input(on_input).width(Length::Fill).into(),
    )
}

fn secure_text_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    placeholder: &'static str,
    value: &'a str,
    on_input: fn(String) -> Message,
) -> Element<'a, Message> {
    field_row(
        app,
        label,
        description,
        move || settings_text_input(placeholder, value).secure(true).on_input(on_input).width(Length::Fill).into(),
    )
}

fn number_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    value: u32,
    min: u32,
    max: u32,
    on_change: fn(u32) -> Message,
) -> Element<'a, Message> {
    field_row(
        app,
        label,
        description,
        move || NumberInput::new(value as f32, min as f32, max as f32, 1.0, 0, 0.15, Message::None, move |raw| {
            on_change(raw.round() as u32)
        })
        .settings_style().into(),
    )
}

fn server_button<'a>(app: View<'a>, server: &GatewayClientServerDraft) -> Element<'a, Message> {
    let selected = server.id == app.gateway_client_settings.selected_server_id;
    let health = server_health(app, server);
    let status = match health {
        Some(true) => "可用",
        Some(false) => "不可用",
        None => "未检测",
    };
    let mut title = row![
        text(server.name.clone()).size(14).width(Length::Fill).wrapping(Wrapping::WordOrGlyph),
    ].spacing(8).align_y(Alignment::Center);
    if selected {
        title = title.push(
            container(text(connection_text(app.desktop_locale, "使用中")).size(12))
                .padding([3, 7])
                .style(|theme: &Theme| {
                    let accent = theme.extended_palette().primary.base;
                    container::Style {
                        background: Some(accent.color.into()),
                        text_color: Some(accent.text),
                        border: iced::Border::default().rounded(6),
                        ..Default::default()
                    }
                }),
        );
    }
    let entry = column![
        title,
        text(format!("{}:{}", server.host, server.port))
            .size(13).wrapping(Wrapping::WordOrGlyph).style(settings_muted_text_style),
        row![
            status_dot(health),
            text(connection_text(app.desktop_locale, status)).size(12).style(settings_muted_text_style),
        ].spacing(6).align_y(Alignment::Center),
    ].spacing(5).width(Length::Fill);
    let on_press = Message::GatewayClient(GatewayClientMessage::SelectServer(server.id.clone()));
    button(entry)
        .on_press(on_press)
        .padding([10, 14])
        .width(Length::Fill)
        .style(move |theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            if selected {
                let accent = theme.palette().primary;
                style.border.width = 1.0;
                style.border.color = accent.scale_alpha(0.52);
                let tint = match status {
                    button::Status::Pressed => 0.28,
                    button::Status::Hovered => 0.21,
                    _ => 0.14,
                };
                style.background = Some(accent.scale_alpha(tint).into());
            }
            style
        })
        .into()
}

fn status_dot(health: Option<bool>) -> Element<'static, Message> {
    container(Space::new().width(8).height(8))
        .style(move |theme: &Theme| {
            let color = match health {
                Some(true) => theme.palette().success,
                Some(false) => theme.palette().danger,
                None => theme.palette().text.scale_alpha(0.35),
            };
            container::Style {
                background: Some(color.into()),
                border: iced::Border::default().rounded(4),
                ..Default::default()
            }
        })
        .into()
}

fn server_health(app: View<'_>, server: &GatewayClientServerDraft) -> Option<bool> {
    crate::server_health_key(server)
        .and_then(|key| app.gateway_client_settings.health.get(&key).copied())
}

fn manager_body(app: View<'_>, width: f32) -> Element<'_, Message> {
    let s = app.gateway_client_settings;
    let theme = app.app_theme;
    let i18n = I18n::new(app.desktop_locale);
    let server_items = s
        .servers
        .iter()
        .map(|server| server_button(app, server))
        .collect::<Vec<_>>();
    let server_list: Element<'_, Message> = if server_items.is_empty() {
        column![
            text(connection_text(app.desktop_locale, "暂无网关"))
                .size(13)
                .style(settings_muted_text_style)
        ]
        .into()
    } else {
        column(server_items).spacing(8).into()
    };

    let add_server = button(
        row![text("+").size(13), text(connection_text(app.desktop_locale, "新增网关")).size(13)]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([8, 10])
    .style(rounded_action_btn_style)
    .on_press(Message::GatewayClient(GatewayClientMessage::AddServer));
    let remove_server = button(text(connection_text(app.desktop_locale, "删除当前")).size(13))
        .padding([8, 10])
        .style(|theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            if !matches!(status, button::Status::Disabled) {
                style.text_color = theme.extended_palette().danger.strong.color;
            }
            style
        })
        .on_press_maybe((s.servers.len() > 1).then(|| {
            Message::GatewayClient(
                GatewayClientMessage::RemoveServerRequested(s.selected_server_id.clone()),
            )
        }));
    let refresh_server = button(text(connection_text(app.desktop_locale, "刷新状态")).size(13))
        .padding([8, 10])
        .style(rounded_action_btn_style)
        .on_press(Message::GatewayHealthTick);

    let name_row = text_row(
        app,
        connection_text(app.desktop_locale, "网关名称"),
        connection_text(app.desktop_locale, "用于区分多个客户端网关。"),
        connection_text(app.desktop_locale, "本地网关"),
        &s.name_input,
        |value| {
            Message::GatewayClient(GatewayClientMessage::NameChanged(
                value,
            ))
        },
    );
    let host_row = text_row(
        app,
        connection_text(app.desktop_locale, "目标主机"),
        connection_text(app.desktop_locale, "桌面端请求所连接的 Gateway 主机。"),
        "127.0.0.1",
        &s.host_input,
        |value| {
            Message::GatewayClient(GatewayClientMessage::HostChanged(
                value,
            ))
        },
    );
    let port_row = number_row(
        app,
        connection_text(app.desktop_locale, "目标端口"),
        connection_text(app.desktop_locale, "桌面端请求所连接的 Gateway 端口。"),
        s.port as u32,
        1,
        u16::MAX as u32,
        |value| {
            Message::GatewayClient(GatewayClientMessage::PortChanged(
                value as u16,
            ))
        },
    );
    let platform_id_row = text_row(
        app,
        connection_text(app.desktop_locale, "平台 ID"),
        connection_text(app.desktop_locale, "当前网关请求所属的平台租户。"),
        "10000",
        &s.platform_id_input,
        |value| {
            Message::GatewayClient(
                GatewayClientMessage::PlatformIdChanged(value),
            )
        },
    );
    let company_id_row = text_row(
        app,
        connection_text(app.desktop_locale, "公司 ID"),
        connection_text(app.desktop_locale, "当前网关请求所属的公司租户。"),
        "100000000",
        &s.company_id_input,
        |value| {
            Message::GatewayClient(
                GatewayClientMessage::CompanyIdChanged(value),
            )
        },
    );
    let user_id_row = text_row(
        app,
        connection_text(app.desktop_locale, "用户 ID"),
        connection_text(app.desktop_locale, "当前网关请求使用的用户 ID，默认为 0。"),
        "0",
        &s.user_id_input,
        |value| Message::GatewayClient(GatewayClientMessage::UserIdChanged(value)),
    );
    let skey_row = secure_text_row(
        app,
        "skey",
        connection_text(app.desktop_locale, "可选 skey，会作为 Authorization: Bearer 发送。"),
        connection_text(app.desktop_locale, "可选 skey"),
        &s.skey_input,
        |value| {
            Message::GatewayClient(GatewayClientMessage::SkeyChanged(
                value,
            ))
        },
    );

    let gateways = column![
        settings_group_heading_with_help(app.render_help,
            i18n,
            theme,
            connection_text(app.desktop_locale, "网关服务"),
            connection_text(
                app.desktop_locale,
                "可以维护多个客户端网关，当前选中的网关会用于 Desktop 的 Gateway 请求。"
            ),
        ),
        row![add_server, refresh_server].spacing(8).wrap(),
        server_list,
        remove_server,
    ].spacing(12);
    let editor = column![
        settings_group_header(text(connection_text(app.desktop_locale, "连接参数")).size(17)),
        name_row,
        settings_divider(),
        host_row,
        settings_divider(),
        port_row,
        settings_group_header(text(connection_text(app.desktop_locale, "认证")).size(17)),
        platform_id_row,
        settings_divider(),
        company_id_row,
        settings_divider(),
        user_id_row,
        settings_divider(),
        skey_row,
    ].width(Length::Fill);
    if width >= 800.0 {
        row![gateways.width(288), editor].spacing(32).width(Length::Fill).into()
    } else {
        column![gateways.width(Length::Fill), editor].spacing(8).width(Length::Fill).into()
    }
}

fn sections<'a>(app: View<'a>) -> (Element<'a, Message>, Element<'a, Message>, Element<'a, Message>) {
    let s = app.gateway_client_settings;
    let i18n = I18n::new(app.desktop_locale);
    let theme = app.app_theme;

    let help_btn = settings_help_button(
        (app.render_help)(
            connection_text(app.desktop_locale, "客户端网关配置帮助"),
            desktop_i18n::settings_models::help::gateway_client(app.desktop_locale).into(),
            Some(theme.palette().text),
            i18n,
        ),
        Message::GatewayClient(GatewayClientMessage::HelpOpen),
    );

    let save = button(text(connection_text(app.desktop_locale, "保存")).size(14))
        .padding([9, 22])
        .style(primary_action_btn_style)
        .on_press_maybe(
            s.has_unsaved_changes()
                .then_some(Message::GatewayClient(GatewayClientMessage::Save)),
        );

    let header = settings_modal_header(
        settings_page_heading_with_help(app.render_help,
            i18n,
            theme,
            connection_text(app.desktop_locale, "客户端网关"),
            connection_text(
                app.desktop_locale,
                "配置 Desktop 作为客户端访问一个或多个 Gateway 时使用的地址与认证信息。"
            ),
        ),
        row![
            help_btn,
            settings_close_button(Message::GatewayClient(GatewayClientMessage::CloseManager)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    let body = responsive(move |size| manager_body(app, size.width))
        .height(Length::Shrink);
    let footer = row![
        text(connection_text(
            app.desktop_locale,
            "保存后检查连通性，切换网关会放弃未保存的修改。",
        ))
        .size(13)
        .style(settings_muted_text_style)
        .width(Length::Fill),
        save,
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let actions = column![settings_divider(), footer].spacing(12);
    (header, body.into(), actions.into())
}

pub fn view(app: View<'_>) -> Element<'_, Message> {
    let (header, body, footer) = sections(app);
    column![header, body, footer].spacing(16).width(Length::Fill).into()
}

pub fn with_manager<'a, M: Clone + 'static>(
    app: View<'a>,
    base: Element<'a, M>,
    map: fn(Message) -> M,
) -> Element<'a, M> {
    let state = app.gateway_client_settings;
    if !state.manager_open {
        return base;
    }
    let (header, body, footer) = sections(app);
    let mut actions = column![].spacing(8);
    if let Some(error) = &state.save_error {
        actions = actions.push(settings_error_banner(error.display(app.desktop_locale)));
    }
    let card = settings_modal_layout(header, body, Some(actions.push(footer).into()))
        .width(960)
        .height(720);
    let close = map(Message::GatewayClient(GatewayClientMessage::CloseManager));
    let dialog = settings_modal_overlay(Some(base), close.clone(), Element::from(card).map(map));
    if let Some(overlay) = overlay(app) {
        let dismiss = if state.show_help_modal {
            GatewayClientMessage::HelpClose
        } else {
            GatewayClientMessage::RemoveServerCanceled
        };
        let layers = iced::widget::stack![settings_inactive_view(dialog), overlay.map(map)];
        with_settings_modal_escape(layers.into(), map(Message::GatewayClient(dismiss)))
    } else {
        with_settings_modal_escape(dialog, close)
    }
}

fn view_overlays<'a>(app: View<'a>, dialog: Element<'a, Message>) -> Element<'a, Message> {
    let s = app.gateway_client_settings;
    let dialog = if let Some(server_id) = &s.pending_remove_server_id {
        if let Some(server) = s.servers.iter().find(|server| &server.id == server_id) {
            let confirm = Message::GatewayClient(
                GatewayClientMessage::RemoveServerConfirmed(server.id.clone()),
            );
            let cancel = Message::GatewayClient(
                GatewayClientMessage::RemoveServerCanceled,
            );
            let confirm_dialog = desktop_ui_controls::toast::confirm_dialog(
                connection_text(app.desktop_locale, "确认删除客户端网关"),
                owned_text(
                    app.desktop_locale,
                    "将删除客户端网关「%s」。此操作不可撤销。\n地址: %s:%s\nID: %s",
                    &[
                        server.name.clone(),
                        server.host.clone(),
                        server.port.to_string(),
                        server.id.clone(),
                    ],
                ),
                connection_text(app.desktop_locale, "确认删除"),
                connection_text(app.desktop_locale, "取消"),
                confirm,
                cancel,
            );
            iced::widget::stack![dialog, confirm_dialog].into()
        } else {
            dialog
        }
    } else {
        dialog
    };

    if !s.show_help_modal {
        return dialog;
    }

    let help_text = desktop_i18n::settings_models::help::gateway_client(app.desktop_locale);

    with_settings_help_modal(
        app.desktop_locale, app.last_copied_code_hash,
        dialog,
        connection_text(app.desktop_locale, "客户端网关配置帮助"),
        help_text,
        Message::GatewayClient(GatewayClientMessage::HelpClose),
    )
}

#[cfg(test)]
#[path = "system_settings_gateway_client_tests.rs"]
mod system_settings_gateway_client_tests;

pub fn overlay<'a>(app: View<'a>) -> Option<Element<'a, Message>> {
    if !(app.gateway_client_settings.show_help_modal || app.gateway_client_settings.pending_remove_server_id.as_ref().is_some_and(|id| app.gateway_client_settings.servers.iter().any(|s| &s.id == id))) { return None; }
    Some(view_overlays(app, iced::widget::Space::new().width(Length::Fill).height(Length::Fill).into()))
}
