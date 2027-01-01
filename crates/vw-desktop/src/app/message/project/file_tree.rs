use crate::app::message::project::helpers::{
    gateway_copy_path, gateway_delete_path, gateway_duplicate_path, gateway_move_path, now_ms,
    refresh_project_tree, relative_to_project,
};
use crate::app::message::project::{FileTreeAction, ProjectMessage};
use crate::app::{
    App, AppTab, Message, Screen,
    state::{FileTreeClipboardMode, ToastKind, WorkResourceMode, WorkspaceMode},
};
use desktop_file_tree::inline_rename::CREATE_INPUT_ID;
use desktop_workspace::operations::Operation;
#[path = "file_tree_batch.rs"]
mod batch;
#[path = "file_tree_external_drop.rs"]
mod external_drop;
#[path = "file_tree_move_drop.rs"]
mod move_drop;

use desktop_workspace::file_tree::{
    TreeEdit, is_directory_path, path_display_name, replace_path_prefix,
};
use iced::Point;
use vw_api_file::file::FileNodeKind;

#[cfg(test)]
#[path = "file_tree_tests.rs"]
mod file_tree_tests;

fn apply_edit(app: &mut App, root: String, edit: TreeEdit<'_>) -> iced::Task<Message> {
    if let TreeEdit::Move(paths) = &edit {
        move_drop::relocate(app, &root, paths);
    }
    let state = &mut app.workspace_state;
    let tree = state.file_tree_model_cache.entry(root.clone()).or_default();
    let files = state.file_index_cache.entry(root.clone()).or_default();
    edit.apply(&root, tree, Some(files));
    state.file_index_revision = state.file_index_revision.wrapping_add(1);
    if app.navigation_tabs.project_path.as_ref() == Some(&root) {
        app.refresh_search_panel_file_cache();
        app.refresh_file_search_cache();
    }
    refresh_project_tree(app, root, true)
}

