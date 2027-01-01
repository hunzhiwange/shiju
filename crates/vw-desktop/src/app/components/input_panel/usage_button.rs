use crate::app::{App, Message, message};
pub fn usage_button(
    app: &App,
    pane: super::ComposerPane<'_>,
    model: &str,
) -> iced::Element<'static, Message> {
    let input = if pane.focused {
        super::usage::input(app)
    } else {
        super::usage::parked_input(app, pane, model)
    };
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    desktop_chat_input::input_panel::usage_button::usage_button(input, i18n)
        .map(|_| Message::View(Box::new(message::ViewMessage::OpenUsage)))
}
