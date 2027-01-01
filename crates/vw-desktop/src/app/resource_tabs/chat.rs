use super::{App, Event, Kind, Message, active_promoted, find, find_mut, message, panel, tabs};
use crate::app::message::{ProjectMessage, project};
use crate::app::session::EMPTY_SESSION_ID;
use crate::app::state::SessionRuntimeState;
use desktop_session::message::chat::input::popovers::ComposerScene;
use iced::{Element, Task};

mod parked;
pub(super) use parked::loaded;
pub(crate) use parked::{Pane, PreviewLoaded, project_view, sync};

#[derive(Default)]
pub(super) struct State {
    session: Option<String>,
    resolving: bool,
    // The composer uses EMPTY_SESSION_ID until the first send. While this tab
    // owns the composer, keep the project's unsent draft here, and vice versa.
    draft: Option<Box<SessionRuntimeState>>,
    scene: ComposerScene,
    category: Option<usize>,
}

pub(crate) fn session_for<'a>(
    app: &'a App,
    id: u64,
    active_chat: Option<u64>,
    active_session: Option<&'a str>,
) -> Option<&'a str> {
    let Kind::Chat(state) = &find(app, id)?.kind else { return None };
    if active_chat == Some(id) && !state.resolving {
        active_session
    } else {
        state.session.as_deref()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn bind_restored(app: &mut App, id: u64, session: String) {
    if let Some(super::Tab { kind: Kind::Chat(state), .. }) = find_mut(app, id) {
        state.session = Some(session);
    }
}

pub(super) fn open(app: &mut App, id: u64) -> Task<Message> {
    if let Some(path) = app.navigation_tabs.project_path.clone() {
        return start(app, id, path);
    }
    let user = app.session_state.gateway_user_generation;
    let navigation = app.session_state.session_view_cache.navigation_generation;
    panel::resolve_chat_workspace()
        .map(move |result| message(Event::ChatWorkspaceResolved(id, user, navigation, result)))
}

pub(super) fn start(app: &mut App, id: u64, path: String) -> Task<Message> {
    if app.workspace_state.new_session_creating || path.trim().is_empty() {
        return Task::none();
    }
    // A delayed workspace response must still belong to a main launcher.
    let key = tabs::work_resource_tab_id(id);
    let Some(tab) = app.navigation_tabs.open_tabs.iter_mut().find(|tab| tab.id == key) else {
        return Task::none();
    };
    tab.project_path = Some(path.clone());
    if let Some(tab) = find_mut(app, id) {
        tab.project = Some(path);
    }
    super::replace_launcher(app, id, Kind::Chat(State::default()));
    super::show_main_tab(app, id)
}

pub(crate) fn change_project(app: &mut App, path: &str) -> bool {
    let Some(id) = app.main_tabs.active_chat else { return false };
    let key = tabs::work_resource_tab_id(id);
    let Some(tab) = app.navigation_tabs.open_tabs.iter_mut().find(|tab| tab.id == key) else {
        return false;
    };
    tab.project_path = Some(path.to_owned());
    if let Some(resource) = find_mut(app, id) {
        resource.project = Some(path.to_owned());
    }
    super::mark_changed(app, id);
    true
}

pub(crate) fn swap_runtime(app: &mut App, id: u64) {
    let Some(tab) = app.resource_tabs.tabs.iter_mut().find(|tab| tab.id == id) else { return };
    let Kind::Chat(state) = &mut tab.kind else { return };
    let runtimes = &mut app.session_state.session_runtime_states;
    if let (Some(current), Some(saved)) =
        (runtimes.get_mut(EMPTY_SESSION_ID), state.draft.as_deref_mut())
    {
        std::mem::swap(current, saved);
    } else if let Some(saved) = state.draft.take() {
        runtimes.insert(EMPTY_SESSION_ID.to_owned(), *saved);
    } else {
        state.draft = runtimes.remove(EMPTY_SESSION_ID).map(Box::new);
    }
}

fn swap_draft(app: &mut App, id: u64) {
    swap_runtime(app, id);
    // Only the starter selection belongs to the draft. Never move an open
    // menu, a search query or a keyboard target to the newly selected pane.
    let mut popovers = std::mem::take(&mut app.session_state.input_popovers);
    if let Some(super::Tab { kind: Kind::Chat(state), .. }) = find_mut(app, id) {
        std::mem::swap(&mut state.scene, &mut popovers.scene);
        std::mem::swap(&mut state.category, &mut popovers.category);
    }
    app.session_state.input_popovers.scene = popovers.scene;
    app.session_state.input_popovers.category = popovers.category;
    app.popover_visibility = Default::default();
    app.model_popover_hover = None;
    app.session_state.input_context_menu.close();
    app.navigation_sidebar.work_space_picker_open = false;
    app.navigation_sidebar.work_space_picker_query.clear();
    app.input_suggestions.clear_files();
    app.input_suggestions.clear_slash();
    app.input_suggestions.file_ref_hovered_index = None;
    app.session_state.files = app
        .session_state
        .session_runtime_states
        .get_mut(EMPTY_SESSION_ID)
        .and_then(|runtime| runtime.parked_input_files.take())
        .unwrap_or_default();
    app.close_session_transient_ui();
    app.session_state.agent_stream_id = app.session_state.agent_stream_id.wrapping_add(1);
    project::reset_draft_view(app);
    app.session_state.input_text = app.session_state.input_editor.text();
}

pub(crate) fn leave_if_hidden(app: &mut App) {
    if app.main_tabs.active_chat.is_some() && app.main_tabs.active_chat != active_promoted(app) {
        leave(app);
    }
}

pub(crate) fn leave(app: &mut App) {
    let Some(id) = app.main_tabs.active_chat.take() else { return };
    let session = app.session_state.active_session_id.clone();
    if let Some(super::Tab { kind: Kind::Chat(state), .. }) = find_mut(app, id) {
        if !state.resolving || session.is_some() {
            state.session = session;
        }
        state.resolving = false;
    }
    app.stash_active_session_view();
    swap_draft(app, id);
    if app.workspace_state.new_session_picker_project.is_some() {
        let _ = project::update(app, ProjectMessage::ProjectCreateSessionPickerClose);
    }
}

pub(crate) fn activate(app: &mut App) -> Task<Message> {
    let Some(id) = active_promoted(app) else { return Task::none() };
    if app.main_tabs.active_chat == Some(id) {
        return Task::none();
    }
    let Some(super::Tab { kind: Kind::Chat(state), project: Some(path), .. }) = find(app, id)
    else {
        return Task::none();
    };
    let path = path.clone();
    let session = state.session.clone();
    let has_draft = session.is_none() && state.draft.as_ref().is_some_and(|r| r.draft.is_some());
    if let Some(previous) = app.session_state.active_session_id.clone() {
        app.session_state.parked_project_tab_sessions.insert(path.clone(), previous);
    }
    app.stash_active_session_view();
    app.main_tabs.active_chat = Some(id);
    swap_draft(app, id);
    let open = if let Some(task) = session.and_then(|session| reopen(app, &path, session, Some(id)))
    {
        if app.navigation_tabs.active_group().is_none()
            || app.session_state.active_session_id.is_none()
        {
            return task;
        }
        task
    } else if has_draft {
        Task::none()
    } else {
        project::update(app, ProjectMessage::ProjectCreateSession(path))
    };
    if app.workspace_state.new_session_picker_project.is_some() {
        open
    } else {
        Task::batch([
            open,
            iced::widget::operation::focus(app.session_state.input_editor_id.clone()),
        ])
    }
}

pub(crate) fn restore_project_chat(app: &mut App) -> Option<Task<Message>> {
    let path = app.navigation_tabs.project_path.clone()?;
    let session = app.session_state.parked_project_tab_sessions.get(&path)?.clone();
    reopen(app, &path, session, None)
}

fn reopen(app: &mut App, path: &str, session: String, chat: Option<u64>) -> Option<Task<Message>> {
    let info = app
        .session_state
        .sessions
        .iter()
        .chain(app.workspace_state.project_sessions.get(path).into_iter().flatten())
        .find(|info| info.id == session);
    if app.session_state.archived_session_ids.contains(&session)
        || info.is_some_and(|info| info.time.archived.is_some())
    {
        return None;
    }
    if info.is_none() && !app.session_state.session_runtime_states.contains_key(&session) {
        // A restart can restore the active chat before the session list arrives.
        // Project tabs use the regular session-list restore path instead.
        let id = chat?;
        if let Some(super::Tab { kind: Kind::Chat(state), .. }) = find_mut(app, id) {
            state.resolving = true;
        }
        return Some(project::update(
            app,
            ProjectMessage::OpenProjectSessionPressed(path.to_owned(), session),
        ));
    }
    let info = info.cloned();
    Some(project::open_project_session(app, path.to_owned(), session, info, None))
}

pub(super) fn title(app: &App, id: u64, state: &State) -> String {
    let session = if app.main_tabs.active_chat == Some(id) && !state.resolving {
        app.session_state.active_session_id.as_deref()
    } else {
        state.session.as_deref()
    };
    session.and_then(|id| app.session_display_title(id)).unwrap_or_else(|| {
        desktop_i18n::I18n::new(app.general_settings.desktop_locale).__("新建聊天").to_owned()
    })
}

pub(super) fn view<'a>(app: &'a App, id: u64, state: &'a State) -> Element<'a, Message> {
    if app.main_tabs.active_chat == Some(id) {
        return crate::app::views::project::chat_tab(app);
    }
    parked::view(app, find(app, id).and_then(|tab| tab.project.as_deref()), Some(state))
}
