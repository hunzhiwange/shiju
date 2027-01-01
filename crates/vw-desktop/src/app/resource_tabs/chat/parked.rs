//! Visible, unfocused chats read their own history. Only the focused pane owns
//! the live composer, selection, dialogs and keyboard shortcuts.
use super::{App, Event, Kind, Message, SessionRuntimeState, find, find_mut, message};
use crate::app::components::{chat_panel, input_panel::ComposerPane};
use crate::app::session::EMPTY_SESSION_ID;
use crate::app::subagents::history::{self, Interaction, ReadingPane, Transcript};
use desktop_chat_view::panel::PanelPhase;
use desktop_navigation::panel::{
    project_workspace::project_path, tabs::parse_work_resource_tab_id,
};
use desktop_session::message::chat::input::popovers::ComposerScene;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{Id, Space, container, text};
use iced::{Element, Length, Task};
use session_ui_types::{ChatMessage, SessionMessageRecord};
use std::sync::{Arc, Weak};

pub(crate) struct Pane {
    scroll: Id,
    interaction: Interaction,
    source: Option<Weak<[ChatMessage]>>,
    transcript: Option<Arc<Transcript>>,
    pending: bool,
}

#[derive(Clone)]
pub struct PreviewLoaded {
    session: String,
    request: Id,
    transcript: Option<Arc<Transcript>>,
}

impl std::fmt::Debug for PreviewLoaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewLoaded").finish_non_exhaustive()
    }
}

fn visible_sessions(app: &App) -> Vec<(String, String)> {
    let nav = &app.navigation_tabs;
    let Some(group) = nav.active_group() else { return Vec::new() };
    group
        .visible_tabs()
        .filter_map(|id| {
            if nav.active_tab_id.as_deref() == Some(id) {
                return None;
            }
            let tab = nav.open_tabs.iter().find(|tab| tab.id == id)?;
            let session = if let Some(path) = project_path(tab) {
                app.session_state.parked_project_tab_sessions.get(path)?
            } else {
                let Kind::Chat(state) = &find(app, parse_work_resource_tab_id(id)?)?.kind else {
                    return None;
                };
                state.session.as_ref()?
            };
            if app.session_state.archived_session_ids.contains(session) {
                return None;
            }
            let path = app.known_session_directory(session).or_else(|| tab.project_path.clone())?;
            Some((session.clone(), path))
        })
        .collect()
}

pub(crate) fn sync(app: &mut App) -> Task<Message> {
    if app.session_state.active_session_id.is_some()
        && let Some(id) = app.main_tabs.active_chat
        && let Some(super::super::Tab { kind: Kind::Chat(state), .. }) = find_mut(app, id)
    {
        state.resolving = false;
    }
    let sessions = visible_sessions(app);
    app.main_tabs.parked_chats.retain(|id, _| sessions.iter().any(|(session, _)| id == session));
    let mut tasks = Vec::new();
    for (session, directory) in sessions {
        let cached = app.cached_chat_messages(&session);
        let source = cached.as_ref().map(Arc::downgrade);
        let existing = app.main_tabs.parked_chats.get(&session);
        if let Some(view) = existing
            && source.as_ref().is_none_or(|source| {
                view.source.as_ref().is_some_and(|old| Weak::ptr_eq(source, old))
            })
        {
            continue;
        }
        let requesting = app
            .session_state
            .session_runtime_states
            .get(&session)
            .is_some_and(|runtime| runtime.request_lifecycle.is_requesting);
        // A changed background stream is newer than the original hot snapshot.
        let hot = if existing.is_none() {
            app.session_state.session_view_cache.peek(&session)
        } else {
            None
        };
        let local = hot.map(|snapshot| (snapshot.chat(), snapshot.message_ids())).or_else(|| {
            cached.as_deref().map(|messages| {
                let ids = app
                    .session_state
                    .session_chat_message_id_cache
                    .get(&session)
                    .map_or(&[][..], Vec::as_slice);
                (messages, ids)
            })
        });
        let transcript = local.filter(|(messages, _)| !messages.is_empty() || requesting).map(
            |(messages, ids)| {
                let start = messages.len().saturating_sub(64);
                let records = messages
                    .iter()
                    .enumerate()
                    .skip(start)
                    .map(|(index, msg)| SessionMessageRecord {
                        seq_no: index as u64,
                        message_id: ids.get(index).cloned().flatten(),
                        message: msg.clone(),
                    })
                    .collect();
                let mut transcript = Transcript::from_records(records);
                if requesting {
                    transcript.follow_live_tail();
                }
                Arc::new(transcript)
            },
        );
        let request = Id::unique();
        if transcript.is_none() {
            let target = session.clone();
            let owner = session.clone();
            let token = request.clone();
            let task = Task::perform(
                async move {
                    let client = crate::app::gateway_client().ok()?;
                    let (summary, page) =
                        desktop_session::session_gateway::gateway_bounded_session_open_with_client(
                            &client, &target, &directory,
                        )
                        .await
                        .ok()?;
                    (summary.id == target).then(|| Arc::new(Transcript::from_records(page.items)))
                },
                move |transcript| {
                    message(Event::ChatPreviewLoaded(PreviewLoaded {
                        session: owner.clone(),
                        request: token.clone(),
                        transcript,
                    }))
                },
            );
            tasks.push(task);
        }
        app.main_tabs.parked_chats.insert(
            session,
            Pane {
                scroll: request,
                interaction: Interaction::default(),
                source,
                pending: transcript.is_none(),
                transcript,
            },
        );
    }
    Task::batch(tasks)
}

