//! Explicit setup only: opening this modal never captures focus or requests permission.
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::*;
use desktop_voice::permissions::{Permission, PermissionStatus};
use iced::{
    Alignment, Element, Length,
    widget::{button, column, row, text},
};

pub fn modal<'a, Message: Clone + 'static>(
    i18n: I18n,
    base: Element<'a, Message>,
    map: fn(OnboardingEvent) -> Message,
    statuses: [PermissionStatus; 3],
    pending: Option<&'a str>,
) -> Element<'a, Message> {
    let close = map(OnboardingEvent::Close);
    let mut permissions = column![];
    for (index, ((permission, label), status)) in [
        (Permission::Microphone, "麦克风"),
        (Permission::InputMonitoring, "输入监控"),
        (Permission::Accessibility, "辅助功能"),
    ]
    .into_iter()
    .zip(statuses)
    .enumerate()
    {
        let state = match status {
            PermissionStatus::Granted => "已允许",
            PermissionStatus::Denied => "已拒绝",
            PermissionStatus::Restricted => "受限制",
            PermissionStatus::Unsupported => "当前平台不可用",
            PermissionStatus::Unknown => "尚未确认",
            PermissionStatus::NotDetermined => "尚未申请",
        };
        if index > 0 {
            permissions = permissions.push(settings_divider());
        }
        permissions = permissions.push(
            settings_flexible_row(
                i18n.__(label),
                i18n.__(state),
                248.0,
                button(text(i18n.__("检查 / 授权")).size(14))
                    .padding([8, 14])
                    .style(rounded_action_btn_style)
                    .on_press(map(OnboardingEvent::Permission(permission))),
            )
            .padding([12, 0]),
        );
    }
    let mut body = column![
        settings_group_header(text(i18n.__("系统权限")).size(17)),
        settings_group_card(permissions),
    ]
    .spacing(8)
    .width(Length::Fill);

    if let Some(result) = pending {
        let actions = row![
            button(text(i18n.__("丢弃结果")).size(14))
                .padding([8, 14])
                .style(rounded_action_btn_style)
                .on_press(map(OnboardingEvent::Discard)),
            button(text(i18n.__("复制听写结果")).size(14))
                .padding([8, 14])
                .style(primary_action_btn_style)
                .on_press(map(OnboardingEvent::Copy)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .wrap()
        .align_x(Alignment::End);
        body = body.push(
            column![
                settings_group_heading(
                    i18n.__("保留的听写结果"),
                    i18n.__("写入未确认时先检查目标，避免重复插入。"),
                ),
                actions,
                settings_panel(text(result).size(14).width(Length::Fill)),
            ]
            .spacing(8),
        );
    }
    body = body.push(
        column![
            settings_group_header(text(i18n.__("试用跨应用听写")).size(17)),
            text(i18n.__("先在语音设置中配置并保存全局听写快捷键；关闭此弹窗，切换到其它应用的普通文本框，再按住快捷键说话。"))
                .size(14),
            text(i18n.__("松开完成；双击免提，再按完成。Escape 取消。录音不会激活 ShiJu；焦点、文本或选择区变化后拒绝插入。"))
                .size(14),
            text(i18n.__("仅 macOS；密码、安全输入、只读或无法核验的目标不写入。无法插入时结果保留在这里，由你点击复制，不自动修改剪贴板。"))
                .size(13)
                .style(settings_muted_text_style),
        ]
        .spacing(8),
    );

    let try_action = button(text(i18n.__("关闭，前往目标应用试用")).size(14))
        .padding([8, 14])
        .on_press(close.clone());
    let try_action = if pending.is_some() {
        try_action.style(rounded_action_btn_style)
    } else {
        try_action.style(primary_action_btn_style)
    };
    let footer = row![
        button(text(i18n.__("刷新权限")).size(14))
            .padding([8, 14])
            .style(rounded_action_btn_style)
            .on_press(map(OnboardingEvent::Refresh)),
        try_action,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .wrap()
    .align_x(Alignment::End);
    settings_modal_overlay(
        Some(base),
        close.clone(),
        settings_modal_layout(
            settings_modal_header(
                text(i18n.__("跨应用听写")).size(20),
                settings_close_button(close),
            ),
            body,
            Some(footer.into()),
        )
        .width(660)
        .height(620),
    )
}

#[derive(Debug, Clone)]
pub enum OnboardingEvent {
    Open,
    Close,
    Refresh,
    Copy,
    Discard,
    Permission(Permission),
}

#[cfg(test)]
#[path = "voice_onboarding_tests.rs"]
mod tests;
