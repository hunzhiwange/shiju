use super::next_agent_scheduler_status_generation;
use crate::app::components::input_panel::model_settings_action;
use crate::app::message::{
    TaskBoardMessage, task_board::resolve_task_board_scheduler_scope_with_client,
};
use crate::app::views::workflow_manager::handoff_directory::{
    load_agent_directory, load_agent_profiles,
};
use crate::app::{App, Message};
use desktop_chat_input::input_panel::execution_model_picker as models;
use desktop_config::config_desktop::preferences_scope;
use desktop_i18n::I18n;
use desktop_task_board::creation::{AiAgent, AiDirectory};
use desktop_task_board::detail::reply::{
    Action, Directory, Reference, ReferenceKind, ReferencePicker, ReplyModelPreference, picker_id,
};
use desktop_task_board::detail::{CommentDelivery, CommentTarget, Event};
use desktop_workflow_ui::workflow_manager::{HandoffModelAgent, ReferenceKind as HandoffKind};
use iced::Task;
use iced::widget::{Id, operation, scrollable};
use vw_api_agent_scheduler::TASK_REPLY_PROFILE_PREFIX;
use vw_gateway_client::GatewayClient;

pub(super) fn ensure_directory(app: &mut App, target: CommentTarget) -> Task<Message> {
    let state = &app.task_board.detail;
    let Some(draft) = state.comment_drafts.get(&target) else { return Task::none() };
    let agent = state.reply_agent(draft).map(str::to_owned);
    if draft.reply.request.is_none()
        && (draft.reply.directory.is_none() || draft.reply.loaded_agent != agent)
    {
        return load(app, target);
    }
    Task::none()
}

pub(super) fn refresh_selected_sessions(app: &mut App) -> Task<Message> {
    let targets = app.task_board.detail.comment_drafts.keys().cloned().collect::<Vec<_>>();
    Task::batch(targets.into_iter().map(|target| refresh_selected_session(app, target)))
}

pub(super) fn refresh_selected_session(app: &mut App, target: CommentTarget) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let Some(draft) = state.comment_drafts.get_mut(&target) else { return Task::none() };
    let reply = &mut draft.reply;
    let Some(agent) =
        reply.agent.clone().filter(|_| !reply.loading_session() && reply.directory.is_some())
    else {
        return Task::none();
    };
    let generation = next_agent_scheduler_status_generation();
    let endpoint = crate::app::config::gateway_client_endpoint();
    let scope = preferences_scope(&endpoint);
    if reply.scope.as_ref() != Some(&scope) {
        return load(app, target);
    }
    reply.session_request = Some(generation);
    let (path, task_id) = (state.project.clone(), state.task_id.clone());
    Task::perform(
        async move { get_session(&GatewayClient::new(endpoint)?, &path, &task_id, &agent).await },
        move |result| {
            TaskBoardMessage::Detail(Event::ReplyOptions(
                target.clone(),
                Action::SessionLoaded { generation, scope: scope.clone(), result },
            ))
            .into()
        },
    )
}

fn load(app: &mut App, target: CommentTarget) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let Some(draft) = state.comment_drafts.get(&target) else { return Task::none() };
    let agent = state.reply_agent(draft).map(str::to_owned);
    let explicit = draft.reply.agent.is_some();
    let Some(draft) = state.comment_drafts.get_mut(&target) else { return Task::none() };
    let generation = next_agent_scheduler_status_generation();
    let endpoint = crate::app::config::gateway_client_endpoint();
    let scope = preferences_scope(&endpoint);
    draft.reply.close_popups();
    draft.reply.request = Some(generation);
    draft.reply.session_request = None;
    draft.reply.loaded_agent.clone_from(&agent);
    draft.reply.error = None;
    let (path, task_id) = (state.project.clone(), state.task_id.clone());
    Task::perform(
        async move {
            load_directory(GatewayClient::new(endpoint)?, path, task_id, agent, explicit).await
        },
        move |result| {
            TaskBoardMessage::Detail(Event::ReplyOptions(
                target.clone(),
                Action::Loaded { generation, scope: scope.clone(), result },
            ))
            .into()
        },
    )
}

