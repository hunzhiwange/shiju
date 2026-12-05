//! 系统设置中渠道配置页面的分组界面与配置项渲染。

use desktop_i18n::settings_extensions::text as tr;
use crate::{ViewState, messages::Message};
use iced::Element;
use iced::widget::column;

use super::common::{number_row, panel, text_row};

pub fn webhook_panel(app: ViewState<'_>) -> Element<'_, Message> {
    let s = &app.channels_settings;
    let body: Element<'_, Message> = if let Some(cfg) = s.webhook.as_ref() {
        column![
            number_row(
                app.desktop_locale,
                tr(app.desktop_locale, "端口"),
                cfg.port as u32,
                1,
                u16::MAX as u32,
                "",
                "webhook.port"
            ),
            text_row(
                app,
                tr(app.desktop_locale, "共享密钥"),
                tr(app.desktop_locale, "可选 Webhook 共享密钥"),
                cfg.secret.as_deref().unwrap_or(""),
                "webhook.secret",
                true,
            ),
        ]
        .spacing(12)
        .into()
    } else {
        column![].into()
    };

    panel(
        app,
        "webhook",
        "Webhook",
        tr(app.desktop_locale, "接收入站网络事件的轻量端点。"),
        s.webhook.is_some(),
        body,
    )
}
