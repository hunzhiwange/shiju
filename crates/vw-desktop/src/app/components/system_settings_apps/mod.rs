pub(crate) mod catalog;
pub(super) mod details;
pub(crate) mod lifecycle;
pub(crate) mod local;
mod presentation;
pub(crate) mod uninstall;

use crate::app::{
    Message,
    i18n::I18n,
    message::{SettingsMessage, settings::AppsCatalogMessage},
    state::AppsCatalogState,
};
use iced::{Element, Theme};

pub(super) fn message(value: AppsCatalogMessage) -> Message {
    Message::Settings(SettingsMessage::AppsCatalog(value))
}

pub(crate) fn view_overlays<'a>(
    app: &'a crate::app::App,
    i18n: I18n,
    theme: &Theme,
    base: Element<'a, Message>,
) -> Element<'a, Message> {

    let state = &app.apps_catalog;
    let base = crate::app::components::openclaw_catalog::overlay(i18n, &state.openclaw_catalog, base);
    let base = crate::app::components::workspace_files::overlay(i18n, &state.workspace_files, &state.host, base);
    let base = crate::app::components::daily_memory::overlay(i18n, &state.daily_memory, base);
    let base = crate::app::components::openclaw_tools::overlay(i18n, &state.openclaw_tools, base);
    let base = crate::app::components::openclaw_env::overlay(i18n, &state.openclaw_env, base);
    let base = crate::app::components::openclaw_model::overlay(i18n, &state.openclaw_model, base);
    let base = crate::app::components::openclaw_defaults::overlay(i18n, &state.openclaw_defaults, base);
    launch::overlay(
        app, i18n, theme,
        preferences::overlay(state, i18n, theme,
            lifecycle::overlay(i18n, &state.lifecycle, &state.host, base)),
    )
}

pub(crate) mod preferences;

pub(crate) mod launch;

pub(super) fn view_state(state: &AppsCatalogState) -> desktop_settings_apps::system_settings_apps::ViewState<'_> {
    desktop_settings_apps::system_settings_apps::ViewState {
        rows: &state.rows, preferences: &state.preferences, lifecycle: &state.lifecycle,
        host: &state.host, loading: state.loading,
        expanded: state.expanded,
    }
}

pub(super) fn domain_event(action: desktop_settings_apps::system_settings_apps::Action) -> Message {
    use desktop_settings_apps::system_settings_apps::Action;
    use crate::app::message::settings::apps_lifecycle::LifecycleMessage;
    let value = match action {
        Action::RefreshObservation(id) => AppsCatalogMessage::RefreshObservation(id),
        Action::PreferencesOpen => AppsCatalogMessage::Preferences(preferences::PreferencesMessage::Open),
        Action::LaunchOpen(id, installation) => AppsCatalogMessage::Launch(launch::LaunchMessage::Open(id, installation)),
        Action::Preview(request) => AppsCatalogMessage::Lifecycle(LifecycleMessage::Preview(request)),
        Action::LifecycleClose => AppsCatalogMessage::Lifecycle(LifecycleMessage::Close),
        Action::LifecycleConfirm => AppsCatalogMessage::Lifecycle(LifecycleMessage::Confirm),
        Action::LifecycleRefresh => AppsCatalogMessage::Lifecycle(LifecycleMessage::Refresh),
        Action::LifecycleCancel => AppsCatalogMessage::Lifecycle(LifecycleMessage::Cancel),
        Action::Providers(id) => AppsCatalogMessage::SelectApp(id),
        Action::Download => return Message::View(crate::app::message::ViewMessage::OpenUrlExternal(desktop_settings_apps::system_settings_apps::uninstall::MANUAL_DOWNLOAD_URL.into())),
    };
    message(value)
}