async fn load_directory(
    client: GatewayClient,
    path: String,
    task_id: String,
    agent: Option<String>,
    explicit: bool,
) -> Result<Box<Directory>, String> {
    let profiles = load_agent_profiles(&client, Some(&path)).await?;
    let mut agents = profiles
        .iter()
        .filter(|profile| profile.definition.enabled)
        .map(|profile| AiAgent {
            id: profile.key.clone(),
            label: profile.definition.label.clone().unwrap_or_else(|| profile.key.clone()),
        })
        .collect::<Vec<_>>();
    agents.sort_by(|a, b| a.label.cmp(&b.label).then_with(|| a.id.cmp(&b.id)));
    let mut directory = Directory {
        agents,
        execution: None,
        references: Vec::new(),
        unavailable: Vec::new(),
        session: None,
    };
    let Some(agent) = agent else { return Ok(Box::new(directory)) };
    let id = agent
        .strip_prefix(TASK_REPLY_PROFILE_PREFIX)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("acp-{agent}"));
    let Some(profile) =
        profiles.iter().find(|profile| profile.key == id && profile.definition.enabled)
    else {
        return Ok(Box::new(directory));
    };
    let session = async {
        if !explicit {
            return Ok(None);
        }
        get_session(&client, &path, &task_id, &agent).await.map(Some)
    };
    let (execution, session) =
        tokio::join!(load_agent_directory(&client, Some(&path), profile), session);
    directory.session = session.ok().flatten();
    let (default_model, acp_backend, acp_sources) = match execution.agent {
        HandoffModelAgent::Native { default_model } => (default_model, None, None),
        HandoffModelAgent::Acp { backend, sources } => (None, Some(backend), sources),
    };
    directory.execution = Some(AiDirectory {
        agents: Vec::new(),
        selected: AiAgent {
            id: id.clone(),
            label: profile.definition.label.clone().unwrap_or_else(|| id.clone()),
        },
        default_model,
        acp_backend,
        acp_sources,
        models: execution.models,
    });
    fn kind(value: HandoffKind) -> ReferenceKind {
        match value {
            HandoffKind::Tool => ReferenceKind::Tool,
            HandoffKind::Skill => ReferenceKind::Skill,
            HandoffKind::Mcp => ReferenceKind::Mcp,
        }
    }
    directory.references = execution
        .references
        .into_iter()
        .filter(|_| {
            directory.execution.as_ref().is_some_and(|agent| agent.acp_backend.is_none())
        })
        .map(|item| Reference {
            id: item.id,
            label: item.label,
            description: item.description,
            kind: kind(item.kind),
        })
        .collect();
    directory.unavailable = execution.unavailable.into_iter().map(kind).collect();
    Ok(Box::new(directory))
}

async fn get_session(
    client: &GatewayClient,
    path: &str,
    task_id: &str,
    agent: &str,
) -> Result<vw_api_agent_scheduler::AgentSchedulerTaskReplyTarget, String> {
    let scope = resolve_task_board_scheduler_scope_with_client(client, path).await?;
    gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_reply_target(&scope, task_id, Some(agent))
        .await
}

