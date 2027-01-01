pub(crate) mod handoff_directory;
#[cfg(test)]
mod tests;
use crate::app::components::input_panel::composer_appearance;
use crate::app::{App, Message, Screen};
use crate::app::components::system_settings::task_settings::project_path;
use crate::app::message::task_board::{
    TaskBoardMessage, next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope,
};
use crate::app::state::ToastKind;
use desktop_task_model::workflow::TaskPoolWorkflowSnapshotDto;
use desktop_workflow_ui::workflow_manager as domain;
pub use domain::{WorkflowManagerMessage, WorkflowManagerState, WorkflowManagerTab, WorkflowDraftStatus, WorkflowManagerFeedback, LifecycleWorkflowListResult, ProjectWorkflowDrawerEvent, update};
use iced::{Element, Task};
use vw_api_agent_scheduler::{AgentSchedulerSelectWorkflowRequest, AgentSchedulerUpdateWorkflowHandoffRequest};
fn client() -> domain::ClientResult {
    Ok(gateway_task_lifecycle::GatewayTaskLifecycleClient::new(crate::app::config::gateway_client()?.transport().clone()))
}
fn map_message(message: domain::Message) -> Message {
    match message {
        domain::Message::WorkflowManager(message) => Message::WorkflowManager(Box::new(message)),
        domain::Message::CopyCode(text) => Message::CopyCode(text),
        domain::Message::AppendText(text) => crate::app::components::text_editor_context_menu::text_context_message(desktop_ui_controls::text_editor_context_menu::TextContextEffect::Append(text)),
        domain::Message::OpenUrl(url) => crate::app::components::text_editor_context_menu::text_context_message(desktop_ui_controls::text_editor_context_menu::TextContextEffect::OpenUrl(url)),
        domain::Message::None => Message::None,
    }
}
fn refresh_handoff_identities(app: &mut App) {
    let endpoint = crate::app::config::gateway_client_endpoint();
    let id = endpoint.user_id().as_ref();
    let label = if id == vw_api_transport::DEFAULT_USER_ID {
        desktop_i18n::I18n::new(app.general_settings.desktop_locale).__("本地用户")
    } else {
        id
    };
    let member = domain::HandoffIdentity {
        id: id.to_owned(),
        label: label.to_owned(),
        is_agent: false,
        presentation: Default::default(),
    };
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let identities = app.agents_settings.entries.iter().filter(|entry| entry.visible_in_ui() && entry.enabled)
        .map(|entry| domain::HandoffIdentity {
            id: entry.key.clone(),
            label: entry.label.clone(),
            is_agent: true,
            presentation: desktop_chat_tools::tool_selector::agent_presentation(
                i18n,
                entry,
                true,
                &app.acp_settings.installed,
                &app.acp_settings.icons,
            ),
        })
        .chain(std::iter::once(member))
        .collect();
    app.workflow_manager.set_handoff_identities(identities);
}

pub(crate) fn preload(app: &mut App) -> Task<Message> {
    if app.workflow_manager.begin_lifecycle_refresh() {
        domain::load_lifecycle_workflows_task(false, client()).map(map_message)
    } else {
        Task::none()
    }
}
pub fn view(app: &App) -> Element<'_, Message> {
    domain::view(
        &app.workflow_manager,
        desktop_i18n::I18n::new(app.general_settings.desktop_locale),
        &app.appearance.app_theme,
        project_path(app),
        app.clipboard_state.last_copied_code_hash,
        composer_appearance(app),
    ).map(map_message)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn view_at(app: &App, selected: WorkflowManagerTab) -> Element<'_, Message> {
    let content = domain::view_content_at(
        &app.workflow_manager,
        selected,
        desktop_i18n::I18n::new(app.general_settings.desktop_locale),
        &app.appearance.app_theme,
        project_path(app),
        &composer_appearance(app),
    ).map(map_message);
    if app.workflow_manager.active_tab() == selected {
        settings_overlay(app, content)
    } else {
        content
    }
}

pub(crate) fn settings_content(app: &App) -> Element<'_, Message> {
    domain::view_content(
        &app.workflow_manager,
        desktop_i18n::I18n::new(app.general_settings.desktop_locale),
        &app.appearance.app_theme,
        project_path(app),
        &composer_appearance(app),
    ).map(map_message)
}

