use desktop_chat_input::input_panel::voice_controls::{self, Event, Input};
use desktop_i18n::I18n;
use iced::{Element, Task, widget::text_editor};

use crate::app::message::{
    voice::{self, Event as Voice},
    voice_draft::{Composer, Phase},
};
use crate::app::{App, Message};

use super::{SessionKey, Surface, Tab, composer_context::editable_tab, update::Action, view::View};

fn target(tab: &Tab) -> Composer {
    Composer::Panel { session: tab.session.id.clone(), view: tab.reply_context.draft_id() }
}

fn resolve<'a>(app: &'a App, composer: &Composer) -> Option<(Surface, &'a str, &'a Tab)> {
    let Composer::Panel { session, view } = composer else { return None };
    [Surface::Workbench, Surface::Terminal].into_iter().find_map(|surface| {
        let (project_id, tab) = editable_tab(app, surface, session)?;
        (tab.reply_context.draft_id() == *view && super::update::current_scope(surface.state(app)))
            .then_some((surface, project_id, tab))
    })
}

pub(in crate::app) fn editor<'a>(
    app: &'a App,
    composer: &Composer,
) -> Option<(&'a text_editor::Content, &'a str)> {
    let (_, _, tab) = resolve(app, composer)?;
    Some((&tab.reply, tab.session.directory.as_str()))
}

pub(in crate::app) fn editor_mut<'a>(
    app: &'a mut App,
    composer: &Composer,
) -> Option<&'a mut text_editor::Content> {
    let (surface, project_id, tab) = resolve(app, composer)?;
    let key = SessionKey { project: project_id.to_owned(), session: tab.session.id.clone() };
    Some(&mut surface.state_mut(app).tab_mut(&key)?.reply)
}

fn owns(app: &App, tab: &Tab) -> bool {
    app.voice.draft.scope.as_ref().is_some_and(|scope| {
        matches!(&scope.composer, Composer::Panel { session, view }
            if session == &tab.session.id && *view == tab.reply_context.draft_id())
            && scope.project.as_deref() == Some(tab.session.directory.as_str())
    })
}

fn busy(app: &App) -> bool {
    app.voice.draft.pending.is_some()
        || matches!(app.voice.draft.phase, Phase::Recording | Phase::Transcribing)
}

pub(super) fn recording(app: &App, tab: &Tab) -> bool {
    owns(app, tab) && matches!(app.voice.draft.phase, Phase::Recording | Phase::Transcribing)
}

pub(super) fn controls<'a>(
    app: &App,
    ui: View,
    key: &SessionKey,
    tab: &Tab,
    input: Element<'a, Message>,
    enabled: bool,
) -> (Element<'a, Message>, Option<Element<'a, Message>>) {
    let own = owns(app, tab);
    let state = Input {
        phase: if own { app.voice.draft.phase } else { Phase::Idle },
        pending: own && app.voice.draft.pending.is_some(),
        ready: own && app.voice.ready(),
    };
    let is_recording = recording(app, tab);
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let key = key.clone();
    let emit = move |event| ui.msg(Action::ReplyVoice(key.clone(), event));
    if is_recording {
        let bar = voice_controls::recording_bar(i18n, state, app.voice.waveform.view());
        return (bar.map(emit), None);
    }
    let microphone =
        (enabled && (own || !busy(app))).then(|| voice_controls::view(i18n, state).map(emit));
    (input, microphone)
}

pub(super) fn update(
    app: &mut App,
    surface: Surface,
    key: &SessionKey,
    event: Event,
) -> Task<Message> {
    let Some((_, tab)) =
        editable_tab(app, surface, &key.session).filter(|(id, _)| key.project == *id)
    else {
        return Task::none();
    };
    if matches!(event, Event::Start) {
        if busy(app) {
            return Task::none();
        }
        let composer = target(tab);
        return voice::start_dictation(app, Some(composer));
    }
    if !owns(app, tab) {
        return Task::none();
    }
    voice::update(
        app,
        match event {
            Event::Finish => Voice::Finish,
            Event::Cancel => Voice::Cancel,
            Event::Apply => Voice::Apply,
            Event::Start => return Task::none(),
        },
    )
}
