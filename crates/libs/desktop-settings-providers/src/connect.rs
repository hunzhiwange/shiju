//! Model provider connections use methods and account summaries from the gateway.

use crate::provider_message::ConnectionEvent;
use crate::provider_state::{ProviderSettingsState, is_shiju_official_provider_id};
use crate::view_message::{Message, SettingsMessage};
use crate::view_style::ViewStyle;
use desktop_i18n::settings_models::connection_text::{connection_label, text as connection_text};
use desktop_i18n::settings_models::messages::render as owned_text;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_TEXT_SIZE, danger_action_btn_style, primary_action_btn_style,
    rounded_action_btn_style, settings_close_button, settings_divider, settings_error_banner,
    settings_modal_header, settings_modal_layout, settings_muted_text_style,
    settings_segment_button_style, settings_text_input, settings_value_badge,
};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};
use model_types::ProviderConnectionKind;

fn event(event: ConnectionEvent) -> Message {
    Message::Settings(SettingsMessage::ProviderConnection(event))
}

pub fn modal<'a>(
    state: &'a ProviderSettingsState,
    style: ViewStyle<'a>,
) -> Option<(Message, Element<'a, Message>)> {
    let modal = state
        .connect_modal
        .as_ref()
        .filter(|modal| !is_shiju_official_provider_id(&modal.provider_id))?;
    let locale = style.locale;
    let label = |source: &'static str| connection_text(locale, source);
    let close = Message::Settings(SettingsMessage::ProviderConnectClose);
    let header = settings_modal_header(
        text(owned_text(locale, "管理 %s 的连接", std::slice::from_ref(&modal.provider_name)))
            .size(18)
            .wrapping(Wrapping::WordOrGlyph),
        settings_close_button(close.clone()),
    );

    let mut body = column![].spacing(8);
    let can_change = !modal.busy && modal.flow.is_none() && !state.loading;
    for connection in
        state.connections.iter().filter(|connection| connection.provider_id == modal.provider_id)
    {
        let method = modal.methods.iter().find(|method| method.method_id == connection.method_id);
        let name = method.map_or(connection.method_id.as_str(), |method| connection_label(locale, &method.label));
        let mut controls =
            row![text(name).size(SETTINGS_CONTROL_TEXT_SIZE)].spacing(8).align_y(Alignment::Center);
        if let Some(account) = &connection.account_scope {
            controls = controls.push(
                text(account)
                    .size(SETTINGS_CONTROL_TEXT_SIZE)
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            );
        }
        let native = method.is_some_and(|method| {
            method.capabilities.iter().any(|value| value == "isolated-runtime")
        });
        if connection.inference_available == Some(false) && !(native && connection.selected) {
            controls = controls.push(settings_value_badge(label("需要重新授权")));
        } else if connection.selected {
            controls = controls.push(settings_value_badge(label("使用中")));
        } else {
            controls = controls.push(
                button(text(label("选用")).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .on_press_maybe(
                        can_change
                            .then(|| event(ConnectionEvent::Use(connection.connection_id.clone()))),
                    )
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
            );
        }

        if native && connection.selected {
            controls = controls.push(
                button(text(label("查看详情")).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .on_press_maybe(can_change.then(|| {
                        event(ConnectionEvent::NativeDetails(connection.connection_id.clone()))
                    }))
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
            );
        }
        if method.is_some_and(|method| method.capabilities.iter().any(|value| value == "reauthorize")) {
            controls = controls.push(
                button(text(label("重新授权")).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .on_press_maybe(can_change.then(|| {
                        event(ConnectionEvent::Reauthorize(connection.connection_id.clone()))
                    }))
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
            );
        }

        let confirming = modal.revoke_confirmation.as_deref() == Some(&connection.connection_id);
        if confirming {
            controls = controls.push(
                button(text(label("取消")).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .on_press(event(ConnectionEvent::CancelRevoke))
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
            );
            controls =
                controls.push(
                    button(text(label("确认断开")).size(SETTINGS_CONTROL_TEXT_SIZE))
                        .on_press_maybe(can_change.then(|| {
                            event(ConnectionEvent::Revoke(connection.connection_id.clone()))
                        }))
                        .padding([8, 12])
                        .style(danger_action_btn_style),
                );
        } else {
            controls = controls.push(
                button(text(label("断开连接")).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .on_press_maybe(can_change.then(|| {
                        event(ConnectionEvent::ConfirmRevoke(connection.connection_id.clone()))
                    }))
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
            );
        }
        body = body.push(controls.wrap());
        if let Some((id, details)) = &modal.native_details
            && id == &connection.connection_id && connection.selected
        {
            let model_labels = details.models.iter().map(|model| model.label.as_str()).collect::<Vec<_>>().join(", ");
            body = body.push(row![
                text(label("模型")).size(SETTINGS_CONTROL_TEXT_SIZE),
                text(model_labels).size(SETTINGS_CONTROL_TEXT_SIZE).wrapping(Wrapping::WordOrGlyph),
            ].spacing(8).wrap());
            let mut usage = row![text(label("用量")).size(SETTINGS_CONTROL_TEXT_SIZE)].spacing(8);
            for (key, window) in &details.quota.windows {
                let name = match key.as_str() {
                    "limit5h" => "5 h",
                    "limit7d" => "7 d",
                    "monthTotal" => label("月度总用量"),
                    "monthCode" => label("月度编程用量"),
                    _ => continue,
                };
                usage = usage.push(settings_value_badge(format!("{name} {:.0}%", window.used_ratio * 100.0)));
            }
            body = body.push(usage.wrap());
        }
    }
    if state.connections.iter().any(|connection| connection.provider_id == modal.provider_id) {
        body = body.push(settings_divider());
    }

    if modal.methods.is_empty() {
        let status = if modal.busy {
            "正在加载连接方式…"
        } else {
            "网关未提供可用连接方式"
        };
        body = body.push(
            text(label(status)).size(SETTINGS_CONTROL_TEXT_SIZE).style(settings_muted_text_style),
        );
    } else {
        let mut methods = row![].spacing(8);
        for method in &modal.methods {
            let selected = modal.selected_method.as_deref() == Some(&method.method_id);
            let choice =
                button(text(connection_label(locale, &method.label)).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .on_press_maybe(
                        (can_change && !selected).then(|| {
                            event(ConnectionEvent::ChooseMethod(method.method_id.clone()))
                        }),
                    )
                    .padding([8, 12]);
            methods = methods.push(choice.style(move |theme, status| {
                settings_segment_button_style(theme, status, selected)
            }));
        }
        body = body
            .push(text(label("连接方式")).size(SETTINGS_CONTROL_TEXT_SIZE))
            .push(methods.wrap());
    }

    if let Some(flow) = &modal.flow {
        let status =
            if modal.close_requested { "正在取消授权…" } else { "正在等待授权…" };
        body = body.push(text(label(status)).size(SETTINGS_CONTROL_TEXT_SIZE));
        if let Some(challenge) = &flow.challenge {
            if let Some(code) = &challenge.user_code {
                body = body
                    .push(text(label("设备验证码")).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .push(text(code).size(20).wrapping(Wrapping::WordOrGlyph));
            }
            body = body.push(
                button(text(label("打开授权网页")).size(SETTINGS_CONTROL_TEXT_SIZE))
                    .on_press_maybe(
                        (!modal.close_requested).then(|| event(ConnectionEvent::OpenBrowser)),
                    )
                    .padding([8, 12])
                    .style(primary_action_btn_style),
            );
        }
    } else if let Some(method) = modal.method() {
        body = match method.kind {
            ProviderConnectionKind::ApiKey => {
                let key_field = method.required_fields.iter().find(|field| field.id == "key");
                let key_label = key_field.map_or_else(
                    || label("API 密钥"),
                    |field| connection_label(locale, &field.label),
                );
                let placeholder = if key_label == label("API 密钥") {
                    label("输入 API 密钥")
                } else {
                    key_label
                };
                body.push(
                    style
                        .field_label(
                            key_label,
                            label("录入并保存当前 Provider 的 API 密钥。"),
                        )
                        .wrap(),
                )
                .push(
                    settings_text_input(placeholder, &modal.api_key)
                        .secure(true)
                        .on_input_maybe(can_change.then_some(|value| {
                            Message::Settings(SettingsMessage::ProviderConnectApiKeyChanged(value))
                        })),
                )
            }
            ProviderConnectionKind::Account => body
                .push(
                    style
                        .field_label(label("已有托管账号"), label("输入网关上已有的托管账号 ID。"))
                        .wrap(),
                )
                .push(settings_text_input(label("账号 ID"), &modal.account_id).on_input_maybe(
                    can_change.then_some(|value| event(ConnectionEvent::AccountChanged(value))),
                )),
            ProviderConnectionKind::Browser => {
                body.push(text(label("在浏览器中完成登录。")).size(SETTINGS_CONTROL_TEXT_SIZE))
            }
            ProviderConnectionKind::DeviceCode => body
                .push(text(label("在授权网页输入设备验证码。")).size(SETTINGS_CONTROL_TEXT_SIZE)),
            ProviderConnectionKind::Local => body.push(
                text(label("使用网关执行主机上的本机运行时。")).size(SETTINGS_CONTROL_TEXT_SIZE),
            ),
        };
        for field in &method.required_fields {
            let duplicate = matches!(
                (method.kind, field.id.as_str()),
                (ProviderConnectionKind::ApiKey, "key")
                    | (ProviderConnectionKind::Account, "account_id")
            );
            if duplicate {
                continue;
            }
            let value = modal.fields.get(&field.id).map_or("", String::as_str);
            let field_label = connection_label(locale, &field.label);
            body = body.push(text(field_label).size(SETTINGS_CONTROL_TEXT_SIZE)).push(
                settings_text_input(field_label, value).secure(field.secret).on_input_maybe(
                    can_change.then_some(|value| {
                        event(ConnectionEvent::FieldChanged(field.id.clone(), value))
                    }),
                ),
            );
        }
        for capability in &method.capabilities {
            body = body.push(
                text(connection_label(locale, capability))
                    .size(SETTINGS_CONTROL_TEXT_SIZE)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
    }
    if let Some(error) = &state.connect_error {
        body = body.push(settings_error_banner(error.display(locale)));
    }

    let close_label = if modal.flow.is_some() { "取消授权" } else { "关闭" };
    let submit_label = if modal.flow.is_some() {
        "检查授权状态"
    } else if modal.method().is_some_and(|method| method.kind == ProviderConnectionKind::ApiKey) {
        "保存密钥"
    } else {
        "连接"
    };
    let footer = container(
        row![
            button(text(label(close_label)).size(SETTINGS_CONTROL_TEXT_SIZE))
                .on_press_maybe((!modal.close_requested).then_some(close.clone()))
                .padding([8, 14])
                .style(rounded_action_btn_style),
            button(text(label(submit_label)).size(SETTINGS_CONTROL_TEXT_SIZE))
                .on_press_maybe(
                    (modal.method().is_some() && !modal.busy && !state.loading)
                        .then_some(Message::Settings(SettingsMessage::ProviderConnectSubmit))
                )
                .padding([8, 14])
                .style(primary_action_btn_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .align_right(Length::Fill);
    let card = settings_modal_layout(
        header,
        container(body).padding([12, 0]).width(Length::Fill),
        Some(footer.into()),
    )
    .width(Length::Fixed(560.0))
    .height(Length::Fixed(350.0));
    Some((close, container(card).into()))
}

#[cfg(test)]
pub(super) fn view_overlays<'a>(
    app: &'a crate::provider_view_test_support::Fixture,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some((close, card)) =
        modal(&app.provider_settings, crate::provider_view_test_support::style(app))
    else {
        return base;
    };
    desktop_ui_controls::system_settings_common::settings_modal_overlay(Some(base), close, card)
}