pub(crate) fn settings_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    domain::with_dialog(
        &app.workflow_manager,
        desktop_i18n::I18n::new(app.general_settings.desktop_locale),
        app.clipboard_state.last_copied_code_hash,
        base,
        map_message,
        &composer_appearance(app),
    )
}

pub(crate) fn with_project_drawer<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    use desktop_ui_controls::system_settings_common::panels::settings_right_drawer_overlay;
    use iced::{Length, widget::container};

    let Some(path) = active_drawer_path(app) else { return base };
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let body = container(
        domain::project_drawer(&app.workflow_manager, i18n, path, &composer_appearance(app))
            .map(map_message),
    )
    .width(Length::Fill)
    .max_width(620)
    .into();
    let close = Message::WorkflowManager(Box::new(WorkflowManagerMessage::ProjectDrawer(
        ProjectWorkflowDrawerEvent::Close,
    )));
    let drawer = settings_right_drawer_overlay(base, Some((close, body)));
    settings_overlay(app, drawer)
}

pub(crate) fn active_drawer_path(app: &App) -> Option<&str> {
    app.workflow_manager.project_drawer_path().filter(|path| {
        !app.navigation_panels.show_system_settings
            && app.task_board_active()
            && app.task_board.work_project.is_some()
            && app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(*path)
    })
}

pub(crate) fn creation_handoff_path(app: &App) -> Option<&str> {
    let board = &app.task_board;
    board.create.project_path.as_deref().filter(|path| {
        board.task_board_create_modal_open && board.create.editing_handoff
            && !app.navigation_panels.show_system_settings
            && app.task_board_active()
            && app.workflow_manager.project_handoff_modal_path() == Some(*path)
    })
}

fn workflow_project_path(app: &App) -> Option<&str> {
    creation_handoff_path(app).or_else(|| active_drawer_path(app)).or_else(|| project_path(app))
}

fn workflow_preview_project_path(app: &App) -> Option<&str> {
    use crate::app::components::system_settings::task_settings;
    use desktop_settings_shell::SystemTab;

    let preview_visible = if app.navigation_panels.show_system_settings {
        task_settings::active_tab(app) == Some(SystemTab::TaskWorkflow)
    } else {
        crate::app::resource_tabs::apps::content_screen(app) == Screen::WorkflowManager
    };
    preview_visible.then(|| project_path(app)).flatten()
}

pub(crate) async fn load_project_workflow(path: &str) -> domain::ProjectWorkflowResult {
    let scope = resolve_task_board_scheduler_scope(path).await?;
    let client = crate::app::gateway_client()?;
    let response = gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_workflow(&scope).await?;
    if &response.project_id != scope.project_scope().project_id() {
        return Err("网关返回了其他项目的工作流".into());
    }
    Ok(response.workflow)
}

pub(crate) async fn select_project_workflow(
    path: &str,
    request: AgentSchedulerSelectWorkflowRequest,
) -> Result<TaskPoolWorkflowSnapshotDto, String> {
    let scope = resolve_task_board_scheduler_scope(path).await?;
    let client = crate::app::gateway_client()?;
    let response = gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_select_workflow(&scope, &request).await?;
    if &response.project_id != scope.project_scope().project_id() {
        return Err("网关返回了其他项目的工作流".into());
    }
    response.workflow
        .filter(|workflow| workflow.id == request.workflow_id && workflow.validate_for_schedule().is_ok())
        .ok_or_else(|| "网关未确认所选项目工作流".into())
}

fn load_project_workflow_task(app: &mut App) -> Task<Message> {
    let Some(path) = workflow_project_path(app).map(str::to_owned) else {
        return Task::none();
    };
    let Some(generation) = app.workflow_manager.begin_project_workflow_load(&path) else {
        return Task::none();
    };
    let request_path = path.clone();
    Task::perform(async move { load_project_workflow(&request_path).await }, move |result| {
        Message::WorkflowManager(Box::new(WorkflowManagerMessage::ProjectWorkflowLoaded {
            path: path.clone(), generation, result,
        }))
    })
}