pub(super) fn native_scope(app: &App, target: &CommentTarget) -> Option<models::NativeScope> {
    let state = &app.task_board.detail;
    let draft = state.comment_drafts.get(target)?;
    let reply = &draft.reply;
    let agent = state.reply_agent(draft)?;
    if reply.loaded_agent.as_deref() != Some(agent) {
        return None;
    }
    let execution = reply.directory.as_ref()?.execution.as_ref()?;
    let backend = execution.acp_backend.as_ref()?;
    if !reply.supports_native() {
        return None;
    }
    if let Some(session) = &reply.session_id {
        if &state.resumable_turn(target, agent, backend)?.session_id != session {
            return None;
        }
    }
    let mut scope = models::NativeScope::draft(
        &crate::app::config::gateway_client_endpoint(),
        app.main_window_id,
        state.task_id.clone(),
        None,
        Some(state.project.clone()),
        execution.selected.id.clone(),
        backend.clone(),
    );
    scope.step = Some(picker_id(target));
    scope.account_generation = app.session_state.gateway_user_generation;
    scope.session.clone_from(&reply.session_id);
    Some(scope)
}

fn dispatch_native(app: &mut App, target: CommentTarget) -> Task<Message> {
    let Some(scope) = native_scope(app, &target) else { return Task::none() };
    let Some(draft) = app.task_board.detail.comment_drafts.get_mut(&target) else {
        return Task::none();
    };
    let reply = &mut draft.reply;
    reply.native_scope = Some(scope.clone());
    reply.model.native_task(scope, crate::app::gateway_client()).map(move |response| {
        TaskBoardMessage::Detail(Event::ReplyOptions(
            target.clone(),
            Action::NativeLoaded(Box::new(response)),
        ))
        .into()
    })
}

