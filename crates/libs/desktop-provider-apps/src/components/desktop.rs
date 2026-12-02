use desktop_ui_controls::system_settings_common::*;
use super::help::Help;
use crate::{
    Message,
    message::desktop::{Event, message},
    state::desktop::{ACCOUNT_ID_REQUIRED, Form},
};
use iced::{
    Alignment, Element, Length,
    widget::{button, checkbox, column, container, row, text, text_input},
};
pub fn card<'a>(
    form: &'a Form,
    help: Help<'_>,
) -> Element<'a, Message> {
    let i18n = help.i18n;
    let active = !form.busy;
    let input = |label, value, event: fn(String) -> Event| {
        text_input(label, value)
            .padding(SETTINGS_CONTROL_PADDING)
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_text_input_style)
            .on_input_maybe(active.then_some(move |v| message(event(v))))
    };
    let action = |label: &'static str, event: Event, enabled: bool| {
        button(text(label))
            .padding([8, 14])
            .style(rounded_action_btn_style)
            .on_press_maybe(enabled.then_some(message(event)))
    };
    let mut body = column![
        text(i18n.__("目录保存与主机应用分别执行。应用成功后，请完全退出并重新启动 Claude Desktop。"))
            .size(13)
            .style(settings_muted_text_style),
    ]
    .spacing(12)
    .width(Length::Fill);
    if let Some(notice) = &form.notice {
        body = body.push(settings_panel(text(i18n.__(notice)).size(14)));
    }
    if form.busy {
        body = body.push(text(i18n.__("正在加载…")).style(settings_muted_text_style));
    }

    let mut direct = column![].spacing(8);
    if form.create {
        direct = direct.push(settings_field_label(i18n.__("供应商标识"))).push(input(
            i18n.__("新的唯一标识"),
            &form.id,
            Event::Id,
        ));
    }
    if form.direct_editable {
        direct = direct
            .push(settings_field_label(i18n.__("名称")))
            .push(input(i18n.__("供应商名称"), &form.name, Event::Name))
            .push(
                checkbox(form.official)
                    .label(i18n.__("使用 Desktop 已有官方登录"))
                    .style(settings_checkbox_style)
                    .on_toggle_maybe(active.then_some(|v| message(Event::Official(v)))),
            );
        if !form.official {
            direct = direct
                .push(settings_field_label(i18n.__("API 地址")))
                .push(input("https://…", &form.base_url, Event::BaseUrl));
            if form.endpoint_needs_account_id() {
                direct = direct.push(text(i18n.__(ACCOUNT_ID_REQUIRED)).size(13).style(settings_muted_text_style));
            }
            direct = direct
                .push(settings_field_label(i18n.__("完整密钥")))
                .push(settings_control_with_hint(
                    input(i18n.__("输入完整密钥"), &form.key, Event::Key).secure(true),
                    i18n.__("保存直连配置时需重新输入；读取不会返回密钥"),
                ));
        }
        direct = direct
            .push(
                checkbox(form.apply)
                    .label(if form.create {
                        i18n.__("仅在尚无直连供应商时同时激活")
                    } else {
                        i18n.__("若当前正在使用此档案，同时应用")
                    })
                    .style(settings_checkbox_style)
                    .on_toggle_maybe(active.then_some(|v| message(Event::Apply(v)))),
            );
        if !form.create {
            direct = direct.push(action(i18n.__("应用已保存的直连配置"), Event::Activate, active));
        }
    }
    if form.create || form.direct_editable {
        body = body
            .push(settings_group_header(text(i18n.__("直连配置")).size(17)))
            .push(settings_section_content(direct));
    }
    if !form.create && !form.direct_editable {
        body = body
            .push(settings_error_banner(i18n.__("此档案使用不支持的凭据或配置形态，无法在此表单修改。")));
    }

    let cancel = message(Event::Cancel);
    let header = settings_modal_header(
        text(i18n.__("Claude Desktop · 供应商配置")).size(20),
        settings_close_button(cancel.clone()),
    );
    let actions = row![
        action(i18n.__("从 Claude 导入兼容档案"), Event::Import, active),
        button(text(i18n.__("保存直连"))).padding([8, 14]).style(primary_action_btn_style).on_press_maybe(
            (active && form.direct_editable && !form.id.is_empty() && !form.name.is_empty()
                && !form.endpoint_needs_account_id())
                .then_some(message(Event::SaveDirect))
        ),
        action(i18n.__("取消 / 关闭"), Event::Cancel, active),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .wrap();
    let card = settings_modal_layout_with_scroll_id(
        header,
        body,
        Some(actions.into()),
        Some("desktop-provider-form"),
    )
    .width(800)
    .height(680);
    container(card).padding(12).into()
}
