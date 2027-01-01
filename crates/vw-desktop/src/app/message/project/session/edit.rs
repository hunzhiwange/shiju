use crate::app::{App, Message};
use crate::app::message::project::ProjectMessage;
use crate::app::projects::save_recent_projects_meta_background;
use desktop_workspace::project_message::edit::{self, Effect, Event, ProjectEditTab, State};
use crate::app::message::task_board::next_agent_scheduler_status_generation;
use crate::app::views::workflow_manager::{load_project_workflow, select_project_workflow};
use vw_api_agent_scheduler::AgentSchedulerSelectWorkflowRequest;
use vw_api_project::{ProjectScopeDto, UpdateProjectRequest};

pub(crate) fn handle(app: &mut App, message: ProjectMessage) -> Option<iced::Task<Message>> {
    #[cfg(not(target_arch = "wasm32"))]
    let saved = matches!(&message, ProjectMessage::ProjectEditRuntimeSaved(Ok(())));
    let previous_icon = if matches!(&message, ProjectMessage::ProjectEditSaved | ProjectMessage::ProjectEditWorkflowSaved(_, Ok(_))) {
        app.project_editor.project_edit_path.as_deref().map(|path| {
            app.workspace_state.recent_projects_meta.iter().find(|meta| meta.path == path)
                .map(|meta| (meta.icon.clone(), meta.icon_color.clone())).unwrap_or_default()
        })
    } else {
        None
    };
    if app.project_editor.project_edit_task_prefix_saving
        && !matches!(&message, ProjectMessage::ProjectEditTaskPrefixSaved(..) | ProjectMessage::ProjectEditWorkflowLoaded(..))
    {
        return None;
    }
    let mut load_task = iced::Task::none();
    let event = match message {
        ProjectMessage::ProjectEditTaskPrefixLoaded(generation, result) => {
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let editor = &mut app.project_editor;
            if editor.project_edit_workflow_generation == generation && editor.project_edit_path.is_some() {
                match result {
                    Ok((origin, scope, prefix)) => {
                        editor.project_edit_task_prefix_target =
                            prefix.is_none().then_some((origin, scope));
                        editor.project_edit_task_prefix = prefix.unwrap_or_default();
                    }
                    Err(_) => editor.project_edit_task_prefix_error =
                        Some(i18n.__("读取任务前缀失败，请重新打开项目编辑器。").to_string()),
                }
            }
            return Some(iced::Task::none());
        }
        ProjectMessage::ProjectEditTaskPrefixSaved(generation, result) => {
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let editor = &mut app.project_editor;
            if editor.project_edit_workflow_generation != generation || !editor.project_edit_task_prefix_saving {
                return Some(iced::Task::none());
            }
            editor.project_edit_task_prefix_saving = false;
            match result {
                Ok(prefix) => {
                    editor.project_edit_task_prefix = prefix;
                    editor.project_edit_task_prefix_target = None;
                    return handle(app, ProjectMessage::ProjectEditSaved);
                }
                Err(error) => {
                    editor.project_edit_tab = ProjectEditTab::General;
                    let key = if error.contains("already in use") {
                        "此任务前缀已被其他项目使用。"
                    } else if error.contains("cannot be changed") {
                        editor.project_edit_task_prefix_target = None;
                        "此项目的任务前缀已设置，请重新打开项目编辑器。"
                    } else if error.contains("task prefix must ") {
                        "任务前缀须以大写英文字母开头，以字母或数字结尾，只能包含大写英文字母、数字和「-_.」。"
                    } else if error.contains("ISSUE is reserved") {
                        "ISSUE 为系统保留前缀。"
                    } else {
                        "保存任务前缀失败，请重试。"
                    };
                    editor.project_edit_task_prefix_error = Some(i18n.__(key).to_string());
                    return Some(iced::Task::none());
                }
            }
        }
        ProjectMessage::ProjectEditWorkflowLoaded(generation, result) => {
            let editor = &mut app.project_editor;
            if editor.project_edit_workflow_generation != generation || editor.project_edit_path.is_none() {
                return Some(iced::Task::none());
            }
            return Some(match result {
                Ok(snapshot) => {
                    editor.project_edit_task_board_settings.apply_workflow_snapshot(snapshot.clone());
                    editor.project_edit_workflow_baseline = Some(snapshot);
                    iced::Task::none()
                }
                Err(error) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "读取项目工作流失败：%s",
                    vec![error.into()],
                ),
            });
        }
        ProjectMessage::ProjectEditWorkflowSaved(generation, result) => {
            let editor = &mut app.project_editor;
            if editor.project_edit_workflow_generation != generation || !editor.project_edit_workflow_saving {
                return Some(iced::Task::none());
            }
            editor.project_edit_workflow_saving = false;
            match result {
                Ok(snapshot) => {
                    editor.project_edit_task_board_settings.apply_workflow_snapshot(Some(snapshot));
                    editor.project_edit_workflow_dirty = false;
                    if let Some(path) = editor.project_edit_path.as_ref()
                        && app.navigation_tabs.project_path.as_ref() == Some(path)
                    {
                        app.resource_tabs.boards.workspace_mut(&mut app.task_board).task_board_workflow_generation =
                            next_agent_scheduler_status_generation();
                    }
                    Event::ProjectEditSaved
                }
                Err(error) => return Some(app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "保存项目工作流失败：%s",
                    vec![error.into()],
                )),
            }
        }
        ProjectMessage::ProjectEditSaved
            if app.project_editor.project_edit_task_prefix_target.is_some()
                && !app.project_editor.project_edit_task_prefix.trim().is_empty()
                && app.project_editor.project_edit_path.is_some()
                && !app.project_editor.project_edit_workflow_saving =>
        {
            return Some(save_task_prefix(app));
        }
        ProjectMessage::ProjectEditSaved if app.project_editor.project_edit_workflow_dirty => {
            let editor = &mut app.project_editor;
            let (Some(path), Some(expected_workflow)) =
                (editor.project_edit_path.clone(), editor.project_edit_workflow_baseline.clone())
            else {
                return Some(iced::Task::none());
            };
            if editor.project_edit_workflow_saving {
                return Some(iced::Task::none());
            }
            editor.project_edit_workflow_saving = true;
            let generation = editor.project_edit_workflow_generation;
            let request = AgentSchedulerSelectWorkflowRequest {
                workflow_id: editor.project_edit_task_board_settings.workflow_id.clone(),
                expected_workflow,
            };
            return Some(iced::Task::perform(
                async move { select_project_workflow(&path, request).await },
                move |result| Message::Project(Box::new(ProjectMessage::ProjectEditWorkflowSaved(generation, result))),
            ));
        }
        ProjectMessage::ProjectToolsMenuToggled(value) => {
            app.project_order.management_menu_anchor = None;
            Event::ProjectToolsMenuToggled(value)
        }
        ProjectMessage::CurrentProjectMenuToggled(value) => Event::CurrentProjectMenuToggled(value),
        ProjectMessage::ProjectToolsMenuClosed => {
            app.project_order.management_menu_anchor = None;
            Event::ProjectToolsMenuClosed
        }
        ProjectMessage::ProjectEditOpened(path) => {
            app.project_order.management_menu_anchor = None;
            let editor = &mut app.project_editor;
            if editor.project_edit_workflow_saving {
                return Some(iced::Task::none());
            }
            editor.project_edit_workflow_generation = editor.project_edit_workflow_generation.wrapping_add(1);
            editor.project_edit_workflow_baseline = None;
            editor.project_edit_workflow_dirty = false;
            editor.project_edit_task_prefix.clear();
            editor.project_edit_task_prefix_target = None;
            editor.project_edit_task_prefix_error = None;
            let generation = editor.project_edit_workflow_generation;
            let workflow_path = path.clone();
            let prefix_path = path.clone();
            let endpoint = crate::app::config::gateway_client_endpoint();
            load_task = iced::Task::batch([
                iced::Task::perform(
                    async move { load_project_workflow(&workflow_path).await },
                    move |result| Message::Project(Box::new(ProjectMessage::ProjectEditWorkflowLoaded(generation, result))),
                ),
                iced::Task::perform(
                    async move {
                        let origin = endpoint.base_url();
                        let (client, scope) = project_client(endpoint, &prefix_path).await?;
                        let detail = client.project_get(&scope).await?;
                        Ok((origin, scope, detail.task_prefix))
                    },
                    move |result| Message::Project(Box::new(ProjectMessage::ProjectEditTaskPrefixLoaded(generation, result))),
                ),
            ]);
            Event::ProjectEditOpened(path)
        }
        ProjectMessage::ProjectEditTabSelected(value) => Event::ProjectEditTabSelected(value),
        ProjectMessage::ProjectEditNameChanged(value) => Event::ProjectEditNameChanged(value),
        ProjectMessage::ProjectEditTaskPrefixChanged(value) => Event::ProjectEditTaskPrefixChanged(value),
        ProjectMessage::ProjectEditIconChanged(value) => Event::ProjectEditIconChanged(value),
        ProjectMessage::ProjectEditIconHovered(value) => Event::ProjectEditIconHovered(value),
        ProjectMessage::ProjectEditIconPickFile => Event::ProjectEditIconPickFile,
        ProjectMessage::ProjectEditIconFilePicked(value) => Event::ProjectEditIconFilePicked(value),
        ProjectMessage::ProjectEditSampleScreenColor => {
            let path = app.project_editor.project_edit_path.clone()?;
            return Some(crate::app::components::color_picker::sample_screen_color(move |hex| {
                Message::Project(Box::new(ProjectMessage::ProjectEditScreenColorSelected(path.clone(), hex)))
            }));
        }
        ProjectMessage::ProjectEditScreenColorSelected(path, hex) => {
            if !app.project_editor.project_edit_icon_color_picker_open
                || app.project_editor.project_edit_path.as_ref() != Some(&path)
            {
                return Some(iced::Task::none());
            }
            Event::ProjectEditIconColorChanged(hex)
        }
        ProjectMessage::ProjectEditIconColorChanged(value) => Event::ProjectEditIconColorChanged(value),
        ProjectMessage::ProjectEditIconColorPresetSelected(value) => Event::ProjectEditIconColorPresetSelected(value),
        ProjectMessage::ProjectEditIconColorPickerToggled => Event::ProjectEditIconColorPickerToggled,
        ProjectMessage::ProjectEditIconColorPickerClosed => Event::ProjectEditIconColorPickerClosed,
        ProjectMessage::ProjectEditIconColorFormatChanged(value) => Event::ProjectEditIconColorFormatChanged(value),
        ProjectMessage::ProjectEditStartScriptChanged(value) => Event::ProjectEditStartScriptChanged(value),
        ProjectMessage::ProjectEditStartScriptEditorAction(value) => Event::ProjectEditStartScriptEditorAction(value),
        ProjectMessage::ProjectEditWorktreeToggled(value) => Event::ProjectEditWorktreeToggled(value),
        ProjectMessage::ProjectEditTaskBoardAutoRefreshToggled(value) => Event::ProjectEditTaskBoardAutoRefreshToggled(value),
        ProjectMessage::ProjectEditSessionAutoRefreshToggled(value) => Event::ProjectEditSessionAutoRefreshToggled(value),
        ProjectMessage::ProjectEditMaxConcurrentInputChanged(value) => Event::ProjectEditMaxConcurrentInputChanged(value),
        ProjectMessage::ProjectEditSessionRefreshIntervalSecondsInputChanged(value) => Event::ProjectEditSessionRefreshIntervalSecondsInputChanged(value),
        ProjectMessage::ProjectEditTaskBoardRefreshIntervalSecondsInputChanged(value) => Event::ProjectEditTaskBoardRefreshIntervalSecondsInputChanged(value),
        ProjectMessage::ProjectEditTaskBoardSchedulerTickIntervalSecondsInputChanged(value) => Event::ProjectEditTaskBoardSchedulerTickIntervalSecondsInputChanged(value),
        ProjectMessage::ProjectEditTaskBoardAutoPromoteTickIntervalSecondsInputChanged(value) => Event::ProjectEditTaskBoardAutoPromoteTickIntervalSecondsInputChanged(value),
        ProjectMessage::ProjectEditFailedRetryMinutesInputChanged(value) => Event::ProjectEditFailedRetryMinutesInputChanged(value),
        ProjectMessage::ProjectEditFailedRetryMaxAttemptsInputChanged(value) => Event::ProjectEditFailedRetryMaxAttemptsInputChanged(value),
        ProjectMessage::ProjectEditRunningTimeoutMinutesInputChanged(value) => Event::ProjectEditRunningTimeoutMinutesInputChanged(value),
        ProjectMessage::ProjectEditPrSubmittedStallTimeoutSecondsInputChanged(value) => Event::ProjectEditPrSubmittedStallTimeoutSecondsInputChanged(value),
        ProjectMessage::ProjectEditMaxConcurrentChanged(value) => Event::ProjectEditMaxConcurrentChanged(value),
        ProjectMessage::ProjectEditSessionRefreshIntervalSecondsChanged(value) => Event::ProjectEditSessionRefreshIntervalSecondsChanged(value),
        ProjectMessage::ProjectEditTaskBoardRefreshIntervalSecondsChanged(value) => Event::ProjectEditTaskBoardRefreshIntervalSecondsChanged(value),
        ProjectMessage::ProjectEditTaskBoardSchedulerTickIntervalSecondsChanged(value) => Event::ProjectEditTaskBoardSchedulerTickIntervalSecondsChanged(value),
        ProjectMessage::ProjectEditTaskBoardAutoPromoteTickIntervalSecondsChanged(value) => Event::ProjectEditTaskBoardAutoPromoteTickIntervalSecondsChanged(value),
        ProjectMessage::ProjectEditFailedRetryMinutesChanged(value) => Event::ProjectEditFailedRetryMinutesChanged(value),
        ProjectMessage::ProjectEditFailedRetryMaxAttemptsChanged(value) => Event::ProjectEditFailedRetryMaxAttemptsChanged(value),
        ProjectMessage::ProjectEditRunningTimeoutMinutesChanged(value) => Event::ProjectEditRunningTimeoutMinutesChanged(value),
        ProjectMessage::ProjectEditPrSubmittedStallTimeoutSecondsChanged(value) => Event::ProjectEditPrSubmittedStallTimeoutSecondsChanged(value),
        ProjectMessage::ProjectEditWorkflowIdChanged(value) => {
            let editor = &mut app.project_editor;
            if editor.project_edit_workflow_baseline.is_none() || editor.project_edit_workflow_saving
                || desktop_task_model::task_workflow_by_id(&value).is_none()
            {
                return Some(iced::Task::none());
            }
            editor.project_edit_workflow_dirty = true;
            Event::ProjectEditWorkflowIdChanged(value)
        }
        ProjectMessage::ProjectEditSaved => {
            let editor = &mut app.project_editor;
            if editor.project_edit_path.is_some()
                && editor.project_edit_path == app.navigation_tabs.project_path
            {
                let active = &app.resource_tabs.boards.workspace(&app.task_board).task_board_settings;
                editor.project_edit_task_board_settings.workflow_id = active.workflow_id.clone();
                editor.project_edit_task_board_settings.workflow_snapshot = active.workflow_snapshot.clone();
            }
            Event::ProjectEditSaved
        }
        ProjectMessage::ProjectEditRuntimeSaved(value) => Event::ProjectEditRuntimeSaved(value),
        ProjectMessage::ProjectEditCanceled => Event::ProjectEditCanceled,
        ProjectMessage::ProjectCopyPathPressed(path) => {
            app.project_order.management_menu_anchor = None;
            app.workspace_state.project_tools_menu_path = None;
            app.navigation_mode.work_current_project_menu = None;
            return Some(iced::clipboard::write(path));
        }
        ProjectMessage::RecentRevealPressed(value) => Event::RecentRevealPressed(value),
        ProjectMessage::RecentRemovePressed(value) => Event::RecentRemovePressed(value),
        ProjectMessage::RecentRemoveCanceled => Event::RecentRemoveCanceled,
        ProjectMessage::RecentRemoveConfirmed(value) => Event::RecentRemoveConfirmed(value),
        _ => return None,
    };
    if app.project_editor.project_edit_workflow_saving {
        return Some(iced::Task::none());
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Event::RecentRemoveConfirmed(path) = &event
        && !desktop_workspace::projects::is_builtin_workspace_project(path)
        && crate::app::workbench_projects::hide_project(app, path).is_err()
    {
        return Some(app.show_localized_toast(crate::app::state::ToastKind::Error, "移除项目失败", vec![]));
    }
    let effects = edit::handle(&mut State {
        editor: &mut app.project_editor,
        hovered_recent_project: &mut app.workspace_state.hovered_recent_project,
        project_path: &mut app.navigation_tabs.project_path,
        project_tools_menu_path: &mut app.workspace_state.project_tools_menu_path,
        project_worktree_enabled: &mut app.workspace_state.project_worktree_enabled,
        recent_project_remove_confirm_path: &mut app.workspace_state.recent_project_remove_confirm_path,
        recent_projects: &mut app.workspace_state.recent_projects,
        recent_projects_edits: &mut app.workspace_state.recent_projects_edits,
        recent_projects_meta: &mut app.workspace_state.recent_projects_meta,
        session_menu_anchor: &mut app.workspace_state.session_menu_anchor,
        session_menu_id: &mut app.workspace_state.session_menu_id,
        task_board_settings: &mut app.resource_tabs.boards.workspace_mut(&mut app.task_board).task_board_settings,
        work_current_project_menu: &mut app.navigation_mode.work_current_project_menu,
    }, event);
    let mut tasks = vec![load_task];
    for effect in effects {
        match effect {
            Effect::PickIcon => tasks.push(iced::Task::perform(async {
                #[cfg(not(target_arch = "wasm32"))]
                { rfd::AsyncFileDialog::new().add_filter("Image", &["png", "jpg", "jpeg", "gif", "webp", "bmp"]).pick_file().await.map(|f| f.path().to_string_lossy().to_string()) }
                #[cfg(target_arch = "wasm32")]
                { None }
            }, |picked| Message::Project(Box::new(ProjectMessage::ProjectEditIconFilePicked(picked))))),
            Effect::SaveWorktree(path, enabled) => tasks.push(crate::app::message::settings::set_worktree_enabled(app, path, enabled)),
            Effect::SaveMeta => save_recent_projects_meta_background(app.workspace_state.recent_projects_meta.clone()),
            Effect::OpenFirst => {
                #[cfg(not(target_arch = "wasm32"))]
                if app.task_board_active() {
                    use crate::app::project_order::{ProjectList, ordered_projects};

                    let list = ProjectList::Page(crate::app::Screen::TaskBoard);
                    let next = ordered_projects(app, list, false)
                        .into_iter()
                        .map(|(path, _)| path)
                        .find(|path| std::path::Path::new(path).is_dir())
                        .map(str::to_owned);
                    if let Some(path) = next {
                        tasks.push(crate::app::message::task_board::update(
                            app,
                            crate::app::message::TaskBoardMessage::OpenWorkProject(path),
                        ));
                        continue;
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                if matches!(app.navigation_tabs.screen, crate::app::Screen::CliWorkbench | crate::app::Screen::GitWorkbench) {
                    continue;
                }
                tasks.push(app.open_first_recent_project_or_home());
            }
            Effect::Reveal(path) => {
                app.project_order.management_menu_anchor = None;
                let endpoint = crate::app::config::gateway_client_endpoint();
                tasks.push(iced::Task::perform(
                    async move {
                        let result =
                            desktop_config::config_file_manager::open_gateway_directory(
                                &endpoint, &path,
                            )
                            .await;
                        crate::app::message::ViewMessage::PathRevealFinished { path, result }
                    },
                    |msg| Message::View(Box::new(msg)),
                ));
            }
            Effect::RuntimeError(err) => {
                #[cfg(not(target_arch = "wasm32"))]
                if matches!(app.navigation_tabs.screen, crate::app::Screen::CliWorkbench | crate::app::Screen::GitWorkbench)
                    || app.terminal.is_fullscreen
                {
                    tasks.push(app.show_localized_toast(crate::app::state::ToastKind::Error, "保存项目扩展配置失败: %s", vec![err.into()]));
                    continue;
                }
                app.set_localized_input_error(crate::app::i18n::input::ErrorField::General, "保存项目扩展配置失败: %s", vec![err.into()]);
            }
            Effect::RuntimeUpdate { path, name, icon, icon_color, start_command } => {
                let icon = (previous_icon.as_ref() != Some(&(icon.clone(), icon_color.clone())))
                    .then_some(vw_api_project::IconUpdateDto { override_icon: icon, color: icon_color });
                tasks.push(iced::Task::perform(async move {
                    let (client, scope) =
                        project_client(crate::app::config::gateway_client_endpoint(), &path).await?;
                    client.project_update(&scope, &UpdateProjectRequest {
                        name: Some(name), active_worktree_id: None,
                        task_prefix: None,
                        icon,
                        commands: Some(vw_api_project::CommandsUpdateDto { start: start_command }),
                    }).await.map(|_| ())
                }, |res| Message::Project(Box::new(ProjectMessage::ProjectEditRuntimeSaved(res)))));
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if saved {
        tasks.push(crate::app::workbench_projects::refresh_lists(app));
    }
    Some(iced::Task::batch(tasks))
}

async fn project_client(
    endpoint: gateway_endpoint::GatewayEndpoint,
    path: &str,
) -> Result<(gateway_project::GatewayProjectClient, ProjectScopeDto), String> {
    let tenant = endpoint.tenant_scope().clone();
    let client = vw_gateway_client::GatewayClient::new(endpoint)?;
    let client = gateway_project::GatewayProjectClient::new(client.transport().clone());
    let checkout = client.git_resolve(&tenant, path).await?;
    let scope = ProjectScopeDto::new(tenant, checkout.project_id).map_err(|error| error.to_string())?;
    Ok((client, scope))
}

fn save_task_prefix(app: &mut App) -> iced::Task<Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let editor = &mut app.project_editor;
    let Some((origin, scope)) = editor.project_edit_task_prefix_target.clone() else {
        return iced::Task::none();
    };
    let endpoint = crate::app::config::gateway_client_endpoint();
    if endpoint.base_url() != origin || endpoint.tenant_scope() != scope.tenant_scope() {
        editor.project_edit_tab = ProjectEditTab::General;
        editor.project_edit_task_prefix_target = None;
        editor.project_edit_task_prefix_error =
            Some(i18n.__("读取任务前缀失败，请重新打开项目编辑器。").to_string());
        return iced::Task::none();
    }
    let request = UpdateProjectRequest {
        task_prefix: Some(editor.project_edit_task_prefix.clone()),
        ..Default::default()
    };
    editor.project_edit_task_prefix_saving = true;
    editor.project_edit_task_prefix_error = None;
    let generation = editor.project_edit_workflow_generation;
    iced::Task::perform(
        async move {
            let client = vw_gateway_client::GatewayClient::new(endpoint)?;
            let client = gateway_project::GatewayProjectClient::new(client.transport().clone());
            client.project_update(&scope, &request).await?
                .task_prefix.ok_or_else(|| "gateway did not save the task prefix".to_string())
        },
        move |result| Message::Project(Box::new(ProjectMessage::ProjectEditTaskPrefixSaved(generation, result))),
    )
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod edit_tests;
