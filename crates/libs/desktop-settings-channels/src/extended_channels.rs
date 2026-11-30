//! 系统设置中渠道配置页面的分组界面与配置项渲染。
//!
//! 本模块主要负责把应用状态转换为桌面端可渲染的 Iced 控件，并把用户操作映射回上层消息。
//! 注释聚焦调用边界、返回值和错误传播方式，便于后续维护设置页与工具栏行为时快速定位职责。

use desktop_i18n::settings_extensions::text as tr;
use crate::{ViewState, messages::Message};
use iced::Element;
use iced::widget::column;

use super::common::{bool_row, number_row, panel, text_row};

#[cfg(not(target_arch = "wasm32"))]
/// 构建或处理 `email_panel` 对应的界面片段与交互数据。
///
/// # 参数
///
/// 参数来自调用方持有的应用状态、配置快照或控件输入，用于保持渲染结果与当前状态同步。
///
/// # 返回值
///
/// 返回可交给 Iced 渲染树使用的 `Element`，其中已绑定必要的消息回调。
///
/// # 错误处理
///
/// 本函数不直接返回错误；无法交互或缺省状态会在控件状态中显式表达。
pub fn email_panel(app: ViewState<'_>) -> Element<'_, Message> {
    let s = &app.channels_settings;
    let body: Element<'_, Message> = if let Some(cfg) = s.email.as_ref() {
        column![
            text_row(
                app,
                "imap_host",
                "imap.example.com",
                &cfg.imap_host,
                "email.imap_host",
                false,
            ),
            number_row(
                app.desktop_locale,
                "imap_port",
                cfg.imap_port as u32,
                1,
                u16::MAX as u32,
                "",
                "email.imap_port",
            ),
            text_row(app, "imap_folder", "INBOX", &cfg.imap_folder, "email.imap_folder", false),
            text_row(
                app,
                "smtp_host",
                "smtp.example.com",
                &cfg.smtp_host,
                "email.smtp_host",
                false,
            ),
            number_row(
                app.desktop_locale,
                "smtp_port",
                cfg.smtp_port as u32,
                1,
                u16::MAX as u32,
                "",
                "email.smtp_port",
            ),
            bool_row(
                app.desktop_locale,
                "smtp_tls",
                cfg.smtp_tls,
                tr(app.desktop_locale, "SMTP 使用 TLS"),
                "email.smtp_tls"
            ),
            text_row(
                app,
                "username",
                tr(app.desktop_locale, "邮箱用户名"),
                &cfg.username,
                "email.username",
                false
            ),
            text_row(
                app,
                "password",
                tr(app.desktop_locale, "邮箱密码"),
                &cfg.password,
                "email.password",
                true
            ),
            text_row(
                app,
                "from_address",
                "bot@example.com",
                &cfg.from_address,
                "email.from_address",
                false,
            ),
            number_row(
                app.desktop_locale,
                "idle_timeout_secs",
                cfg.idle_timeout_secs as u32,
                60,
                86_400,
                "secs",
                "email.idle_timeout_secs",
            ),
            text_row(app, "allowed_senders", "逗号或换行分隔", "", "email.allowed_senders", false,),
        ]
        .spacing(12)
        .into()
    } else {
        column![].into()
    };

    panel(
        app,
        "email",
        "Email",
        tr(app.desktop_locale, "IMAP / SMTP 收发邮件配置。"),
        s.email.is_some(),
        body,
    )
}
