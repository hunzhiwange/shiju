pub(crate) mod catalog;
pub(crate) mod lifecycle;
pub(crate) mod local;
mod presentation;
pub(crate) mod uninstall;

use crate::app::{
    Message,
    message::{SettingsMessage, settings::AppsCatalogMessage},
};

pub(super) fn message(value: AppsCatalogMessage) -> Message {
    Message::Settings(SettingsMessage::AppsCatalog(value))
}

pub(super) fn domain_event(action: desktop_settings_apps::system_settings_apps::Action) -> Message {
    use desktop_settings_apps::system_settings_apps::Action;
    use crate::app::message::settings::apps_lifecycle::LifecycleMessage;
    let value = match action {
        Action::Preview(request) => AppsCatalogMessage::Lifecycle(LifecycleMessage::Preview(request)),
        Action::LifecycleClose => AppsCatalogMessage::Lifecycle(LifecycleMessage::Close),
        Action::LifecycleConfirm => AppsCatalogMessage::Lifecycle(LifecycleMessage::Confirm),
        Action::LifecycleRefresh => AppsCatalogMessage::Lifecycle(LifecycleMessage::Refresh),
        Action::LifecycleCancel => AppsCatalogMessage::Lifecycle(LifecycleMessage::Cancel),
        Action::Download => return Message::View(crate::app::message::ViewMessage::OpenUrlExternal(desktop_settings_apps::system_settings_apps::uninstall::MANUAL_DOWNLOAD_URL.into())),
    };
    message(value)
}