fn confirms_handoff(
    snapshot: &TaskPoolWorkflowSnapshotDto,
    request: &AgentSchedulerUpdateWorkflowHandoffRequest,
) -> bool {
    request.expected_workflow.as_ref().is_none_or(|expected| expected.id == snapshot.id)
        && snapshot.handoff(&request.status_key) == Some(&request.handoff)
}

fn save_project_handoff(app: &mut App) -> Task<Message> {
    let path = creation_handoff_path(app).or_else(|| active_drawer_path(app)).or_else(|| {
        app.workflow_manager
            .project_handoff_modal_path()
            .filter(|path| workflow_preview_project_path(app) == Some(*path))
    });
    let Some(path) = path.map(str::to_owned) else {
        return Task::none();
    };
    let Some(edit) = app.workflow_manager.begin_project_handoff_edit(&path) else {
        return Task::none();
    };
    let request = AgentSchedulerUpdateWorkflowHandoffRequest {
        status_key: edit.status_key,
        handoff: edit.handoff,
        expected_workflow: edit.expected_workflow,
    };
    let request_path = path.clone();
    let generation = edit.generation;
    if creation_handoff_path(app).is_some() {
        app.task_board.create.handoff_save = Some(generation);
    }
    Task::perform(async move {
        let scope = resolve_task_board_scheduler_scope(&request_path).await?;
        let client = crate::app::gateway_client()?;
        let response = gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
            .agent_scheduler_update_workflow_handoff(&scope, &request).await?;
        if &response.project_id != scope.project_scope().project_id() {
            return Err("网关返回了其他项目的工作流".into());
        }
        let snapshot = response.workflow
            .filter(|workflow| confirms_handoff(workflow, &request))
            .ok_or_else(|| "网关未确认项目工作流交接设置".to_string())?;
        Ok(Some(snapshot))
    }, move |result| Message::WorkflowManager(Box::new(WorkflowManagerMessage::ProjectWorkflowApplied {
        path: path.clone(), generation, result,
    })))
}

fn native_task(app: &mut App, target: domain::HandoffTarget) -> Task<Message> {
    let Some((request, backend, picker)) = app.workflow_manager.handoff_native_picker(target)
    else { return Task::none() };
    if !picker.native_pending() { return Task::none() }
    let scope = request.native_scope(backend);
    picker.native_task(scope, crate::app::config::gateway_client()).map(move |reply| {
        Message::WorkflowManager(Box::new(WorkflowManagerMessage::HandoffComposer {
            target,
            action: domain::HandoffComposerAction::NativeLoaded(reply),
        }))
    })
}

pub fn update_app(app: &mut App, message: WorkflowManagerMessage) -> Task<Message> {
    match message {
        WorkflowManagerMessage::ConfigureHandoffAgent(target) => {
            let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
            let _ = app.workflow_manager.update_handoff_composer(
                target,
                domain::HandoffComposerAction::CloseContext,
                i18n,
            );
            crate::app::message::view::update(
                app,
                crate::app::message::ViewMessage::OpenAgentManagement(None),
            )
        }
        WorkflowManagerMessage::HandoffCapabilitiesLoaded { request, result } => {
            handoff_directory::loaded(app, request, result);
            Task::none()
        }
        WorkflowManagerMessage::HandoffComposer { target, action } => {
            use crate::app::components::input_panel::model_settings_action;
            use desktop_chat_input::input_panel::execution_model_picker::Action as ModelAction;
            use domain::{HandoffComposerAction, HandoffTarget};

            if target == HandoffTarget::Project && handoff_directory::project_path(app).is_none() {
                return Task::none();
            }
            let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
            let action = match action {
                HandoffComposerAction::Model(ModelAction::Settings(settings)) => {
                    let _ = app.workflow_manager.update_handoff_composer(
                        target,
                        HandoffComposerAction::Model(ModelAction::Close),
                        i18n,
                    );
                    return crate::app::message::view::update(app, model_settings_action(settings));
                }
                action => action,
            };
            let retry = matches!(action, HandoffComposerAction::Model(ModelAction::Native(
                desktop_chat_input::input_panel::execution_model_picker::NativeAction::Retry
            )));
            let refresh_after = matches!(
                action,
                HandoffComposerAction::RefreshDirectory | HandoffComposerAction::SelectAgent(_)
            );
            let scope_task =
                if refresh_after { Task::none() } else { handoff_directory::refresh(app) };
            let editor_task = app.workflow_manager.update_handoff_composer(target, action, i18n);
            let reload = if refresh_after || retry {
                handoff_directory::refresh(app)
            } else {
                Task::none()
            };
            Task::batch([scope_task, reload, editor_task.map(map_message), native_task(app, target)])
        }
        WorkflowManagerMessage::SaveDraft
        | WorkflowManagerMessage::ProjectDrawer(ProjectWorkflowDrawerEvent::SaveHandoff) => {
            let refresh = handoff_directory::refresh(app);
            Task::batch([refresh, update_workflow(app, message)])
        }
        message => {
            let task = update_workflow(app, message);
            Task::batch([task, handoff_directory::refresh(app)])
        }
    }
}