pub(crate) fn handle(app: &mut App, message: ProjectMessage) -> Option<iced::Task<Message>> {
    #[cfg(not(target_arch = "wasm32"))]
    if app.navigation_tabs.screen == Screen::GitWorkbench
        && matches!(&message, ProjectMessage::FileTreeRenameCancel)
    {
        app.git_workbench.cancel_file_rename();
        return Some(iced::Task::none());
    }
    if app.file_manager.file_manager_show_changes
        && crate::app::message::git::diff::panel(app).is_some()
        && matches!(&message, ProjectMessage::FileTreeRightClicked(..)
            | ProjectMessage::FileTreeAction(_) | ProjectMessage::FileTreeRenameSave
            | ProjectMessage::FileTreeCreateSave)
    {
        return Some(iced::Task::none());
    }
    if desktop_workspace::interaction::handle_local(&mut app.file_tree_interaction, &message) {
        return Some(iced::Task::none());
    }
    match message {
        ProjectMessage::FileTreeSelected { project_path, path, directory, modifiers } => {
            if app.navigation_tabs.project_path.as_deref() != Some(&project_path) {
                return Some(iced::Task::none());
            }
            let visible =
                crate::app::components::file_tree::selection::visible_paths(app, &project_path);
            if !app.file_tree_interaction.select(
                &project_path,
                &path,
                modifiers.command(),
                modifiers.shift(),
                &visible,
            ) {
                return Some(iced::Task::none());
            }
            if path == project_path {
                app.file_tree_interaction.toggle_project_root(&project_path);
                return Some(iced::Task::none());
            }
            if directory {
                let Some(relative) = relative_to_project(&project_path, &path) else {
                    return Some(iced::Task::none());
                };
                return super::basic::handle(app, ProjectMessage::ToggleTreeDir(relative));
            }
            Some(crate::app::message::preview::update(
                app,
                crate::app::message::PreviewMessage::Open(path),
            ))
        }
        ProjectMessage::FileTreeRightClicked(path, source, x, y) => {
            if source == "tree-root" && app.navigation_tabs.project_path.as_deref() != Some(&path) {
                return Some(iced::Task::none());
            }
            let visible = app
                .navigation_tabs
                .project_path
                .as_deref()
                .map(|root| crate::app::components::file_tree::selection::visible_paths(app, root))
                .unwrap_or_default();
            app.file_tree_interaction.right_click(
                app.navigation_tabs.project_path.as_deref(),
                path,
                source,
                Point::new(x, y),
                &visible,
            );
            Some(iced::Task::none())
        }


        ProjectMessage::FileTreeInternalDragStart { project_path, source_path } => {
            if app.file_tree_interaction.file_tree_operation_in_progress
                || app.navigation_tabs.project_path.as_ref() != Some(&project_path)
            {
                return Some(iced::Task::none());
            }
            let visible =
                crate::app::components::file_tree::selection::visible_paths(app, &project_path);
            app.file_tree_interaction.start_internal_drag(project_path, source_path, &visible);
            Some(iced::Task::none())
        }
        ProjectMessage::FileTreeDropTargetChanged(target) => {
            app.file_tree_interaction
                .set_drop_target(app.navigation_tabs.project_path.as_deref(), target);
            Some(iced::Task::none())
        }
        ProjectMessage::FileTreeDropTargetReleased { project_path, target_directory } => {
            let Some((root, source)) = app.file_tree_interaction.file_tree_drag_source.clone()
            else {
                return Some(iced::Task::none());
            };
            if root != project_path {
                return Some(iced::Task::none());
            }
            Some(move_drop::submit(app, root, source, target_directory))
        }
        ProjectMessage::FileTreeDropRequested { project_path, source_path, target_directory } => {
            Some(move_drop::submit(app, project_path, source_path, target_directory))
        }
        ProjectMessage::FileTreeMoveCompleted {
            project_path,
            source_path,
            target_path,
            result,
        } => Some(move_drop::complete(app, project_path, source_path, target_path, result)),
        ProjectMessage::FileTreeBatchMoveCompleted { project_path, moved_paths, errors } => {
            Some(move_drop::complete_batch(app, project_path, moved_paths, errors))
        }
        ProjectMessage::FileTreeExternalDropRequested {
            project_path,
            source_path,
            target_directory,
        } => Some(external_drop::submit(app, project_path, source_path, target_directory)),
        ProjectMessage::FileTreeImportCompleted { project_path, source_path, result } => {
            Some(external_drop::complete(app, project_path, source_path, result))
        }
        ProjectMessage::FileTreeDragCancel => {
            move_drop::clear_drag(app);
            Some(iced::Task::none())
        }

        ProjectMessage::FileTreeDragEnd => {
            if let Some(task) = move_drop::release(app) {
                return Some(task);
            }
            app.file_tree_interaction.end_chat_drag();
            Some(iced::Task::none())
        }
        ProjectMessage::FileTreeCreateSave => {
            let Some(root) = app.navigation_tabs.project_path.clone() else {
                return Some(iced::Task::none());
            };
            if app.file_tree_interaction.file_tree_operation_in_progress {
                return Some(iced::Task::none());
            }
            let (path, kind) = match app.file_tree_interaction.prepare_create(&root) {
                Ok(Some(entry)) => entry,
                Ok(None) => return Some(iced::Task::none()),
                Err(_) => {
                    return Some(app.show_localized_toast(ToastKind::Error, "文件名不合法", vec![]));
                }
            };
            app.file_tree_interaction.file_tree_operation_in_progress = true;
            let operation =
                Operation::Create { root: root.clone(), path: path.clone(), kind: kind.clone() };
            Some(iced::Task::perform(
                async move { batch::execute(operation).await.map(|_| ()) },
                move |result| {
                    Message::Project(Box::new(ProjectMessage::FileTreeCreateCompleted {
                        project_path: root.clone(),
                        path: path.clone(),
                        kind: kind.clone(),
                        result,
                    }))
                },
            ))
        }
        ProjectMessage::FileTreeCreateCompleted { project_path, path, kind, result } => {
            let interaction = &mut app.file_tree_interaction;
            interaction.file_tree_operation_in_progress = false;
            let has_draft = interaction
                .file_tree_create
                .as_ref()
                .is_some_and(|draft| draft.root == project_path);
            let current = app.navigation_tabs.project_path.as_deref() == Some(&project_path);
            if has_draft && (result.is_ok() || !current) {
                interaction.file_tree_create = None;
            }
            match result {
                Ok(()) => {
                    let refresh =
                        apply_edit(app, project_path, TreeEdit::Create(&path, kind.clone()));
                    if !current || kind == FileNodeKind::File {
                        return Some(refresh);
                    }
                    Some(iced::Task::batch([
                        refresh,
                        app.show_localized_toast(
                            ToastKind::Success,
                            "已新建 %s",
                            vec![path_display_name(&path).into()],
                        ),
                    ]))
                }
                Err(error) if current => {
                    let toast = app.show_localized_toast(
                        ToastKind::Error,
                        "新建失败: %s",
                        vec![error.into()],
                    );
                    let focus = if has_draft {
                        iced::widget::operation::focus(CREATE_INPUT_ID)
                    } else {
                        iced::Task::none()
                    };
                    Some(iced::Task::batch([toast, focus]))
                }
                Err(_) => Some(iced::Task::none()),
            }
        }
        ProjectMessage::FileTreeRenameSave => {
            if app.file_tree_interaction.file_tree_operation_in_progress {
                return Some(iced::Task::none());
            }
            let entries = app.file_tree_interaction.file_tree_rename_path.as_deref()
                .and_then(|path| std::path::Path::new(path).parent())
                .map(|parent| batch::siblings(app, parent))
                .unwrap_or_default();
            let rename = match app.file_tree_interaction.prepare_rename(
                app.navigation_tabs.project_path.as_deref(),
                &entries,
            ) {
                Ok(Some(rename)) => rename,
                Ok(None) => return Some(iced::Task::none()),
                Err(_) => {
                    return Some(app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "文件名不合法",
                        vec![],
                    ));
                }
            };
            let desktop_workspace::interaction::Rename {
                root: project_path,
                source: old_path,
                target: new_path,
            } = rename;
            app.file_tree_interaction.file_tree_operation_in_progress = true;
            let root = project_path.clone();
            let old_path_for_task = old_path.clone();
            Some(iced::Task::perform(
                async move {
                    gateway_move_path(&root, &old_path_for_task, &new_path)
                        .await
                        .map(|_| new_path)
                },
                move |result| {
                    Message::Project(Box::new(ProjectMessage::FileTreeRenameCompleted {
                        project_path: project_path.clone(),
                        old_path: old_path.clone(),
                        result,
                    }))
                },
            ))
        }
        ProjectMessage::FileTreeRenameCompleted { project_path, old_path, result } => {
            app.file_tree_interaction.file_tree_operation_in_progress = false;
            match result {
                Ok(new_path) => {
                    let name = path_display_name(&new_path);
                    let refresh =
                        apply_edit(app, project_path, TreeEdit::Move(&[(old_path, new_path)]));
                    Some(iced::Task::batch([
                        refresh,
                        app.show_localized_toast(
                            ToastKind::Success,
                            "已重命名为 %s",
                            vec![name.into()],
                        ),
                    ]))
                }
                Err(err) => {
                    if app.navigation_tabs.project_path.as_ref() == Some(&project_path) {
                        app.set_localized_input_error(
                            crate::app::i18n::input::ErrorField::General,
                            "重命名失败: %s",
                            vec![err.into()],
                        );
                    }
                    Some(iced::Task::none())
                }
            }
        }
        ProjectMessage::FileTreeAction(action) => {
            if app.file_tree_interaction.file_tree_operation_in_progress
                && matches!(
                    action,
                    FileTreeAction::Create(_)
                        | FileTreeAction::Rename
                        | FileTreeAction::Delete
                        | FileTreeAction::Paste
                        | FileTreeAction::Duplicate
                )
            {
                return Some(iced::Task::none());
            }
            let interaction = &app.file_tree_interaction;
            let source = interaction.file_tree_menu_source.clone().unwrap_or_default();
            let clicked = interaction.file_tree_menu_path.clone();
            let root = app.navigation_tabs.project_path.clone();
            let on_root = root.as_deref().zip(clicked.as_deref()).is_some_and(|(root, path)| {
                std::path::Path::new(root) == std::path::Path::new(path)
            });
            if !action.available_in(&source) || (on_root && !action.available_in("tree-root")) {
                app.file_tree_interaction.close_menu();
                return Some(iced::Task::none());
            }
            let paths = batch::menu_paths(app);
            let Some(path) = paths.first().cloned() else {
                return Some(iced::Task::none());
            };

            app.file_tree_interaction.close_menu();

            match action {
                FileTreeAction::Create(kind) => {
                    let Some((root, clicked)) = root.zip(clicked) else {
                        return Some(iced::Task::none());
                    };
                    let Some(parent) =
                        app.file_tree_interaction.begin_create(&root, &clicked, &source, kind)
                    else {
                        return Some(iced::Task::none());
                    };
                    if !parent.is_empty() {
                        app.ensure_file_tree_dir_expanded(parent);
                    }
                    return Some(iced::widget::operation::focus(CREATE_INPUT_ID));
                }
                FileTreeAction::Open => {
                    return Some(iced::Task::done(Message::Preview(Box::new(
                        crate::app::message::PreviewMessage::Open(path),
                    ))));
                }
                FileTreeAction::RevealInFinder => {
                    return Some(iced::Task::done(Message::View(Box::new(
                        crate::app::message::ViewMessage::OpenPathInFinder(path),
                    ))));
                }
                FileTreeAction::OpenInTerminal => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let target = std::path::Path::new(&path);
                        let dir =
                            if on_root || target.is_dir() { Some(target) } else { target.parent() };
                        if let Some(dir) = dir {
                            if let Some(project) = app.navigation_tabs.project_path.clone() {
                                app.select_terminal_project(project);
                            }
                            return Some(open_terminal_at(app, dir.to_path_buf()));
                        }
                    }
                }
                FileTreeAction::AddToChat => {
                    if let Some(root) = &app.navigation_tabs.project_path {
                        let references = paths
                            .iter()
                            .filter_map(|path| relative_to_project(root, path))
                            .map(|path| format!("@{path} "))
                            .collect::<String>();
                        return Some(append_file_references(app, references));
                    }
                }
                FileTreeAction::FindInFolder => {
                    let tab_id = format!("{}", now_ms());

                    app.project_find.open_scope(path, tab_id.clone());

                    app.file_manager.show_file_manager = true;

                    let open_tab_id = format!("find:{}", tab_id);
                    if !app.navigation_tabs.open_tabs.iter().any(|t| t.id == open_tab_id) {
                        app.navigation_tabs.open_tabs.push(AppTab {
                            id: open_tab_id.clone(),
                            title: desktop_i18n::I18n::new(app.general_settings.desktop_locale)
                                .format("查找结果 %u", &[app.project_find.find_results_tabs.len().into()])
                                .expect("valid search result title"),
                            screen: Screen::Project,
                            project_path: app.navigation_tabs.project_path.clone(),
                        });
                    }

                    app.navigation_tabs.active_tab_id = Some(open_tab_id);
                    app.navigation_tabs.screen = Screen::Project;
                    return Some(app.save_desktop_preference(
                        "show_file_manager",
                        serde_json::Value::Bool(true),
                    ));
                }
                FileTreeAction::Cut => {
                    app.file_tree_interaction.set_clipboard(FileTreeClipboardMode::Cut, paths);
                    return Some(app.show_localized_toast(
                        crate::app::state::ToastKind::Success,
                        "已剪切到文件树剪贴板",
                        vec![],
                    ));
                }
                FileTreeAction::Copy => {
                    app.file_tree_interaction.set_clipboard(FileTreeClipboardMode::Copy, paths);
                    return Some(app.show_localized_toast(
                        crate::app::state::ToastKind::Success,
                        "已复制到文件树剪贴板",
                        vec![],
                    ));
                }
                FileTreeAction::Duplicate => {
                    let Some(project_path) = app.navigation_tabs.project_path.clone() else {
                        return Some(iced::Task::none());
                    };
                    return Some(batch::duplicate(
                        app,
                        project_path,
                        batch::top_level_paths(paths),
                    ));
                }
                FileTreeAction::Paste => {
                    return Some(batch::paste(app, &path));
                }
                FileTreeAction::CopyName
                | FileTreeAction::CopyParentDirectory
                | FileTreeAction::CopyPath => {
                    return Some(action.clipboard_text(&paths).map_or_else(
                        iced::Task::none,
                        |text| iced::clipboard::write(text).map(|_: ()| Message::None),
                    ));
                }
                FileTreeAction::CopyRelativePath => {
                    if let Some(root) = &app.navigation_tabs.project_path {
                        let rel = paths
                            .iter()
                            .map(|path| {
                                relative_to_project(root, path)
                                    .unwrap_or_else(|| path.replace('\\', "/"))
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        return Some(iced::clipboard::write(rel).map(|_: ()| Message::None));
                    }
                }
                FileTreeAction::Rename => {
                    let directory = is_directory_path(&path, app.current_file_index());
                    app.file_tree_interaction.begin_rename(path.clone());
                    let end = crate::app::components::file_tree::inline_rename::selection_end(
                        &app.file_tree_interaction.file_tree_rename_value,
                        directory,
                    );
                    let id = crate::app::components::file_tree::inline_rename::INPUT_ID;
                    return Some(
                        iced::widget::operation::focus(id)
                            .chain(iced::widget::operation::select_range(id, 0, end)),
                    );
                }
                FileTreeAction::Delete => {
                    if let Some(project_path) = app.navigation_tabs.project_path.clone() {
                        app.file_tree_interaction.file_tree_pending_delete =
                            Some((project_path, batch::top_level_paths(paths)));
                    }
                }
            }
            Some(iced::Task::none())
        }
        ProjectMessage::FileTreePasteCompleted {
            project_path,
            clipboard,
            completed_paths,
            result,
        } => {
            let sources = completed_paths.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>();
            let edit = match clipboard.mode {
                FileTreeClipboardMode::Copy => TreeEdit::Copy(&completed_paths),
                FileTreeClipboardMode::Cut => TreeEdit::Move(&completed_paths),
            };
            app.file_tree_interaction.complete_paste(clipboard, &sources);
            let refresh = if completed_paths.is_empty() {
                iced::Task::none()
            } else {
                apply_edit(app, project_path, edit)
            };
            let feedback = match result {
                Ok(()) => app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "文件树操作已完成",
                    vec![],
                ),
                Err(err) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "粘贴失败: %s",
                    vec![err.into()],
                ),
            };
            Some(iced::Task::batch([refresh, feedback]))
        }
        ProjectMessage::FileTreeDuplicateCompleted { project_path, copied_paths, result } => {
            app.file_tree_interaction.file_tree_operation_in_progress = false;
            let current = app.navigation_tabs.project_path.as_ref() == Some(&project_path);
            let changed = result.is_ok() || !copied_paths.is_empty();
            let refresh = if !copied_paths.is_empty() {
                apply_edit(app, project_path, TreeEdit::Copy(&copied_paths))
            } else {
                // Older gateways do not report which sibling name won the collision check.
                refresh_project_tree(app, project_path, false)
            };
            let changes = if current && changed {
                super::basic::handle(app, ProjectMessage::FileManagerRefreshChanges)
                    .unwrap_or_else(iced::Task::none)
            } else {
                iced::Task::none()
            };
            let feedback = match result {
                Ok(()) => app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "已创建副本",
                    vec![],
                ),
                Err(err) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "创建副本失败: %s",
                    vec![err.into()],
                ),
            };
            Some(iced::Task::batch([refresh, changes, feedback]))
        }

        ProjectMessage::FileTreeDeleteConfirmed => Some(batch::delete(app)),
        ProjectMessage::FileTreeDeleteCompleted { project_path, deleted_paths, result } => {
            app.file_tree_interaction.complete_delete(
                app.navigation_tabs.project_path.as_ref() == Some(&project_path),
                &deleted_paths,
            );
            let feedback = match result {
                Ok(()) => app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "已删除",
                    vec![],
                ),
                Err(err) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "删除失败: %s",
                    vec![err.into()],
                ),
            };
            let refresh = if deleted_paths.is_empty() {
                iced::Task::none()
            } else {
                apply_edit(app, project_path, TreeEdit::Delete(&deleted_paths))
            };
            Some(iced::Task::batch([refresh, feedback]))
        }
        _ => None,
    }
}

