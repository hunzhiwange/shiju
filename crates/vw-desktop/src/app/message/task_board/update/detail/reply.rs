use super::next_agent_scheduler_status_generation;
use crate::app::components::input_panel::model_settings_action;
use crate::app::message::TaskBoardMessage;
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
    // An unavailable session must leave the agent choices accessible.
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
        .filter(|item| {
            directory.execution.as_ref().is_some_and(|agent| agent.acp_backend.is_none())
                && (item.kind != HandoffKind::Skill
                    || profile.definition.skill_policy
                        != config_agent::DelegateCapabilityPolicy::Strict
                    || profile
                        .definition
                        .allowed_skills
                        .iter()
                        .any(|id| id.eq_ignore_ascii_case(&item.id)))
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
    let endpoint = client.endpoint();
    let project = gateway_project::GatewayProjectClient::new(client.transport().clone())
        .project_resolve(
            endpoint.tenant_scope(),
            &vw_api_project::ResolveProjectRequest {
                directory: path.to_owned(),
                create_if_missing: false,
            },
        )
        .await?;
    let scope = desktop_session::session_gateway::active_agent_scheduler_scope(
        endpoint.clone(),
        project.project.id,
    )?;
    gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_reply_target(&scope, task_id, Some(agent))
        .await
}

pub(super) fn update(app: &mut App, target: CommentTarget, action: Action) -> Task<Message> {
    use desktop_chat_input::input_panel::panel::AgentPickerAction;

    let state = &mut app.task_board.detail;
    if (state.posting_comment.as_ref() == Some(&target)
        && !matches!(action, Action::SessionLoaded { .. } | Action::Loaded { .. }))
        || !state.comment_target_exists(&target)
    {
        return Task::none();
    }
    let Some(draft) = state.comment_drafts.get(&target) else { return Task::none() };
    let agent = state.reply_agent(draft).map(str::to_owned);
    if matches!(
        action,
        Action::Model(models::Action::Open)
            | Action::OpenReferences
            | Action::OpenReferencePicker(_)
            | Action::AgentPicker(AgentPickerAction::Open)
    ) {
        state.close_reply_popups();
        state.comment_editor_menu = None;
    }
    let default_agent = state.data.as_ref().and_then(|data| data.reply_agent.as_deref());
    let Some(draft) = state.comment_drafts.get_mut(&target) else { return Task::none() };
    let reply = &mut draft.reply;
    let id = picker_id(&target);
    let search_id = || Id::from(format!("{id}-reference-search"));
    let results_id = || Id::from(format!("{id}-reference-results"));
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let can_pick_references = reply.can_pick_references(agent.as_deref());
    let kind = reply.reference_picker.and_then(ReferencePicker::kind);
    match action {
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
                return Task::none();
            }
            match result {
                Ok(directory) => {
                    reply.scope = Some(scope);
                    reply.directory = Some(directory);
                }
                Err(error) => {
                    reply.directory = None;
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
            let remembered_model = app
                .task_board
                .detail_reply_preferences
                .get(&scope)
                .and_then(|preferences| preferences.model_for(selected.as_deref().or(default_agent)));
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
            return Task::batch([save, load(app, target)]);
        }
        Action::Model(models::Action::Settings(settings)) if reply.model.open => {
            reply.close_popups();
            return crate::app::message::view::update(app, model_settings_action(settings));
        }
        Action::Model(action) if reply.request.is_none() && reply.loaded_agent == agent => {
            let scope = preferences_scope(&crate::app::config::gateway_client_endpoint());
            if reply.scope.as_ref() != Some(&scope) {
                return load(app, target);
            }
            if let Some(execution) =
                reply.directory.as_ref().and_then(|directory| directory.execution.as_ref())
            {
                if matches!(action, models::Action::Open | models::Action::Close) {
                    let mut popup = reply.model.clone();
                    let effect = popup.update(execution.model_context(), &id, action);
                    reply.model.open = popup.open;
                    return effect;
                }
                let previous = reply.options();
                let context = execution.model_context();
                let reset = matches!(action, models::Action::DefaultModel)
                    && execution.acp_backend.is_none();
                let choose_model =
                    matches!(action, models::Action::Model { .. } | models::Action::Source(_));
                let effect = reply.model.update(context, &id, action);
                if reply.options() != previous {
                    draft.comment_id = None;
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
                    return Task::batch([effect, app.remember_task_comment_model(Some(preference))]);
                }
                return effect;
            }
        }
        Action::InheritModel if reply.request.is_none() && reply.loaded_agent == agent => {
            let scope = preferences_scope(&crate::app::config::gateway_client_endpoint());
            if reply.scope.as_ref() != Some(&scope) {
                return load(app, target);
            }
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