pub(in crate::app::resource_tabs) fn loaded(app: &mut App, result: PreviewLoaded) -> Task<Message> {
    if let Some(pane) = app.main_tabs.parked_chats.get_mut(&result.session)
        && pane.scroll == result.request
    {
        pane.pending = false;
        pane.transcript = result.transcript;
    }
    Task::none()
}

fn project_draft<'a>(
    app: &'a App,
    project: Option<&str>,
) -> (Option<&'a SessionRuntimeState>, ComposerScene, Option<usize>) {
    let owner = app.main_tabs.active_chat.and_then(|id| find(app, id));
    let (draft, scene, category) = match owner.map(|tab| &tab.kind) {
        Some(Kind::Chat(state)) => (state.draft.as_deref(), state.scene, state.category),
        _ => (
            app.session_state.session_runtime_states.get(EMPTY_SESSION_ID),
            app.session_state.input_popovers.scene,
            app.session_state.input_popovers.category,
        ),
    };
    let path = draft
        .and_then(|runtime| runtime.draft.as_ref())
        .map(|draft| draft.project_path.as_str())
        .or(app.navigation_tabs.project_path.as_deref());
    if path == project { (draft, scene, category) } else { Default::default() }
}

fn composer<'a>(
    app: &'a App,
    project: Option<&'a str>,
    chat: Option<&'a super::State>,
) -> ComposerPane<'a> {
    let session = match chat {
        Some(chat) => chat.session.as_deref(),
        None => project
            .and_then(|path| app.session_state.parked_project_tab_sessions.get(path))
            .map(String::as_str),
    };
    let (draft, scene, category) = match chat {
        Some(chat) => (chat.draft.as_deref(), chat.scene, chat.category),
        None => project_draft(app, project),
    };
    let pane = session.and_then(|id| app.main_tabs.parked_chats.get(id));
    let empty = session.is_none()
        || pane.and_then(|p| p.transcript.as_deref()).is_some_and(Transcript::is_empty);
    ComposerPane {
        session,
        project,
        runtime: match session {
            Some(id) => app.session_state.session_runtime_states.get(id),
            None => draft,
        },
        scene,
        category,
        phase: if empty {
            PanelPhase::Empty
        } else if pane.is_some_and(|p| p.pending) {
            PanelPhase::Loading
        } else {
            PanelPhase::Started
        },
        focused: false,
    }
}

pub(crate) fn project_view<'a>(app: &'a App, path: &'a str) -> Element<'a, Message> {
    view(app, Some(path), None)
}

pub(super) fn view<'a>(
    app: &'a App,
    project: Option<&'a str>,
    chat: Option<&'a super::State>,
) -> Element<'a, Message> {
    let composer = composer(app, project, chat);
    crate::app::views::project::chat_surface(
        app,
        move |_| parked_body(app, composer, chat.is_none()),
        composer,
        12.0,
        0.0,
    )
}

fn parked_body<'a>(
    app: &'a App,
    composer: ComposerPane<'a>,
    project_controls: bool,
) -> Element<'a, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let session = composer.session;
    let pane = session.and_then(|id| app.main_tabs.parked_chats.get(id));
    if let (Some(session), Some(pane)) = (session, pane)
        && let Some(transcript) = pane.transcript.as_deref().filter(|t| !t.is_empty())
    {
        history::reading_pane(
            app,
            transcript,
            i18n,
            ReadingPane {
                session,
                interaction: &pane.interaction,
                scroll: pane.scroll.clone(),
                follow_latest: true,
                viewport_height: app.window_size.1,
            },
            |_| Message::None,
        )
    } else if composer.phase == PanelPhase::Empty {
        desktop_chat_view::panel::placeholder_view(
            chat_panel::empty::empty_for_pane(app, composer),
            if project_controls {
                chat_panel::project_empty_controls(app)
            } else {
                Space::new().into()
            },
            Space::new().into(),
        )
    } else {
        let label = match pane {
            Some(pane) if pane.pending => "正在加载历史…",
            Some(pane) if pane.transcript.is_none() => "加载失败",
            _ => "暂无对话记录",
        };
        container(text(i18n.__(label)).size(13).style(settings_muted_text_style))
            .center(Length::Fill)
            .into()
    }
}

#[cfg(test)]
#[path = "parked_tests.rs"]
mod tests;
