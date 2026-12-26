use super::{
    AgentLaunch, Dialog, Message, SessionKey, Tab, Workbench, WorkbenchTaskMode,
    launch_models::{Action as Input, Agent, Catalog, Context, NativeAction, Picker},
    update::{self, Action, response},
};
use desktop_session::message::chat::native::{NativeReply, NativeScope};
use iced::{Task, window};
use vw_api_acp_model::{
    acp_model_source::{AcpModelSource, AcpModelSourceCapability, AcpSessionModelSelection},
    native_options::{
        AcpNativeError, AcpNativeResponse, AcpNativeSelection, AcpNativeSessionUpdate,
    },
};

pub(super) fn picker(selection: Option<AcpNativeSelection>) -> Picker {
    let mut picker = Picker::new(
        Some(AcpSessionModelSelection {
            source: AcpModelSource::CliLocal,
            provider_id: None,
            model: None,
        }),
        None,
    );
    picker.restore_native(selection);
    picker
}

pub(super) fn context(backend: &str) -> Context<'_> {
    const SOURCES: &[AcpModelSourceCapability] =
        &[AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal }];
    Context { agent: Agent::Acp { backend, sources: Some(SOURCES) }, catalog: Catalog::Ready(&[]) }
}

fn binding(state: &Workbench, dialog: &AgentLaunch) -> Option<(String, String, String)> {
    let profile = update::agent_launch_profile(state, &dialog.target)?;
    if !profile.supports(AcpModelSource::CliLocal) || dialog.is_employee() {
        return None;
    }
    let project = state.projects.get(&dialog.project)?;
    let directory = if let Some(key) = &dialog.replace_session {
        &project.tabs.get(&key.session)?.session.directory
    } else if dialog.direction.is_some() {
        &project.tab_for_view(project.panes.grid.get(dialog.pane)?.active_id?)?.session.directory
    } else {
        &project.directory
    };
    Some((profile.key.clone(), profile.matching_backend(None)?.into(), directory.clone()))
}

pub(super) fn preference_key(state: &Workbench, dialog: &AgentLaunch) -> Option<String> {
    serde_json::to_string(&(&dialog.project, binding(state, dialog)?)).ok()
}

fn draft_scope(state: &Workbench, id: window::Id) -> Option<NativeScope> {
    let Dialog::LaunchAgent(dialog) = state.dialog.as_ref()? else { return None };
    if dialog.mode != WorkbenchTaskMode::NATIVE_ACP || !dialog.is_current(state) {
        return None;
    }
    let (agent, backend, directory) = binding(state, dialog)?;
    let mut scope = NativeScope::draft(
        &state.scope.as_ref()?.0,
        Some(id),
        format!("workbench-{}", dialog.epoch),
        Some(dialog.project.clone()),
        Some(directory),
        agent,
        backend,
    );
    scope.account_generation = state.scope_generation;
    Some(scope)
}

// A saved selection is intent only. Re-preview it before enabling confirmation.
pub(super) fn prepare(state: &mut Workbench, id: window::Id) -> Task<Message> {
    let Some(Dialog::LaunchAgent(dialog)) = &state.dialog else { return Task::none() };
    if dialog.mode != WorkbenchTaskMode::NATIVE_ACP {
        return Task::none();
    }
    let Some(key) = preference_key(state, dialog) else { return Task::none() };
    if dialog.native_key.as_ref() == Some(&key) {
        return Task::none();
    }
    let saved = if let Some(replace) = &dialog.replace_session {
        state.projects[&replace.project].tabs[&replace.session].session.acp_native_selection.clone()
    } else if dialog.direction.is_some() {
        let project = &state.projects[&dialog.project];
        project
            .panes
            .grid
            .get(dialog.pane)
            .and_then(|pane| pane.active_id)
            .and_then(|id| project.tab_for_view(id))
            .filter(|tab| tab.session.target == dialog.target)
            .and_then(|tab| tab.session.acp_native_selection.clone())
    } else {
        state
            .launch_preferences
            .get(&state.preference_scope())
            .and_then(|prefs| prefs.native.get(&key))
            .cloned()
    };
    let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog else { return Task::none() };
    dialog.native_key = Some(key);
    dialog.native_picker = picker(saved);
    if dialog.native_picker.acp_native_selection().is_some() {
        return launch(state, id, Input::Native(NativeAction::Load));
    }
    Task::none()
}

pub(super) fn launch(state: &mut Workbench, id: window::Id, action: Input) -> Task<Message> {
    let Some(scope) = draft_scope(state, id) else { return Task::none() };
    let Some(client) = update::client(state) else { return Task::none() };
    let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog else { return Task::none() };
    let picker = &mut dialog.native_picker;
    // A renamed profile may now point at another backend. Never silently
    // turn its saved explicit choice into a default launch.
    if picker.acp_native_selection().is_some_and(|s| s.backend != scope.backend) {
        match action {
            Input::Open => picker.open = true,
            Input::Close => picker.open = false,
            Input::Native(NativeAction::Reset) if picker.open => {
                *picker = self::picker(None);
                return launch(state, id, Input::Open);
            }
            _ => {}
        }
        picker.invalidate_native();
        return Task::none();
    }
    if !matches!(action, Input::Open | Input::Close | Input::Search(_) | Input::Native(_))
        || !(picker.open || matches!(action, Input::Open | Input::Native(NativeAction::Load)))
    {
        return Task::none();
    }
    let ui = picker.update(context(&scope.backend), AgentLaunch::MODEL_PICKER_ID, action);
    let generation = state.scope_generation;
    let load = picker
        .native_task(scope, Ok(client))
        .map(move |reply| response(id, generation, Action::LaunchNativeLoaded(reply)));
    Task::batch([ui, load])
}