pub(super) fn update(app: &mut App, target: CommentTarget, action: Action) -> Task<Message> {
    use desktop_chat_input::input_panel::panel::AgentPickerAction;

    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpSessionModelSelection};
    let current = native_scope(app, &target);
    let state = &mut app.task_board.detail;
    if (state.posting_comment.as_ref() == Some(&target)
        && !matches!(action, Action::SessionLoaded { .. } | Action::Loaded { .. }))
        || !state.comment_target_exists(&target)
    {
        return Task::none();
    }
    let Some(draft) = state.comment_drafts.get(&target) else { return Task::none() };
    let action = match action {
        Action::AgentPicker(AgentPickerAction::Open)
            if draft.reply.directory.as_ref().is_some_and(|dir| dir.execution.is_some()) =>
        {
            Action::Model(models::Action::Open)
        }
        action => action,
    };
    let comment_only = state.is_comment_only(draft);
    let editable = state.session_editable(draft);
    let live = draft.reply.session_id.is_some();
    if live
        && !matches!(
            &action,
            Action::NewSession
                | Action::Loaded { .. }
                | Action::SessionLoaded { .. }
                | Action::Load
                | Action::NativeLoaded(_)
                | Action::Model(
                    models::Action::Open
                        | models::Action::Close
                        | models::Action::Search(_)
                        | models::Action::Native(_)
                )
        )
    {
        return Task::none();
    }
    if live && !editable && matches!(action, Action::Model(models::Action::Native(_))) {
        return Task::none();
    }
    let agent = state.reply_agent(draft).map(str::to_owned);
    if (!comment_only
        && matches!(
            action,
            Action::Model(models::Action::Open)
                | Action::OpenReferences
                | Action::OpenReferencePicker(_)
        ))
        || matches!(action, Action::AgentPicker(AgentPickerAction::Open))
    {
        state.close_reply_popups();
        state.comment_editor_menu = None;
    }
    let resume = if let Action::Resume(session) = &action {
        current.as_ref().and_then(|scope| {
            let turn = state.resumable_turn(&target, agent.as_deref()?, &scope.backend)?;
            (turn.session_id == *session)
                .then(|| turn.execution.as_ref()?.acp_native_selection.clone())
        })
    } else {
        None
    };
    let default_agent = state.data.as_ref().and_then(|data| data.reply_agent.as_deref());
    let Some(draft) = state.comment_drafts.get_mut(&target) else { return Task::none() };
    let reply = &mut draft.reply;
    let id = picker_id(&target);
    let search_id = || Id::from(format!("{id}-reference-search"));
    let results_id = || Id::from(format!("{id}-reference-results"));
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let can_pick_references = !comment_only && reply.can_pick_references(agent.as_deref());
    let kind = reply.reference_picker.and_then(ReferencePicker::kind);
    match action {
        Action::NativeLoaded(response) => {
            if reply.native_scope.as_ref() == Some(&response.scope) && current != reply.native_scope
            {
                reply.model.restore_native(None);
                reply.model.invalidate_native();
                reply.native_scope = None;
                reply.close_popups();
            } else if let Some(current) = current.as_ref()
                && reply.native_scope.as_ref() == Some(current)
            {
                reply.model.finish_native(current, *response);
            }
        }
        Action::Resume(session)
            if !comment_only
                && editable
                && reply.request.is_none()
                && !reply.model.native_pending()
                && reply.scope.as_ref()
                    == Some(&preferences_scope(&crate::app::config::gateway_client_endpoint())) =>
        {
            let Some(selection) = resume else { return Task::none() };
            reply.close_popups();
            reply.session_id = Some(session);
            reply.session_edited = false;
            reply.native_scope = None;
            reply.resources = Default::default();
            reply.model = models::Picker::new(
                Some(AcpSessionModelSelection {
                    source: AcpModelSource::CliLocal,
                    ..Default::default()
                }),
                None,
            );
            reply.model.restore_native(selection);
            draft.comment_id = None;
            draft.delivery = CommentDelivery::Agent;
            return update(app, target, Action::Model(models::Action::Open));
        }
        Action::NewSession if live && !reply.model.native_pending() => {
            reply.session_id = None;
            reply.session_edited = false;
            reply.native_scope = None;
            reply.model = Default::default();
            draft.comment_id = None;
        }
        Action::SessionLoaded { generation, scope, result }
            if reply.session_request == Some(generation) =>
        {
            reply.session_request = None;
            if reply.scope.as_ref() != Some(&scope)
                || scope != preferences_scope(&crate::app::config::gateway_client_endpoint())
                || reply.loaded_agent != agent
            {
                return Task::none();
            }
            if let Some(directory) = &mut reply.directory {
                directory.session = result.ok();
            }
        }
        Action::Loaded { generation, scope, result } if reply.request == Some(generation) => {
            reply.request = None;
            if scope != preferences_scope(&crate::app::config::gateway_client_endpoint())
                || reply.loaded_agent != agent
            {
                reply.directory = None;
                reply.close_popups();
                return Task::none();
            }
            match result {
                Ok(directory) => {
                    reply.scope = Some(scope);
                    let reopen = reply.model.open && directory.execution.is_some();
                    reply.model.open = false;
                    reply.directory = Some(directory);
                    if reopen {
                        return update(app, target, Action::Model(models::Action::Open));
                    }
                }
                Err(error) => {
                    reply.directory = None;
                    reply.close_popups();
                    reply.error = Some(error);
                }
            }
        }
        Action::Load => return load(app, target),
        Action::AgentPicker(action) if reply.request.is_none() => {
            if matches!(action, AgentPickerAction::Close) {
                reply.agent_picker.open = false;
                return operation::focus(target.editor_id());
            }
            return reply.agent_picker.update(&id, action);
        }
        Action::PickAgent(pick) if reply.request.is_none() => {
            let keep_open = reply.model.open || reply.agent_picker.open;
            reply.agent_picker.open = false;
            let scope = preferences_scope(&crate::app::config::gateway_client_endpoint());
            if reply.scope.as_ref() != Some(&scope) {
                return load(app, target);
            }
            let selected = pick.as_ref().map(|id| format!("{TASK_REPLY_PROFILE_PREFIX}{id}"));
            if pick.as_ref().is_some_and(|id| {
                !reply.directory.as_ref().is_some_and(|d| d.agents.iter().any(|a| &a.id == id))
            }) {
                return Task::none();
            }
            if selected == reply.agent {
                return app.remember_task_comment_agent(selected);
            }
            let remembered_model =
                app.task_board.detail_reply_preferences.get(&scope).and_then(|preferences| {
                    preferences.model_for(selected.as_deref().or(default_agent))
                });
            reply.native_scope = None;
            reply.agent.clone_from(&selected);
            reply.model = models::Picker::new(remembered_model, None);
            reply.resources = Default::default();
            reply.close_popups();
            reply.directory = None;
            draft.comment_id = None;
            if draft.delivery != CommentDelivery::CommentOnly {
                draft.delivery = if reply.agent.is_some() {
                    CommentDelivery::Agent
                } else {
                    CommentDelivery::Automatic
                };
            }
            let save = app.remember_task_comment_agent(selected);
            let task = load(app, target.clone());
            if let Some(draft) = app.task_board.detail.comment_drafts.get_mut(&target) {
                draft.reply.model.open = keep_open;
            }
            return Task::batch([save, task]);
        }
        Action::Model(models::Action::Close) if comment_only || reply.request.is_some() => {
            reply.model.dismiss();
        }
        Action::Model(models::Action::Settings(settings)) if !comment_only && reply.model.open => {
            reply.close_popups();
            return crate::app::message::view::update(app, model_settings_action(settings));
        }
        Action::Model(action)
            if !comment_only && reply.request.is_none() && reply.loaded_agent == agent =>
        {
            let scope = preferences_scope(&crate::app::config::gateway_client_endpoint());
            if reply.scope.as_ref() != Some(&scope) {
                return load(app, target);
            }
            if action == models::Action::Open {
                reply.agent_picker.query.clear();
            }
            if reply.model.native_pending() && matches!(action, models::Action::Native(_)) {
                return Task::none();
            }
            if let Some(execution) =
                reply.directory.as_ref().and_then(|directory| directory.execution.as_ref())
            {
                if matches!(action, models::Action::Native(_)) && !reply.model.open {
                    return Task::none();
                }
                if matches!(action, models::Action::Open | models::Action::Close)
                    && reply.options().acp_model_source != Some(AcpModelSource::CliLocal)
                {
                    let mut popup = reply.model.clone();
                    let effect = popup.update(execution.model_context(), &id, action);
                    reply.model.open = popup.open;
                    return effect;
                }
                if reply.native_scope.is_some() && current != reply.native_scope {
                    reply.model.restore_native(None);
                    reply.model.invalidate_native();
                    reply.native_scope = None;
                    reply.close_popups();
                    return Task::none();
                }
                if live && current.is_none() {
                    return Task::none();
                }
                if matches!(action, models::Action::Open) && live && !reply.model.native_pending() {
                    reply.model.cancel_native();
                }
                let write = matches!(
                    action,
                    models::Action::Native(
                        models::NativeAction::Select(_) | models::NativeAction::Reset
                    )
                );
                let previous = reply.options();
                let context = execution.model_context();
                let reset = matches!(action, models::Action::DefaultModel)
                    && execution.acp_backend.is_none();
                let choose_model =
                    matches!(action, models::Action::Model { .. } | models::Action::Source(_));
                let effect = reply.model.update(context, &id, action);
                if reply.options() != previous || write {
                    draft.comment_id = None;
                }
                if live && write && reply.model.native_pending() {
                    reply.session_edited = true;
                }
                if reply.model.native_pending() {
                    return Task::batch([effect, dispatch_native(app, target)]);
                }
                if reply.options().acp_model_source != Some(AcpModelSource::CliLocal) {
                    reply.native_scope = None;
                } else if choose_model {
                    return effect;
                }
                if reset {
                    return Task::batch([effect, app.remember_task_comment_model(None)]);
                }
                if choose_model
                    && reply.model.can_submit(context)
                    && let Some(selection) = reply.model.model.clone()
                    && let Some(agent) = agent
                {
                    let preference = ReplyModelPreference { agent, selection };
                    return Task::batch([
                        effect,
                        app.remember_task_comment_model(Some(preference)),
                    ]);
                }
                return effect;
            }
        }
        Action::InheritModel
            if !comment_only && reply.request.is_none() && reply.loaded_agent == agent =>
        {
            let scope = preferences_scope(&crate::app::config::gateway_client_endpoint());
            if reply.scope.as_ref() != Some(&scope) {
                return load(app, target);
            }
            reply.native_scope = None;
            reply.model = Default::default();
            draft.comment_id = None;
            return app.remember_task_comment_model(None);
        }
        Action::OpenReferences | Action::OpenReferencePicker(_) if can_pick_references => {
            reply.reference_picker = Some(match action {
                Action::OpenReferencePicker(kind) => ReferencePicker::Direct(kind),
                _ => ReferencePicker::Categories(None),
            });
            reply.query.clear();
            reply.selected = 0;
            if matches!(action, Action::OpenReferencePicker(_)) {
                return operation::focus(search_id());
            }
        }
        Action::CloseReferences => {
            reply.reference_picker = None;
            return operation::focus(target.editor_id());
        }
        Action::ReferenceKind(category)
            if can_pick_references
                && matches!(reply.reference_picker, Some(ReferencePicker::Categories(_))) =>
        {
            if kind == Some(category) {
                return Task::none();
            }
            reply.reference_picker = Some(ReferencePicker::Categories(Some(category)));
            reply.query.clear();
            reply.selected = 0;
            return operation::focus(search_id());
        }
        Action::CloseReferenceKind
            if matches!(reply.reference_picker, Some(ReferencePicker::Categories(Some(_)))) =>
        {
            reply.reference_picker = Some(ReferencePicker::Categories(None));
            reply.selected = 0;
        }
        Action::Search(query) if kind.is_some() => {
            reply.query = query;
            reply.selected = 0;
            return operation::snap_to(results_id(), scrollable::RelativeOffset::START);
        }
        Action::Navigate(down) if reply.reference_picker.is_some() => {
            let Some(kind) = kind else {
                reply.selected = if down {
                    (reply.selected + 1) % ReferenceKind::ALL.len()
                } else {
                    (reply.selected + ReferenceKind::ALL.len() - 1) % ReferenceKind::ALL.len()
                };
                return Task::none();
            };
            let last = reply.visible_references(i18n, kind).len().saturating_sub(1);
            reply.selected = if down {
                (reply.selected + 1).min(last)
            } else {
                reply.selected.saturating_sub(1)
            };
            return operation::snap_to(
                results_id(),
                scrollable::RelativeOffset {
                    x: Some(0.0),
                    y: Some(reply.selected as f32 / last.max(1) as f32),
                },
            );
        }
        Action::ToggleReference(_) | Action::SelectCurrent if can_pick_references => {
            let Some(kind) = kind else { return Task::none() };
            let visible = reply.visible_references(i18n, kind);
            let item = match &action {
                Action::ToggleReference(id) => visible.iter().find(|(item, _)| &item.id == id),
                _ => visible.get(reply.selected),
            };
            if let Some((item, _)) = item {
                let id = item.id.clone();
                let ids = kind.ids_mut(&mut reply.resources).get_or_insert_with(Vec::new);
                if let Some(index) = ids.iter().position(|selected| selected == &id) {
                    ids.remove(index);
                } else {
                    ids.push(id);
                }
                draft.comment_id = None;
            }
        }
        Action::InheritReferences if can_pick_references => {
            if let Some(kind) = kind {
                *kind.ids_mut(&mut reply.resources) = None;
                draft.comment_id = None;
            }
        }
        Action::ClearReferences => {
            for kind in ReferenceKind::ALL {
                if kind.ids_mut(&mut reply.resources).take().is_some() {
                    draft.comment_id = None;
                }
            }
        }
        _ => {}
    }
    Task::none()
}
