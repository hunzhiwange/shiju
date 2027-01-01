use crate::app::{App, Message};
use iced::Element;
pub(crate) fn map(message: desktop_account_ui::view::Message) -> Message {
    match message {
        desktop_account_ui::view::Message::Account(message) => Message::Account(Box::new(message)),
        desktop_account_ui::view::Message::OpenSettings => Message::Batch(vec![
            Message::Account(Box::new(crate::app::message::AccountMessage::CloseMenu)),
            Message::View(Box::new(crate::app::message::ViewMessage::OpenSystemSettingsTab(
                crate::app::components::system_settings::SystemTab::General,
            ))),
        ]),
        desktop_account_ui::view::Message::OpenInstallGuide => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                Message::SkillHub(Box::new(crate::app::message::SkillHubMessage::OpenInstallGuide))
            }
            #[cfg(target_arch = "wasm32")]
            {
                Message::Account(Box::new(crate::app::message::AccountMessage::CloseMenu))
            }
        }
    }
}
#[cfg(test)]
pub(crate) fn trigger_label(app: &App) -> String {
    desktop_account_ui::view::trigger_label(&app.account, app.general_settings.desktop_locale)
}
pub(crate) fn view(app: &App) -> Element<'_, Message> {
    desktop_account_ui::view::view_with_popup_theme(
        &app.account,
        app.general_settings.desktop_locale,
        Some(app.appearance.app_theme.clone()),
    )
    .map(map)
}
pub(crate) fn monthly_quota(app: &App) -> Option<Element<'_, Message>> {
    desktop_account_ui::view::monthly_quota(&app.account, app.general_settings.desktop_locale)
        .map(|view| view.map(map))
}
