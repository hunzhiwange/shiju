//! 可选择帮助文本由宿主渲染；网络页只声明复制效果。
use crate::Message;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{help as shared, panels};
use iced::{Element, Theme, Length, widget::{text, Text, Row}};
use std::borrow::Cow;

pub type HelpRenderer = for<'a> fn(&'a str, Cow<'a, str>, Option<iced::Color>, I18n) -> Element<'a, Message>;

pub(crate) fn settings_hover_help_label<'a, 'theme>(
    render: HelpRenderer, i18n: I18n, theme: impl Into<Option<&'theme Theme>>,
    title: &'a str, label: Text<'a>, description: impl Into<Cow<'a, str>>,
) -> Row<'a, Message> {
    shared::settings_hover_help_label(label, render(title, description.into(), theme.into().map(|t| t.palette().text), i18n))
}
pub(crate) fn settings_page_heading_with_help<'a>(render: HelpRenderer, i18n: I18n, theme: &Theme, title: &'a str, description: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    settings_hover_help_label(render, i18n, theme, title, text(title).size(panels::SETTINGS_PAGE_TITLE_SIZE), description).wrap().into()
}
pub(crate) fn settings_group_heading_with_help<'a, 'theme>(render: HelpRenderer, i18n: I18n, theme: impl Into<Option<&'theme Theme>>, title: &'a str, description: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    panels::settings_group_header(
        settings_hover_help_label(render, i18n, theme, title, text(title).size(17), description).wrap(),
    )
}
pub(crate) fn settings_flexible_row_with_help<'a>(render: HelpRenderer, i18n: I18n, theme: &Theme, label: &'a str, description: impl Into<Cow<'a, str>>, width: f32, control: impl Into<Element<'a, Message>>) -> iced::widget::Container<'a, Message> {
    let content = render(label, description.into(), Some(theme.palette().text), i18n);
    let label = shared::settings_hover_help_label(
        desktop_ui_controls::system_settings_common::settings_field_label(label),
        content,
    )
    .width(Length::Fill)
    .wrap();
    panels::settings_flexible_row_with_label(label, width, control)
}
pub(crate) fn with_settings_help_modal<'a>(locale: config_ui::DesktopLocale, last_copied_code_hash: Option<u64>, base: Element<'a, Message>, title: &'a str, help_text: impl Into<String>, close: Message) -> Element<'a, Message> {
    with_settings_help_modal_mapped(locale, last_copied_code_hash, base, title, help_text, close, |message| message)
}

pub(crate) fn with_settings_help_modal_mapped<'a, M: Clone + 'static>(locale: config_ui::DesktopLocale, last_copied_code_hash: Option<u64>, base: Element<'a, M>, title: &'a str, help_text: impl Into<String>, close: Message, map: fn(Message) -> M) -> Element<'a, M> {
    let i18n = I18n::new(locale);
    let help_text = help_text.into();
    let help_text = i18n.__(&help_text).to_string();
    let (icon, tip) = shared::settings_help_copy_state(last_copied_code_hash, &help_text);
    let tip = desktop_i18n::settings_runtime::text(locale, tip);
    shared::with_settings_help_modal(base, i18n.__(title).to_string(), help_text.clone(), icon, tip, map(Message::CopyCode(help_text)), map(close))
}
