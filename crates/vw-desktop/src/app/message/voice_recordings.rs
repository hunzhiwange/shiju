use crate::app::{App, Message};
use iced::Task;
pub use desktop_voice_ui::message::voice_recordings::{Event, State};
use desktop_voice_ui::message::voice_recordings as domain;
fn message(event: Event) -> Message { Message::Voice(Box::new(super::voice::Event::Recordings(event))) }
pub(super) fn invalidate(
    app: &mut App,
    endpoint: &gateway_endpoint::GatewayEndpoint,
    scope: Option<super::voice_draft::Scope>,
) {
    let visible = super::settings::voice::visible(app);
    domain::invalidate(
        &mut app.voice.recordings,
        scope,
        endpoint,
        visible,
        crate::app::voice::recordings::path(),
    );
}
pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let endpoint = crate::app::gateway_client_endpoint();
    let scope = super::voice::scope_for_endpoint(app, &endpoint);
    invalidate(app, &endpoint, scope.clone());
    let active = app.voice.chat_active();
    let busy = matches!(
        app.voice.draft.phase,
        super::voice_draft::Phase::Recording | super::voice_draft::Phase::Transcribing
    );
    match domain::update(
        &mut app.voice.recordings,
        event,
        active,
        busy,
        app.voice.settings.preview.is_some(),
        scope,
        endpoint,
        crate::app::voice::recordings::path(),
        crate::app::voice::preferences::path(),
    ) {
        Ok(domain::Outcome::None) => Task::none(),
        Ok(domain::Outcome::Task(task)) => task.map(message),
        Ok(domain::Outcome::Apply(text)) => { super::voice::paste(app, text, false); app.voice.recordings.stop(); Task::none() }
        Err(error) => super::voice::feedback(app, crate::app::state::ToastKind::Error, error),
    }
}
#[cfg(test)]
#[path = "voice_recordings_tests.rs"]
mod tests;
