//! 系统设置中渠道配置页面的分组界面与配置项渲染。
//!
//! 本模块主要负责把应用状态转换为桌面端可渲染的 Iced 控件，并把用户操作映射回上层消息。
//! 注释聚焦调用边界、返回值和错误传播方式，便于后续维护设置页与工具栏行为时快速定位职责。

use desktop_i18n::settings_extensions::text as tr;
use crate::{ViewState, messages::Message};
use iced::Element;
use iced::widget::column;

use super::common::{number_row, panel, text_row};

/// 构建或处理 `webhook_panel` 对应的界面片段与交互数据。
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