pub(crate) fn reveal_file(app: &mut App, path: &str) -> iced::Task<Message> {
    let Some(root) = app.navigation_tabs.project_path.clone()
        .filter(|_| app.navigation_tabs.screen == Screen::Project)
    else {
        return iced::Task::none();
    };
    let Some(relative) = relative_to_project(&root, path)
        .filter(|path| path.split('/').all(|part| !matches!(part, "" | "." | "..")))
    else {
        return app.show_localized_toast(ToastKind::Error, "文件树中找不到此文件", vec![]);
    };
    let target = std::path::Path::new(&root).join(&relative).to_string_lossy().into_owned();
    app.file_tree_interaction.collapsed_project_roots.remove(&root);
    for parent in desktop_file_tree::reveal::ancestors(&relative) {
        app.ensure_file_tree_dir_expanded(parent.to_owned());
    }
    let visible = crate::app::components::file_tree::selection::visible_paths(app, &root);
    if !app.file_tree_interaction.select(&root, &target, false, false, &visible) {
        return app.show_localized_toast(ToastKind::Error, "文件树中找不到此文件", vec![]);
    }

    app.file_tree_interaction.close_menu();
    app.file_manager.select_changes(false);
    app.project_find.active_find_results_tab_id = None;
    let reveal_panel = if !crate::app::views::project::work_resources::preview_visible(app)
        || (app.navigation_mode.workspace_mode == WorkspaceMode::Work
            && !app.navigation_workspace.work_show_file_manager)
    {
        crate::app::message::view::update(
            app,
            crate::app::message::ViewMessage::WorkResourceModeSelected(WorkResourceMode::WorkspaceFiles),
        )
    } else {
        iced::Task::none()
    };
    let fields = serde_json::Map::from_iter([
        ("file_manager_show_changes".into(), false.into()),
        ("show_file_manager".into(), true.into()),
        ("file_tree_expanded".into(), serde_json::json!(app.workspace_state.file_tree_expanded)),
    ]);
    iced::Task::batch([
        reveal_panel,
        app.save_desktop_preferences(fields),
        desktop_file_tree::reveal::scroll_to_file(&root, &target).discard(),
    ])
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_terminal_at(app: &mut App, directory: std::path::PathBuf) -> iced::Task<Message> {
    open_terminal_in_pane(app, app.terminal.panes.focused, directory, true)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_terminal_in_pane(
    app: &mut App,
    pane: iced::widget::pane_grid::Pane,
    directory: std::path::PathBuf,
    show_dock: bool,
) -> iced::Task<Message> {
    if !app.terminal.add_terminal_to_pane(pane, Some(directory.clone())) {
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "无法打开终端：%s",
            vec![directory.to_string_lossy().into_owned().into()],
        );
    }
    app.terminal.apply_app_theme(&app.appearance.app_theme);
    if show_dock {
        app.terminal.set_visible(true);
    }
    iced::Task::batch([
        crate::app::message::terminal::reap_retired_task(app),
        crate::app::message::terminal::event::focus_active_terminal(app),
        crate::app::message::terminal::save_panel_visibility(app),
    ])
}

pub(crate) fn append_file_references(app: &mut App, references: String) -> iced::Task<Message> {
    if references.is_empty() {
        return iced::Task::none();
    }
    app.input_suggestions.clear_files();
    let runtime = app.current_session_runtime_mut();
    runtime.input_editor.perform(iced::widget::text_editor::Action::Move(
        iced::widget::text_editor::Motion::DocumentEnd,
    ));
    let needs_separator = runtime.input_editor.text().trim_end_matches('\n')
        .chars().next_back().is_some_and(|last| !last.is_whitespace());
    if needs_separator {
        crate::app::ui::chat::insert_at_cursor(&mut runtime.input_editor, " ");
    }
    crate::app::ui::chat::insert_at_cursor(&mut runtime.input_editor, &references);
    runtime.sync_collaboration();
    if app.session_state.active_session_id.is_none() {
        app.session_state.input_editor = app.current_session_runtime().input_editor;
    }
    app.focus_area = crate::app::FocusArea::None;
    iced::widget::operation::focus(app.session_state.input_editor_id.clone())
}

pub(crate) fn release_tree_drop(app: &mut App) -> iced::Task<Message> {
    move_drop::release(app).unwrap_or_else(iced::Task::none)
}

#[cfg(test)]
#[path = "file_tree_external_drop_tests.rs"]
mod external_drop_tests;
