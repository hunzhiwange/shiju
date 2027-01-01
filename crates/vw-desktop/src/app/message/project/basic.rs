use crate::app::message::project::ProjectMessage;
use crate::app::message::project::helpers::{append_local_attachments, load_project_info_task};
use crate::app::state::{WorkResourceMode, WorkspaceMode};

use crate::app::{App, Message, Screen};
use serde_json::{Map, Value, json};
use std::time::Duration;

fn schedule_file_manager_refresh_tick() -> iced::Task<Message> {
    crate::app::message::after(
        Duration::from_millis(90),
        Message::Project(Box::new(ProjectMessage::FileManagerRefreshAnimationTick)),
    )
}

fn reveal_work_workspace_files(app: &mut App) -> Option<iced::Task<Message>> {
    if !matches!(app.navigation_tabs.screen, Screen::Project) || app.navigation_mode.workspace_mode != WorkspaceMode::Work {
        return None;
    }
    if crate::app::views::project::work_resources::preview_visible(app) {
        return None;
    }
    app.navigation_workspace.show_workspace_files();
    Some(iced::Task::done(Message::View(Box::new(
        crate::app::message::ViewMessage::WorkResourceModeSelected(
            WorkResourceMode::WorkspaceFiles,
        ),
    ))))
}

fn reveal_changed_file(app: &mut App, path: &str) -> iced::Task<Message> {
    app.file_manager.show_file_manager = true;
    let mut fields = Map::from_iter([("show_file_manager".into(), Value::Bool(true))]);
    if !app.file_manager.file_manager_show_changes {
        app.file_manager.file_manager_show_changes = true;
        fields.insert("file_manager_show_changes".into(), Value::Bool(true));
    }
    app.expand_change_dirs_by_default();
    let keys = crate::app::components::file_tree::change_list_expand_keys([path]);
    for key in keys {
        app.file_manager.collapsed_change_dirs.remove(&key);
        app.ensure_file_tree_dir_expanded(key);
    }
    fields.insert("file_tree_expanded".into(), json!(app.workspace_state.file_tree_expanded));
    app.save_desktop_preferences(fields)
}

#[cfg(test)]
#[path = "basic_tests.rs"]
mod basic_tests;

