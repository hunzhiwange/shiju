use crate::app::{App, Message};
use crate::app::message::voice::Event;
use desktop_chat_input::input_panel::voice_controls as domain;
fn map_event(event: domain::Event) -> Message {
 Message::Voice(Box::new(match event { domain::Event::Start => Event::Start, domain::Event::Finish => Event::Finish, domain::Event::Cancel => Event::Cancel, domain::Event::Apply => Event::Apply }))
}
fn input(app: &App) -> domain::Input { domain::Input { phase: app.voice.draft.phase, pending: app.voice.draft.pending.is_some(), ready: app.voice.ready() } }
pub(super) fn main_draft(app: &App) -> bool {
    use crate::app::message::voice_draft::Composer;
    use crate::app::message::voice_draft::Phase;
    let busy = app.voice.draft.pending.is_some()
        || matches!(app.voice.draft.phase, Phase::Recording | Phase::Transcribing);
    !busy || !app.voice.draft.scope.as_ref().is_some_and(|scope| matches!(&scope.composer, Composer::Panel { .. }))
}
pub(super) fn view(app: &App, focused: bool) -> iced::Element<'_, Message> {
    if focused && !main_draft(app) {
        return iced::widget::Space::new().into();
    }
    let state = if focused {
        input(app)
    } else {
        domain::Input {
            phase: crate::app::message::voice_draft::Phase::Idle,
            pending: false,
            ready: app.voice.ready(),
        }
    };
    domain::view(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), state).map(map_event)
}
pub(super) fn recording_bar(app: &App) -> iced::Element<'_, Message> { domain::recording_bar(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), input(app), app.voice.waveform.view()).map(map_event) }