pub(super) fn loaded(state: &mut Workbench, id: window::Id, reply: NativeReply) {
    if let Some(scope) = draft_scope(state, id)
        && let Some(Dialog::LaunchAgent(dialog)) = &mut state.dialog
    {
        dialog.native_picker.finish_native(&scope, reply);
    }
}

pub(super) fn backend<'a>(state: &'a Workbench, tab: &Tab) -> Option<&'a str> {
    if state.selected.as_ref() != Some(&tab.session.project_id)
        || tab.session.acp_model_source != Some(AcpModelSource::CliLocal)
        || update::employee_target(&tab.session.target)
        || !matches!(
            tab.session.target,
            vw_api_types::cli_workbench::CliWorkbenchTarget::Acp { .. }
        )
    {
        return None;
    }
    let agent = update::agent_launch_profile(state, &tab.session.target)?;
    if !agent.supports(AcpModelSource::CliLocal) {
        return None;
    }
    agent.matching_backend(None)
}

pub(super) fn control_id(tab: &Tab) -> String {
    format!("workbench-native-{}", tab.view_id)
}

pub(super) fn refresh_visible(
    state: &mut Workbench,
    id: window::Id,
    groups: &[u64],
) -> Task<Message> {
    let Some((project_id, project)) = state.selected_project() else { return Task::none() };
    let keys: Vec<_> = project
        .visible_tabs(groups)
        .into_iter()
        .filter_map(|(view, _, _)| {
            let tab = project.tab_for_view(view)?;
            (backend(state, tab).is_some()
                && tab.can_send()
                && tab.native_picker.native_catalog().is_none()
                && tab.native_picker.native_error().is_none())
            .then(|| SessionKey { project: project_id.to_owned(), session: tab.session.id.clone() })
        })
        .collect();
    Task::batch(
        keys.into_iter().map(|key| session(state, id, key, Input::Native(NativeAction::Load))),
    )
}

pub(super) fn session(
    state: &mut Workbench,
    id: window::Id,
    key: SessionKey,
    action: Input,
) -> Task<Message> {
    if state.dialog.is_some() {
        return Task::none();
    }
    let Some(client) = update::client(state) else { return Task::none() };
    let Some(project) = state.projects.get(&key.project).filter(|p| !p.disconnected) else {
        return Task::none();
    };
    let Some(tab) = project.tabs.get(&key.session) else { return Task::none() };
    if !project.panes.is_visible_tab(tab.view_id)
        && !matches!(action, Input::Native(NativeAction::Load))
    {
        return Task::none();
    }
    let Some(backend) = backend(state, tab).map(str::to_owned) else { return Task::none() };
    if !matches!(action, Input::Open | Input::Close | Input::Search(_) | Input::Native(_))
        || (!tab.native_picker.open
            && !matches!(action, Input::Open | Input::Native(NativeAction::Load)))
        || (!matches!(action, Input::Close | Input::Search(_))
            && (!tab.can_edit_reply() || !tab.can_send()))
    {
        return Task::none();
    }
    let generation = state.scope_generation;
    let Some(tab) = state.tab_mut(&key) else { return Task::none() };
    let control = control_id(tab);
    let picker = &mut tab.native_picker;
    if action == Input::Open {
        picker.restore_native(tab.session.acp_native_selection.clone());
    }
    let ui = picker.update(context(&backend), &control, action);
    let Some(request) = picker.take_native_request() else { return ui };
    let update = match request.action {
        NativeAction::Reset => Some(AcpNativeSessionUpdate::Clear),
        NativeAction::Select(_) => request
            .acp_native_selection
            .map(|acp_native_selection| AcpNativeSessionUpdate::Set { acp_native_selection }),
        NativeAction::Load | NativeAction::Retry => None,
    };
    let write = update.is_some();
    let task = Task::perform(
        async move {
            let result = client
                .cli_workbench_native_options(&key.project, &key.session, update.as_ref())
                .await
                .unwrap_or(AcpNativeResponse::Failed(AcpNativeError::Rejected));
            response(
                id,
                generation,
                Action::SessionNativeLoaded(key, request.generation, write, result),
            )
        },
        std::convert::identity,
    );
    Task::batch([ui, task])
}

pub(super) fn session_loaded(
    state: &mut Workbench,
    key: SessionKey,
    generation: u64,
    write: bool,
    result: AcpNativeResponse,
) {
    let Some(tab) = state.tab_mut(&key) else { return };
    let picker = &mut tab.native_picker;
    if !picker.apply_native_response(generation, result) {
        return;
    }
    if write && picker.native_error().is_none() {
        tab.session.acp_native_selection = picker.acp_native_selection().cloned();
        if let Some(record) = &mut tab.recovery {
            record.acp_native_selection.clone_from(&tab.session.acp_native_selection);
        }
        // Ignore older list snapshots captured before the gateway committed.
        state.epoch += 1;
        state.checkpoint_layout();
    }
}
