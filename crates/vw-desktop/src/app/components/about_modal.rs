use crate::app::{App, Message, message::ViewMessage};
use desktop_navigation::components::about_modal as shared;
use shared::Message as Event;
pub fn view(app: &App) -> iced::Element<'_, Message> {
    shared::view_with_glass(
        &shared::Input {
            desktop_locale: app.general_settings.desktop_locale,
            last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
        },
        Some(&app.appearance.glass_tokens),
    )
    .map(|event| match event {
        Event::Close => Message::View(Box::new(ViewMessage::ToggleAboutModal)),
        Event::CopyCode(text) => Message::CopyCode(text),
    })
}