fn update_workflow(app: &mut App, message: WorkflowManagerMessage) -> Task<Message> {
    use ProjectWorkflowDrawerEvent::*;
    use crate::app::message::ViewMessage;

    let message = match message {
        WorkflowManagerMessage::ProjectDrawer(Open(path)) => {
            if !app.task_board_active()
                || app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() != Some(path.as_str())
                || app.task_board.work_project.is_none()
                || app.navigation_panels.show_system_settings
            {
                return Task::none();
            }
            app.workflow_manager.open_project_drawer(path);
            WorkflowManagerMessage::RefreshLifecycles
        }
        WorkflowManagerMessage::ProjectDrawer(OpenStageModal { path, status_key }) => {
            let active = app.task_board_active();
            let board = &mut app.task_board;
            if board.task_board_create_modal_open && !app.navigation_panels.show_system_settings
                && active
            {
                let state = &mut board.create;
                let Some(settings) = state.settings.as_ref() else { return Task::none() };
                if state.project_path.as_ref() != Some(&path) || state.candidates_loading
                    || state.candidates_error.is_some() || state.submitting || state.editing_handoff
                    || !settings.workflow().is_some_and(|workflow| state.selected_status(&workflow)
                        .is_some_and(|status| !status.is_terminal && status.key == status_key))
                {
                    return Task::none();
                }
                // Use the same gateway snapshot as the creation form for optimistic concurrency.
                if let Some(generation) = app.workflow_manager.begin_project_workflow_load(&path)
                    && app.workflow_manager.finish_project_workflow(
                        &path, generation, Ok(settings.workflow_snapshot.clone()), false)
                    && app.workflow_manager.open_project_handoff_modal(path, &status_key)
                {
                    state.editing_handoff = true;
                    state.editor = None;
                    refresh_handoff_identities(app);
                }
                return Task::none();
            }
            if workflow_preview_project_path(app) == Some(path.as_str())
                && app.workflow_manager.open_project_handoff_modal(path, &status_key)
            {
                refresh_handoff_identities(app);
            }
            return Task::none();
        }
        WorkflowManagerMessage::ProjectDrawer(Close) => {
            if app.task_board.create.handoff_save.is_some() {
                return Task::none();
            }
            app.task_board.create.editing_handoff = false;
            app.workflow_manager.close_project_drawer();
            return Task::none();
        }
        WorkflowManagerMessage::ProjectDrawer(Manage) => {
            app.task_settings_project = active_drawer_path(app).map(str::to_owned);
            app.workflow_manager.close_project_drawer();
            return crate::app::message::view::update(
                app,
                ViewMessage::OpenSystemSettingsTab(desktop_settings_shell::SystemTab::TaskWorkflow),
            );
        }
        WorkflowManagerMessage::ProjectDrawer(Reload) => {
            if let Some(path) = active_drawer_path(app).map(str::to_owned) {
                app.workflow_manager.open_project_drawer(path);
            }
            WorkflowManagerMessage::RefreshLifecycles
        }
        WorkflowManagerMessage::ProjectDrawer(SaveHandoff) => return save_project_handoff(app),
        message => message,
    };
    let refresh_identities = matches!(&message,
        WorkflowManagerMessage::StartNew | WorkflowManagerMessage::StartEditSelected |
        WorkflowManagerMessage::CopyWorkflow(_) | WorkflowManagerMessage::EditCatalogStatus { .. } |
        WorkflowManagerMessage::RefreshLifecycles);

    let project_task = match message {
        WorkflowManagerMessage::RefreshLifecycles => load_project_workflow_task(app),
        WorkflowManagerMessage::ApplyProjectWorkflow { path, workflow_id } => {
            if workflow_project_path(app) != Some(path.as_str()) {
                update(&mut app.workflow_manager, &mut domain::registry_from_runtime(),
                    WorkflowManagerMessage::CancelPendingConfirmation);
                return Task::none();
            }
            let Some((generation, expected_workflow)) = app.workflow_manager
                .begin_project_workflow_apply(&path, &workflow_id)
            else {
                return Task::none();
            };
            let request = AgentSchedulerSelectWorkflowRequest { workflow_id, expected_workflow };
            let request_path = path.clone();
            return Task::perform(
                async move { select_project_workflow(&request_path, request).await.map(Some) },
                move |result| Message::WorkflowManager(Box::new(WorkflowManagerMessage::ProjectWorkflowApplied {
                    path: path.clone(), generation, result,
                })),
            );
        }
        WorkflowManagerMessage::ProjectWorkflowLoaded { path, generation, result } => {
            app.workflow_manager.finish_project_workflow(&path, generation, result, false);
            return Task::none();
        }
        WorkflowManagerMessage::ProjectWorkflowApplied { path, generation, result } => {
            let current = app.workflow_manager.finish_project_workflow(
                &path, generation, result.clone(), true,
            );
            let create = &mut app.task_board.create;
            if current && app.task_board.task_board_create_modal_open
                && create.editing_handoff && create.handoff_save == Some(generation)
                && create.project_path.as_ref() == Some(&path)
            {
                create.handoff_save = None;
                if let Ok(snapshot) = &result {
                    create.editing_handoff = false;
                    if let Some(settings) = &mut create.settings {
                        settings.apply_workflow_snapshot(snapshot.clone());
                    }
                }
            }
            return match result {
                Ok(snapshot) => {
                    let refresh = if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(path.as_str()) {
                        app.task_board.task_board_workflow_generation =
                            next_agent_scheduler_status_generation();
                        if current {
                            app.task_board.task_board_settings.apply_workflow_snapshot(snapshot);
                        }
                        Task::done(Message::TaskBoard(Box::new(TaskBoardMessage::LoadTasks)))
                    } else {
                        Task::none()
                    };
                    if current && workflow_project_path(app) == Some(path.as_str()) {
                        Task::batch([
                            refresh,
                            app.show_localized_toast(ToastKind::Success, "项目工作流已应用", vec![]),
                        ])
                    } else {
                        refresh
                    }
                }
                Err(error) if current && workflow_project_path(app) == Some(path.as_str()) => app.show_localized_toast(
                    ToastKind::Error, "应用项目工作流失败：%s", vec![error.into()],
                ),
                Err(_) => Task::none(),
            };
        }
        _ => Task::none(),
    };
    let mut registry = domain::registry_from_runtime();
    let _changed = update(&mut app.workflow_manager, &mut registry, message);
    if refresh_identities {
        refresh_handoff_identities(app);
    }
    if let Some(effect) = app.workflow_manager.take_pending_effect() {
        return Task::batch([
            project_task,
            domain::workflow_manager_effect_task(effect, client()).map(map_message),
        ]);
    }
    let feedback_task = if let Some(feedback) = app.workflow_manager.feedback().cloned() {
        if let Some(message) = feedback.localized.clone() {
            let kind = if feedback.is_error() {
                crate::app::state::ToastKind::Error
            } else {
                crate::app::state::ToastKind::Success
            };
            app.show_localized_toast(
                kind,
                &message.source,
                message.arguments.into_iter().map(Into::into).collect(),
            )
        } else if feedback.is_error() {
            app.show_error_toast(feedback.message().to_string())
        } else if feedback.is_success() {
            app.show_success_toast(feedback.message().to_string())
        } else {
            Task::none()
        }
    } else {
        Task::none()
    };
    Task::batch([project_task, feedback_task])
}