pub(crate) fn handle(app: &mut App, message: ProjectMessage) -> Option<iced::Task<Message>> {
    if desktop_workspace::basic::handle_input(&mut app.project_input, &mut app.session_state.files, &message) {
        return Some(iced::Task::none());
    }
    match message {
        ProjectMessage::OpenFilePressed => Some(iced::Task::perform(
            desktop_workspace::basic::pick_file(),
            |opt| {
                if let Some(path) = opt {
                    Message::Preview(Box::new(crate::app::message::PreviewMessage::Open(path)))
                } else {
                    Message::None
                }
            },
        )),
        ProjectMessage::OpenFolderPressed => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                Some(crate::app::workbench_projects::pick_project_folder(app))
            }
            #[cfg(target_arch = "wasm32")]
            Some(iced::Task::none())
        }
        ProjectMessage::OpenProjectPressed => {
            if let Some(path) = desktop_workspace::basic::project_path_to_open(&app.project_input.project_path_input) {
                #[cfg(not(target_arch = "wasm32"))]
                return Some(crate::app::workbench_projects::open_directory(app, path));
                #[cfg(target_arch = "wasm32")]
                return Some(app.open_project_and_index(path));
            }
            Some(iced::Task::none())
        }
        ProjectMessage::RecentProjectsLoaded(result) => {
            use crate::app::components::system_settings::task_settings;
            let previous = task_settings::project_path(app).map(str::to_owned);
            match result {
                Ok(meta) => {
                    desktop_workspace::projects::replace_recent_project_views(&mut app.workspace_state.recent_projects, &mut app.workspace_state.recent_projects_edits, &mut app.workspace_state.recent_projects_meta, meta);
                }
                Err(error) => {
                    tracing::warn!(
                        target: "vw_desktop",
                        error = %error,
                        "failed to load recent projects from gateway"
                    );
                }
            }
            Some(task_settings::reload_if_project_changed(app, previous.as_deref()))
        }

        ProjectMessage::AttachmentFilesPick => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                Some(iced::Task::perform(
                    desktop_workspace::basic::pick_attachments(),
                    |picked| Message::Project(Box::new(ProjectMessage::AttachmentFilesPicked(picked))),
                ))
            }
            #[cfg(target_arch = "wasm32")]
            {
                app.push_localized_notification("当前平台暂不支持本地附件选择", vec![]);
                Some(iced::Task::none())
            }
        }
        ProjectMessage::AttachmentFilesPicked(picked) => {
            let Some(paths) = picked else {
                return Some(iced::Task::none());
            };

            append_local_attachments(app, paths);

            Some(iced::Task::none())
        }


        ProjectMessage::FileIndexLoaded { project_path, result } => {
            if app.navigation_tabs.project_path.as_deref() != Some(project_path.as_str()) {
                return Some(iced::Task::none());
            }
            if let Some(path) = app.navigation_tabs.project_path.clone() {
                if !app.has_file_index(&path) {
                    app.set_file_index(&path, result.files);
                }
            }
            if result.needs_refresh && app.navigation_tabs.project_path.is_some() {
                return Some(crate::app::message::project::helpers::refresh_file_index(app));
            }
            Some(iced::Task::none())
        }
        ProjectMessage::FileTreeSnapshotReady { project_path, request_id, snapshot } => {
            // A cancelled task may already have queued its result.
            if !app.workspace_state.tree_refreshes.get(&project_path)
                .is_some_and(|(id, _)| *id == request_id)
            {
                return Some(iced::Task::none());
            }
            app.workspace_state.tree_refreshes.remove(&project_path);
            let Some(snapshot) = snapshot else {
                // A file-only fallback would lose empty folders and remote edits.
                if app.navigation_tabs.project_path.as_ref() == Some(&project_path) {
                    app.file_manager.complete_tree_refresh();
                }
                return Some(iced::Task::none());
            };
            app.set_file_tree_snapshot(&project_path, snapshot);
            if app.navigation_tabs.project_path.as_deref() != Some(project_path.as_str()) {
                return Some(iced::Task::none());
            }
            if app.file_manager.complete_tree_refresh() {
                return Some(app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "文件树已刷新",
                    vec![],
                ));
            }
            Some(iced::Task::none())
        }
        ProjectMessage::FileIndexReady(files) => {
            if let Some(path) = app.navigation_tabs.project_path.clone() {
                app.set_file_index(&path, files);
            }
            if app.file_manager.complete_tree_refresh() {
                return Some(app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "文件树已刷新",
                    vec![],
                ));
            }
            Some(iced::Task::none())
        }
        ProjectMessage::ToggleTreeDir(dir) => {
            app.toggle_file_tree_dir_expanded(dir);
            Some(app.save_desktop_preference("file_tree_expanded", json!(app.workspace_state.file_tree_expanded)))
        }
        ProjectMessage::FileManagerFilterChanged(value) => {
            app.file_manager.file_filter = value;
            Some(iced::Task::none())
        }
        ProjectMessage::FileManagerShowChanges(b) => {
            if !b {
                app.session_state.changes.close_panel();
            }
            app.file_manager.select_changes(b);
            app.project_find.active_find_results_tab_id = None;
            if app.navigation_tabs.screen == Screen::Project
                && app.navigation_mode.workspace_mode == WorkspaceMode::Code
            {
                app.navigation_workspace.code_resources_hidden = false;
                app.navigation_workspace.code_resource_mode = WorkResourceMode::WorkspaceFiles;
                app.navigation_panels.show_diff = true;
                app.chat_interaction.chat_panel_fullscreen = false;
                app.chat_interaction.chat_panel_half_fullscreen = false;
            }
            if b {
                app.navigation_tabs.active_preview_path = None;
            }
            let mut fields = Map::from_iter([
                ("file_manager_show_changes".into(), Value::Bool(b)),
                ("show_file_manager".into(), Value::Bool(true)),
            ]);
            let reveal = if b {
                let reveal = reveal_work_workspace_files(app);
                app.expand_change_dirs_by_default();
                fields.insert("file_tree_expanded".into(), json!(app.workspace_state.file_tree_expanded));
                reveal
            } else {
                None
            };
            let save = app.save_desktop_preferences(fields);
            Some(match reveal {
                Some(reveal) => iced::Task::batch([reveal, save]),
                None => save,
            })
        }
        ProjectMessage::FileManagerRefreshChanges => {
            if let Some(panel) = crate::app::message::git::diff::panel(app) {
                let epoch = panel.epoch;
                return Some(crate::app::message::git::diff::action(
                    app, epoch, desktop_workspace::workspace_state::ChangeAction::Refresh,
                ));
            }
            let Some(refresh) = app.file_manager.begin_changes_refresh(app.git.git_changed_files_loading) else {
                return Some(iced::Task::none());
            };
            let mut tasks = vec![iced::Task::done(Message::Git(Box::new(
                crate::app::message::GitMessage::RefreshGitPanelData,
            )))];
            if refresh.schedule_tick {
                tasks.push(schedule_file_manager_refresh_tick());
            }
            Some(iced::Task::batch(tasks))
        }
        ProjectMessage::FileTreeViewportChanged { project_path, offset_y, height } => {
            if app.navigation_tabs.project_path.as_ref() == Some(&project_path) {
                app.workspace_state.file_tree_viewport_project = Some(project_path);
                app.workspace_state.set_file_tree_scroll(offset_y, height);
            }
            Some(iced::Task::none())
        }
        ProjectMessage::FileManagerRefreshFileTree => {
            let Some(refresh) = app.file_manager.begin_tree_refresh() else {
                return Some(iced::Task::none());
            };
            let mut tasks = vec![
                crate::app::message::project::helpers::refresh_file_index(app),
                iced::Task::done(Message::Git(Box::new(crate::app::message::GitMessage::RefreshChangedFiles))),
            ];
            if refresh.schedule_tick {
                tasks.push(schedule_file_manager_refresh_tick());
            }
            Some(iced::Task::batch(tasks))
        }
        ProjectMessage::FileManagerRefreshAnimationTick => {
            if !app.file_manager.tick(app.git.git_commit_in_progress) {
                return Some(iced::Task::none());
            }
            Some(schedule_file_manager_refresh_tick())
        }
        ProjectMessage::OpenChangedFile(path) => {
            app.file_tree_interaction.close_menu();
            if crate::app::message::git::diff::panel(app).is_some() {
                return Some(iced::Task::none());
            }
            if app.navigation_mode.workspace_mode == WorkspaceMode::Code {
                app.navigation_workspace.code_resources_hidden = false;
                app.navigation_workspace.code_resource_mode = WorkResourceMode::WorkspaceFiles;
            }
            let mut tasks = Vec::new();
            if let Some(task) = reveal_work_workspace_files(app) {
                tasks.push(task);
            }
            app.project_find.active_find_results_tab_id = None;
            tasks.push(reveal_changed_file(app, &path));
            tasks.push(iced::Task::done(Message::Git(Box::new(crate::app::message::GitMessage::FocusFile(
                path,
            )))));
            Some(iced::Task::batch(tasks))
        }
        ProjectMessage::FileTreeAddToChat { path, line, column } => {
            if let Some(root) = &app.navigation_tabs.project_path
                && let Some(mention) = desktop_workspace::basic::file_mention(root, &path, line, column)
            {
                app.input_suggestions.clear_files();
                app.refresh_file_search_cache();
                let runtime = app.current_session_runtime_mut();
                runtime.input_editor.perform(iced::widget::text_editor::Action::Move(
                    iced::widget::text_editor::Motion::DocumentEnd,
                ));
                crate::app::ui::chat::insert_at_cursor(&mut runtime.input_editor, &mention);
                runtime.sync_collaboration();
                if app.session_state.active_session_id.is_none() {
                    let runtime = app.current_session_runtime();
                    app.session_state.input_editor = runtime.input_editor;
                }
                app.focus_area = crate::app::FocusArea::None;
                return Some(iced::widget::operation::focus(app.session_state.input_editor_id.clone()));
            }
            Some(iced::Task::none())
        }
        ProjectMessage::StartDeferredTasks { project_path } => {
            if app.navigation_tabs.project_path.as_ref() != Some(&project_path) {
                return Some(iced::Task::none());
            }
            let info_task = load_project_info_task(project_path.clone());
            #[cfg(target_arch = "wasm32")]
            {
                return Some(info_task);
            }

            #[cfg(not(target_arch = "wasm32"))]
            let branch_path = project_path.clone();
            #[cfg(not(target_arch = "wasm32"))]
            let branch_task = iced::Task::perform(
                async move {
                    crate::app::message::spawn_blocking_opt(move || {
                        let selected_branch =
                            crate::app::components::git_panel::current_branch(&branch_path);
                        let branches =
                            crate::app::components::git_panel::list_branches(&branch_path)
                                .unwrap_or_default();
                        Some(crate::app::projects::ProjectBranchSnapshot {
                            project_path: branch_path,
                            selected_branch,
                            branches,
                        })
                    })
                    .await
                    .unwrap_or_else(|| {
                        crate::app::projects::ProjectBranchSnapshot {
                            project_path: String::new(),
                            selected_branch: None,
                            branches: Vec::new(),
                        }
                    })
                },
                |snapshot| {
                    Message::Project(Box::new(ProjectMessage::ProjectBranchesLoaded {
                        project_path: snapshot.project_path,
                        selected_branch: snapshot.selected_branch,
                        branches: snapshot.branches,
                    }))
                },
            );
            #[cfg(not(target_arch = "wasm32"))]
            Some(iced::Task::batch(vec![info_task, branch_task]))
        }
        _ => None,
    }
}
