pub use desktop_settings_voice::Event;
use crate::app::{App, Message};
use iced::Task;
fn message(event: Event) -> Message {
    Message::Settings(Box::new(super::SettingsMessage::Voice(event)))
}
pub(in crate::app::message) fn visible(app: &App) -> bool {
    app.navigation_panels.show_system_settings
        && app.navigation_panels.system_settings_tab
            == crate::app::components::system_settings::SystemTab::Voice
}
pub(in crate::app::message) fn invalidate(
    app: &mut App,
    endpoint: &gateway_endpoint::GatewayEndpoint,
) {
    let visible = visible(app);
    desktop_settings_voice::invalidate(&mut app.voice.settings, endpoint, visible);
}
pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let endpoint = crate::app::gateway_client_endpoint();
    invalidate(app, &endpoint);
    match event {
        Event::Feedback(true, text) => return app.show_toast(crate::app::state::ToastKind::Success, desktop_i18n::settings::message(desktop_i18n::I18n::new(app.general_settings.desktop_locale), &text)),
        Event::Feedback(false, text) => return app.show_error_toast(desktop_i18n::settings::message(desktop_i18n::I18n::new(app.general_settings.desktop_locale), &text)),
        Event::Onboarding => return super::super::voice::update(
            app, super::super::voice::Event::Onboarding(super::super::voice::OnboardingEvent::Open),
        ),
        _ => {}
    }
    if desktop_settings_voice::cancels_activity(&app.voice.settings, app.voice.hotkeys.machine.active, &event) {
        super::super::voice::cancel(app);
    }
    let blocked = app.voice.chat_active() || app.voice.recordings.replay.is_some()
        || matches!(app.voice.draft.phase, super::super::voice_draft::Phase::Recording | super::super::voice_draft::Phase::Transcribing);
    desktop_settings_voice::update(
        &mut app.voice.settings,
        &mut app.voice.hotkeys,
        blocked,
        endpoint,
        crate::app::voice::preferences::path(),
        event,
    )
    .map(message)
}
#[cfg(all(test, target_os = "macos"))]
#[path = "voice_tests.rs"]
mod tests;

#[cfg(test)]
pub use desktop_settings_voice::Loaded;
#[cfg(test)]
pub use desktop_settings_voice::LocalResources;
