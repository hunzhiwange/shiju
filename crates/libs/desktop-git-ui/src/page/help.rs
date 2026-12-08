use super::Message;
use super::ViewContext;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::help as shared;
use iced::Element;
use iced::widget::Row;
use iced::widget::Text;
use iced::widget::column;

pub(super) fn settings_hover_help_label<'a>(
    i18n: I18n,
    title: &'a str,
    label: Text<'a>,
    description: &'a str,
    details: Element<'a, Message>,
) -> Row<'a, Message> {
    let summary = desktop_chat_view::message_view::markdown_selection::selectable_titled_text(
        title,
        description,
        None,
        i18n,
    );
    shared::settings_hover_help_label(label, column![summary, details].spacing(8).into())
}
pub fn with_settings_help_modal<'a, E: Clone + 'static>(
    app: &ViewContext<'_>,
    base: Element<'a, E>,
    title: &str,
    help_text: impl Into<String>,
    close_message: Message,
    map: fn(Message) -> E,
) -> Element<'a, E> {
    let help_text = help_text.into();
    let i18n = I18n::new(app.desktop_locale);
    let help_text = i18n.__(&help_text).to_owned();
    let (icon, tip) = shared::settings_help_copy_state(app.last_copied_code_hash, &help_text);
    let tip = desktop_i18n::settings_runtime::text(app.desktop_locale, tip);
    let copy = Message::CopyCode(help_text.clone());
    shared::with_settings_help_modal(
        base,
        i18n.__(title).to_owned(),
        help_text,
        icon,
        tip,
        map(copy),
        map(close_message),
    )
}
