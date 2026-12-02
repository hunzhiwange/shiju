use desktop_ui_controls::system_settings_common::*;
use crate::{
    Message,
    message::endpoints::{Event, message},
    state::endpoints::Form,
};
use iced::{
    Element, Length,
    widget::{button, checkbox, column, row, text, text_input},
};
use vw_api_types::agent_apps::AppId;
use vw_api_app_provider_edit::endpoints::AppProviderEndpointKind;
fn action(label: &str, event: Event, enabled: bool) -> Element<'_, Message> {
    button(text(label))
        .padding([8, 14])
        .style(rounded_action_btn_style)
        .on_press_maybe(enabled.then_some(message(event)))
        .into()
}
pub fn card<'a>(i18n: desktop_i18n::I18n,
    form: &'a Form,
    app: AppId,
) -> Element<'a, Message> {
    let input = |hint: &'static str, value: &'a str, event: fn(String) -> Event| {
        text_input(hint, value)
            .padding(SETTINGS_CONTROL_PADDING)
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_text_input_style)
            .on_input_maybe((!form.busy).then_some(move |v| message(event(v))))
    };
    let mut body = column![
        text(i18n.__("端点地址簿：保存地址，不切换当前端点；标记使用不代表请求成功。")),
        input("https://example.test/v1/messages", &form.url, Event::Url),
        checkbox(form.full_url)
            .label(i18n.__("完整请求 URL（保留路径及末尾斜杠）"))
            .style(settings_checkbox_style)
            .on_toggle_maybe((!form.busy).then_some(|v| message(Event::FullUrl(v)))),
        action(i18n.__("添加端点"), Event::Add, !form.busy),
    ]
    .spacing(10);
    for endpoint in &form.rows {
        body = body.push(settings_divider()).push(settings_section_content(
            column![
                text(&endpoint.url),
                text(i18n.format("%s · 最后使用：%s", &[((if endpoint.kind == AppProviderEndpointKind::FullUrl {
                        i18n.__("完整 URL")
                    } else {
                        i18n.__("基础 URL")
                    }).to_string()).into(), (endpoint.last_used.map(|v| v.to_string()).unwrap_or_else(|| i18n.__("未使用").into()).to_string()).into()]).expect("valid display template")),
                row![
                    action(
                        i18n.__("标记使用"),
                        Event::MarkUsed(endpoint.url.clone(), endpoint.kind),
                        !form.busy
                    ),
                    action(i18n.__("删除"), Event::Remove(endpoint.url.clone(), endpoint.kind), !form.busy)
                ]
                .spacing(8)
            ]
            .spacing(8),
        ));
    }
    if matches!(app, AppId::Claude | AppId::Codex) {
        body = body
            .push(settings_group_header(text(i18n.__("请求选项（只写）")).size(18)))
            .push(text(i18n.__("留空保留，输入 {} 清除请求头。刷新可查看配置状态。")));
        if let Some(view) = &form.options {
            let status = if view.headers_configured { i18n.__("已配置") } else { i18n.__("未配置") };
            body = body.push(text(i18n.format("请求头状态：%s", &[status.to_owned().into()]).expect("valid display template")));
        }
        body = body
            .push(settings_field_label(i18n.__("请求头")))
            .push(input(i18n.__("{\"X-Title\":\"示例\"}"), &form.headers, Event::Headers));
    }
    if let Some(notice) = &form.notice {
        body = body.push(text(i18n.__(notice)));
    }
    if form.busy {
        body = body.push(text(i18n.__("正在等待服务响应…")));
    }
    let mut footer =
        row![action(i18n.__("刷新"), Event::Refresh, !form.busy), action(i18n.__("取消"), Event::Cancel, !form.busy)]
            .spacing(10);
    if matches!(app, AppId::Claude | AppId::Codex) {
        footer = footer.push(
            button(text(i18n.__("保存请求选项")))
                .padding([8, 16])
                .style(primary_action_btn_style)
                .on_press_maybe(
                    (!form.busy && form.options.is_some()).then_some(message(Event::SaveOptions)),
                ),
        );
    }
    let card = settings_modal_layout_with_scroll_id(
        settings_modal_header(
            text(i18n.__("端点与请求选项")).size(22),
            settings_close_button(message(Event::Cancel)),
        ),
        body,
        Some(footer.into()),
        Some("cc04-endpoints-scroll"),
    )
    .width(Length::Fixed(760.))
    .height(Length::Fixed(650.));
    card.into()
}
