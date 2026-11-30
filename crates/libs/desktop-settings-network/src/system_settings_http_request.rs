//! 系统设置中 http request 配置页面的界面拼装与交互消息转换。
//!
//! 本模块主要负责把应用状态转换为桌面端可渲染的 Iced 控件，并把用户操作映射回上层消息。
//! 注释聚焦调用边界、返回值和错误传播方式，便于后续维护设置页与工具栏行为时快速定位职责。

use desktop_ui_controls::number_input::NumberInput;
use desktop_ui_controls::system_settings_common::*;
use crate::help::{settings_page_heading_with_help, settings_group_heading_with_help, settings_flexible_row_with_help};
use desktop_i18n::I18n;
use desktop_i18n::settings_extensions::{text as tr};
use crate::messages::*;
use crate::Message;
use iced::widget::{checkbox, column, container, row, text};
use desktop_ui_controls::system_settings_common::tag_editor::TagEditor;
use iced::{Alignment, Element, Length};

fn field_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings_flexible_row_with_help(
        app.render_help,
        I18n::new(app.desktop_locale),
        app.app_theme,
        label,
        description,
        360.0,
        control,
    )
    .into()
}

fn text_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    placeholder: &'static str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    field_row(
        app,
        label,
        description,
        settings_text_input(placeholder, value).on_input(on_input).width(Length::Fill),
    )
}

fn bool_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    checked: bool,
    checkbox_label: &'static str,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    field_row(
        app,
        label,
        description,
        checkbox(checked).label(checkbox_label).on_toggle(on_toggle).style(settings_checkbox_style),
    )
}

fn number_display(value: u32, suffix: &str) -> String {
    if suffix.is_empty() { value.to_string() } else { format!("{value} {suffix}") }
}

fn normalize_number_value(raw: f32, min: u32, max: u32) -> u32 {
    raw.round().clamp(min as f32, max as f32) as u32
}

fn number_row<'a>(
    app: View<'a>,
    label: &'static str,
    description: &'static str,
    value: u32,
    min: u32,
    max: u32,
    suffix: &'static str,
    hint: Option<&'static str>,
    on_change: impl Fn(u32) -> Message + 'a,
) -> Element<'a, Message> {
    let display = number_display(value, suffix);
    let control = row![
        NumberInput::new(value as f32, min as f32, max as f32, 1.0, 0, 0.15, Message::None, move |raw| {
            on_change(normalize_number_value(raw, min, max))
        })
        .settings_style(),
        settings_value_badge(display),
    ]
    .spacing(16)
    .align_y(Alignment::Center);
    let control: Element<'_, Message> = if let Some(hint) = hint {
        settings_control_with_hint(control, hint)
    } else {
        control.into()
    };

    field_row(app, label, description, control)
}

/// 构建或处理 `view` 对应的界面片段与交互数据。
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
pub fn view<'a>(app: View<'a>) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    column![
        settings_page_heading_with_help(
        app.render_help,
            i18n,
            app.app_theme,
            tr(app.desktop_locale, "网络请求配置"),
            tr(app.desktop_locale, "配置网络请求工具的开关、超时、响应大小限制和域名白名单。"),
        ),
        content(app),
    ]
    .spacing(16)
    .width(Length::Fill)
    .into()
}

pub fn content<'a>(app: View<'a>) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let s = &app.http_request_settings;

    let enabled_row = bool_row(
        app,
        tr(app.desktop_locale, "启用"),
        tr(app.desktop_locale, "控制是否启用网络请求工具。"),
        s.enabled,
        tr(app.desktop_locale, "启用网络请求工具"),
        |value| {
            Message::HttpRequest(HttpRequestMessage::EnabledToggled(
                value,
            ))
        },
    );

    let max_response_size_row = number_row(
        app,
        tr(app.desktop_locale, "响应大小上限"),
        tr(app.desktop_locale, "较大的响应会增加内存占用与模型上下文成本。"),
        s.max_response_size,
        0,
        u32::MAX,
        tr(app.desktop_locale, "字节"),
        Some(tr(app.desktop_locale, "`0` 表示不限制响应体大小。")),
        |value| {
            Message::HttpRequest(
                HttpRequestMessage::MaxResponseSizeChanged(value),
            )
        },
    );

    let timeout_secs_row = number_row(
        app,
        tr(app.desktop_locale, "超时时间"),
        tr(app.desktop_locale, "`0` 会在运行时回退到安全默认值 30 秒。"),
        s.timeout_secs,
        0,
        86_400,
        tr(app.desktop_locale, "秒"),
        None,
        |value| {
            Message::HttpRequest(HttpRequestMessage::TimeoutSecsChanged(
                value,
            ))
        },
    );

    let user_agent_row = text_row(
        app,
        "User-Agent",
        tr(app.desktop_locale, "请求默认携带的 User-Agent。"),
        config_tools::DEFAULT_USER_AGENT,
        &s.user_agent,
        |value| {
            Message::HttpRequest(HttpRequestMessage::UserAgentChanged(
                value,
            ))
        },
    );

    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let mut domain_editor = TagEditor::new(i18n, &s.allowed_domains, &s.new_allowed_domain_input, i18n.__("域名"));
    domain_editor.add = Some(Message::HttpRequest(HttpRequestMessage::AddAllowedDomain));
    let mut allowed_domains = column![
        field_row(
            app,
            tr(app.desktop_locale, "新增域名"),
            tr(app.desktop_locale, "支持精确域名、子域模式或 *。例如：example.com 或 *.example.org。"),
            settings_control_with_hint(
                domain_editor.view(
                    |value| Message::HttpRequest(HttpRequestMessage::NewAllowedDomainChanged(value)),
                    |index| Message::HttpRequest(HttpRequestMessage::RemoveAllowedDomain(index)),
                ),
                tr(app.desktop_locale, "默认的 `*` 允许所有公网域名。"),
            ),
        ),
    ];
    if s.allowed_domains.is_empty() {
        allowed_domains = allowed_domains.push(
            container(text(tr(
                app.desktop_locale,
                "当前未配置允许域名；启用工具后仍会因为白名单为空而拒绝所有请求。",
            )).size(13).style(settings_muted_text_style)).padding([12, 0]),
        );
    }

    let content = column![
        settings_group_heading_with_help(
        app.render_help,
            i18n,
            app.app_theme,
            tr(app.desktop_locale, "基础行为"),
            tr(
                app.desktop_locale,
                "控制 http_request 工具的启用状态、超时、最大响应体大小和默认 User-Agent。"
            ),
        ),
        settings_group_card(column![
            enabled_row,
            settings_divider(),
            max_response_size_row,
            settings_divider(),
            timeout_secs_row,
            settings_divider(),
            user_agent_row,
        ]),
        settings_group_heading_with_help(
        app.render_help,
            i18n,
            app.app_theme,
            tr(app.desktop_locale, "允许域名"),
            tr(
                app.desktop_locale,
                "维护 http_request.allowed_domains 白名单。列表为空时默认拒绝所有外部请求。"
            ),
        ),
        settings_group_card(allowed_domains),
    ]
    .spacing(16)
    .width(Length::Fill);

    container(content).width(Length::Fill).into()
}




#[derive(Clone, Copy)]
pub struct View<'a> {
    pub http_request_settings: &'a crate::app_init::state::HttpRequestSettingsState,
    pub desktop_locale: config_ui::DesktopLocale,
    pub app_theme: &'a iced::Theme,
    pub render_help: crate::help::HelpRenderer,
}
#[cfg(test)]
#[path = "system_settings_http_request_tests.rs"]
mod tests;
