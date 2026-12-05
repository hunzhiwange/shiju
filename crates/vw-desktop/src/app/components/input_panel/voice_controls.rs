use crate::app::{App, Message};
use crate::app::message::voice::Event;
use desktop_chat_input::input_panel::voice_controls as domain;
fn map_event(event: domain::Event) -> Message {
 Message::Voice(match event { domain::Event::Start => Event::Start, domain::Event::Finish => Event::Finish, domain::Event::Cancel => Event::Cancel, domain::Event::Apply => Event::Apply })
}
fn input(app: &App) -> domain::Input { domain::Input { phase: app.voice.draft.phase, pending: app.voice.draft.pending.is_some(), ready: app.voice.ready() } }
pub(super) fn main_draft(app: &App) -> bool {
    use crate::app::message::voice_draft::Composer;
    use crate::app::message::voice_draft::Phase;
    let busy = app.voice.draft.pending.is_some()
        || matches!(app.voice.draft.phase, Phase::Recording | Phase::Transcribing);
    !busy || !app.voice.draft.scope.as_ref().is_some_and(|scope| matches!(&scope.composer, Composer::Subagent { .. }))
}
pub(super) fn view(app: &App) -> iced::Element<'_, Message> {
    if !main_draft(app) {
        return iced::widget::Space::new().into();
    }
    domain::view(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), input(app)).map(map_event)
}
pub(super) fn recording_bar(app: &App) -> iced::Element<'_, Message> { domain::recording_bar(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), input(app), app.voice.waveform.view()).map(map_event) }
