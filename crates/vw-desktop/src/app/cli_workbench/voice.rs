use desktop_chat_input::input_panel::voice_controls::{self, Event, Input};
use desktop_i18n::I18n;
use iced::{Element, Task, widget::text_editor};
use vw_api_types::cli_workbench::CliWorkbenchTarget;

use crate::app::message::{
    voice::{self, Event as Voice},
    voice_draft::{Composer, Phase},
};
use crate::app::{App, Message, Screen};

use super::{Project, SessionKey, Tab, update::Action, view::View};

fn target(tab: &Tab) -> Composer {
    Composer::Panel { session: tab.session.id.clone(), view: tab.reply_context.draft_id() }
}

fn visible_project(app: &App) -> Option<(&str, &Project)> {
    let state = &app.cli_workbench;
    if app.navigation_tabs.screen != Screen::CliWorkbench
        || app.navigation_panels.show_system_settings
        || state.dialog.is_some()
        || !super::update::current_scope(state)
    {
        return None;
    }
    state.selected_project().filter(|(_, project)| !project.disconnected)
}

fn editable_tab<'a>(project: &'a Project, session: &str) -> Option<&'a Tab> {
    project.tabs.get(session).filter(|tab| {
        matches!(&tab.session.target, CliWorkbenchTarget::Acp { .. })
            && project.panes.is_visible_tab(tab.view_id)
            && tab.can_edit_reply()
    })
}

fn resolve<'a>(app: &'a App, composer: &Composer) -> Option<(&'a str, &'a Tab)> {
    let Composer::Panel { session, view } = composer else { return None };
    let (project_id, project) = visible_project(app)?;
    let tab = editable_tab(project, session)?;
    (tab.reply_context.draft_id() == *view).then_some((project_id, tab))
}

pub(in crate::app) fn editor<'a>(
    app: &'a App,
    composer: &Composer,
) -> Option<(&'a text_editor::Content, &'a str)> {
    let (_, tab) = resolve(app, composer)?;
    Some((&tab.reply, tab.session.directory.as_str()))
}

pub(in crate::app) fn paste(
    app: &mut App,
    composer: &Composer,
    cursor: Option<text_editor::Cursor>,
    text: String,
) {
    let Some((project_id, tab)) = resolve(app, composer) else { return };
    let key = SessionKey { project: project_id.to_owned(), session: tab.session.id.clone() };
    if let Some(tab) = app.cli_workbench.tab_mut(&key) {
        desktop_voice_ui::message::voice::paste(&mut tab.reply, cursor, text);
    }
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

pub(super) fn recording(app: &App, key: &SessionKey, tab: &Tab) -> bool {
    app.cli_workbench.selected.as_ref() == Some(&key.project)
        && owns(app, tab)
        && matches!(app.voice.draft.phase, Phase::Recording | Phase::Transcribing)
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
    let is_recording = recording(app, key, tab);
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

pub(super) fn update(app: &mut App, key: &SessionKey, event: Event) -> Task<Message> {
    let Some((project_id, project)) = visible_project(app) else { return Task::none() };
    let Some(tab) = editable_tab(project, &key.session).filter(|_| key.project == project_id)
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
