use super::{App, Message, message};
use iced::Element;

pub(crate) fn with_custom_section_modal<'a>(
    app: &'a App,
    root: Element<'a, Message>,
) -> Element<'a, Message> {
    desktop_workspace::views::modals::custom_section::with_custom_section_modal(
        app.navigation_sidebar.custom_section_modal.as_ref(),
        app.general_settings.desktop_locale,
        |event| {
            use desktop_workspace::views::modals::custom_section::Event;
            Message::View(Box::new(match event {
                Event::NameChanged(value) => {
                    message::ViewMessage::CustomSectionModalNameChanged(value)
                }
                Event::Submit => message::ViewMessage::CustomSectionModalSubmitted,
                Event::Cancel => message::ViewMessage::CustomSectionModalCancelled,
            }))
        },
        root,
    )
}
