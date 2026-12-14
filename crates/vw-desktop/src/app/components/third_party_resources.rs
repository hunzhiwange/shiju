use crate::app::{App, Message};
use iced::{Element, Length, widget::column};

pub(crate) fn sessions(app: &App) -> Element<'_, Message> {
    column![
        super::external_sessions::view(
            &app.apps_catalog.external_sessions,
            crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        ),
    ]
    .spacing(16)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
