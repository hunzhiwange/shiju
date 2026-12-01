//! 文件树操作消息处理模块
//!
//! 本模块负责处理与项目文件树相关的所有用户交互操作，包括：
//! - 右键菜单的显示与关闭
//! - 文件/文件夹的重命名操作
//! - 拖拽操作的开始与结束
//! - 文件树上下文菜单的各种操作（打开、删除、复制、粘贴等）
//!
//! # 主要功能
//!
//! - **右键菜单管理**：处理文件树项的右键点击事件，控制菜单的显示位置与关闭
//! - **重命名功能**：支持文件和文件夹的重命名，包含名称合法性校验和冲突处理
//! - **拖拽支持**：处理文件/文件夹的拖拽开始和结束事件，支持移动操作
//! - **上下文菜单操作**：
//!   - 打开文件/在文件管理器中显示
//!   - 在终端中打开
//!   - 添加到聊天
//!   - 在文件夹中查找
//!   - 剪切、复制、原地复制、粘贴
//!   - 复制路径（绝对路径和相对路径）
//!   - 重命名和删除
//!
//! # 平台兼容性
//!
//! 部分功能（如重命名、在终端打开、在文件管理器显示）仅在非 WASM 目标平台可用。

use crate::app::message::project::helpers::{
    gateway_copy_path, gateway_delete_path, gateway_duplicate_path, gateway_move_path, now_ms,
    refresh_file_index, refresh_file_index_with_fallback, relative_to_project,
};
use crate::app::message::project::{FileTreeAction, ProjectMessage};
use crate::app::{
    App, AppTab, Message, Screen,
    state::{FileTreeClipboardMode, ToastKind},
};
use desktop_file_tree::inline_rename::CREATE_INPUT_ID;
use desktop_workspace::operations::Operation;
#[path = "file_tree_batch.rs"]
mod batch;
#[path = "file_tree_external_drop.rs"]
mod external_drop;
#[path = "file_tree_move_drop.rs"]
mod move_drop;

use desktop_workspace::file_tree::{is_directory_path, path_display_name, replace_path_prefix};
use iced::Point;
use vw_api_file::file::FileNodeKind;

#[cfg(test)]
#[path = "file_tree_tests.rs"]
mod file_tree_tests;

///
/// 该函数是文件树消息的中央处理器，根据不同的消息类型执行相应的操作，
/// 并返回可选的 Iced Task 用于执行异步命令或 UI 更新。
///
/// # 参数
///
/// - `app`: 可变引用到应用状态，用于读取和修改文件树相关的状态
/// - `message`: 要处理的项目消息，包含具体的操作类型和参数
///
/// # 返回值
///
/// 返回 `Option<iced::Task<Message>>`：
/// - `Some(Task)`：包含需要执行的 Iced 任务（如刷新文件索引、剪贴板操作等）
/// - `None`：表示该消息不在此处理器中处理，应交由其他处理器
///
/// # 处理的消息类型
///
/// - `FileTreeRightClicked`：右键点击文件树项，显示上下文菜单
/// - `FileTreeMenuClose`：关闭文件树上下文菜单
/// - `FileTreeRenameChanged`：重命名输入框内容变化
/// - `FileTreeRenameCancel`：取消重命名操作
/// - `FileTreeDragStart`：开始拖拽文件/文件夹
/// - `FileTreeDragEnd`：结束拖拽操作，准备放置
/// - `FileTreeRenameSave`：保存重命名结果
/// - `FileTreeAction`：执行文件树上下文菜单操作
///
/// # 示例
///
/// ```ignore
/// // 在消息处理循环中调用
/// if let Some(task) = handle(&mut app, message) {
///     return Some(task);
/// }
/// ```
pub(crate) fn handle(app: &mut App, message: ProjectMessage) -> Option<iced::Task<Message>> {
    #[cfg(not(target_arch = "wasm32"))]
    if app.navigation_tabs.screen == Screen::GitWorkbench
        && matches!(&message, ProjectMessage::FileTreeRenameCancel)
    {
        app.git_workbench.cancel_file_rename();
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
        // 处理右键点击事件：记录点击位置、源和坐标，用于显示上下文菜单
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

        // 结束拖拽：将拖拽中的文件转移到待放置状态，清空拖拽状态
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
            let refresh_root = root.clone();
            Some(iced::Task::perform(
                async move {
                    batch::execute(operation).await?;
                    Ok(refresh_file_index_with_fallback(&refresh_root).await)
                },
                move |result| {
                    Message::Project(ProjectMessage::FileTreeCreateCompleted {
                        project_path: root.clone(),
                        path: path.clone(),
                        kind: kind.clone(),
                        result,
                    })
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
                Ok(snapshot) => {
                    let refresh = super::basic::handle(
                        app,
                        ProjectMessage::FileTreeSnapshotReady { project_path, snapshot },
                    )
                    .unwrap_or_else(iced::Task::none);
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
        // 保存重命名结果：执行文件/文件夹重命名操作
        ProjectMessage::FileTreeRenameSave => {
            let rename = match app
                .file_tree_interaction
                .prepare_rename(app.navigation_tabs.project_path.as_deref(), &app.session_state.files)
            {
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
            let old_path_for_task = old_path.clone();
            let old_path_for_msg = old_path.clone();
            Some(iced::Task::perform(
                async move {
                    gateway_move_path(&project_path, &old_path_for_task, &new_path)
                        .await
                        .map(|_| new_path.clone())
                },
                move |result| {
                    Message::Project(ProjectMessage::FileTreeRenameCompleted {
                        old_path: old_path_for_msg.clone(),
                        result,
                    })
                },
            ))
        }
        ProjectMessage::FileTreeRenameCompleted { old_path, result } => {
            match result {
                Ok(new_path) => {
                    for tab in &mut app.navigation_tabs.preview_tabs {
                        if let Some(updated) = replace_path_prefix(&tab.path, &old_path, &new_path)
                        {
                            tab.path = updated;
                        }
                    }
                    if let Some(active) = app.navigation_tabs.active_preview_path.clone()
                        && let Some(updated) = replace_path_prefix(&active, &old_path, &new_path)
                    {
                        app.navigation_tabs.active_preview_path = Some(updated);
                    }
                    return Some(iced::Task::batch(vec![
                        refresh_file_index(app),
                        app.show_localized_toast(
                            crate::app::state::ToastKind::Success,
                            "已重命名为 %s",
                            vec![path_display_name(&new_path).into()],
                        ),
                    ]));
                }
                Err(err) => {
                    app.set_localized_input_error(
                        crate::app::i18n::input::ErrorField::General,
                        "重命名失败: %s",
                        vec![err.into()],
                    );
                }
            }
            Some(refresh_file_index(app))
        }
        // 处理文件树上下文菜单操作
        // 首先获取菜单操作的目标路径，如果没有则直接返回
        ProjectMessage::FileTreeAction(action) => {
            if app.file_tree_interaction.file_tree_operation_in_progress
                && matches!(
                    action,
                    FileTreeAction::Create(_)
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

            // 清空菜单相关状态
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
                // 打开文件：发送预览消息打开文件
                FileTreeAction::Open => {
                    return Some(iced::Task::done(Message::Preview(
                        crate::app::message::PreviewMessage::Open(path),
                    )));
                }
                // 由数据网关所在主机定位文件，桌面与 WASM 共用同一入口。
                FileTreeAction::RevealInFinder => {
                    return Some(iced::Task::done(Message::View(
                        crate::app::message::ViewMessage::OpenPathInFinder(path),
                    )));
                }
                // 在终端中打开：在该目录下打开新的终端标签页
                // 该操作在 WASM 目标平台不可用
                FileTreeAction::OpenInTerminal => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let target = std::path::Path::new(&path);
                        // 确定要打开终端的目录（如果是文件则使用其父目录）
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
                // 添加到聊天：将文件路径以 @引用 的形式插入到聊天输入框
                FileTreeAction::AddToChat => {
                    // 获取项目根目录并计算相对路径
                    if let Some(root) = &app.navigation_tabs.project_path {
                        let references = paths
                            .iter()
                            .filter_map(|path| relative_to_project(root, path))
                            .map(|path| format!("@{path} "))
                            .collect::<String>();
                        return Some(append_file_references(app, references));
                    }
                }
                // 在文件夹中查找：创建新的查找标签页并打开查找界面
                FileTreeAction::FindInFolder => {
                    // 生成唯一的标签页 ID
                    let tab_id = format!("{}", now_ms());

                    app.project_find.open_scope(path, tab_id.clone());

                    // 显示文件管理器面板
                    app.file_manager.show_file_manager = true;

                    // 创建并打开查找结果标签页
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

                    // 切换到新创建的查找标签页
                    app.navigation_tabs.active_tab_id = Some(open_tab_id);
                    app.navigation_tabs.screen = Screen::Project;
                    return Some(app.save_desktop_preference(
                        "show_file_manager",
                        serde_json::Value::Bool(true),
                    ));
                }
                // 剪切：将文件/文件夹路径保存到剪贴板，模式为剪切
                FileTreeAction::Cut => {
                    app.file_tree_interaction.set_clipboard(FileTreeClipboardMode::Cut, paths);
                    return Some(app.show_localized_toast(
                        crate::app::state::ToastKind::Success,
                        "已剪切到文件树剪贴板",
                        vec![],
                    ));
                }
                // 复制：将文件/文件夹路径保存到剪贴板，模式为复制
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
                // 粘贴到第一项对应目录，按快照处理整个剪贴板。
                FileTreeAction::Paste => {
                    return Some(batch::paste(app, &path));
                }
                FileTreeAction::CopyPath => {
                    return Some(
                        iced::clipboard::write(paths.join("\n")).map(|_: ()| Message::None),
                    );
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
            completed_sources,
            result,
        } => {
            app.file_tree_interaction.complete_paste(clipboard, &completed_sources);
            let refresh = if app.navigation_tabs.project_path.as_ref() == Some(&project_path) {
                refresh_file_index(app)
            } else {
                iced::Task::none()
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
        ProjectMessage::FileTreeDuplicateCompleted { project_path, result } => {
            app.file_tree_interaction.file_tree_operation_in_progress = false;
            let refresh =
                if app.navigation_tabs.project_path.as_deref() == Some(project_path.as_str()) {
                    refresh_file_index(app)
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
            Some(iced::Task::batch([refresh, feedback]))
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
            let refresh = if app.navigation_tabs.project_path.as_ref() == Some(&project_path) {
                refresh_file_index(app)
            } else {
                iced::Task::none()
            };
            Some(iced::Task::batch([refresh, feedback]))
        }
        // 其他消息类型不在此处理器中处理
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_terminal_at(app: &mut App, directory: std::path::PathBuf) -> iced::Task<Message> {
    if !app.terminal.add_terminal(Some(directory.clone())) {
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "无法打开终端：%s",
            vec![directory.to_string_lossy().into_owned().into()],
        );
    }
    app.terminal.apply_app_theme(&app.appearance.app_theme);
    app.terminal.is_visible = true;
    iced::Task::batch([
        crate::app::message::terminal::reap_retired_task(app),
        crate::app::message::terminal::event::focus_active_terminal(app),
        app.save_desktop_preference("show_terminal", serde_json::Value::Bool(true)),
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
    if app.session_state.active_session_id.is_none() {
        app.session_state.input_editor = app.current_session_runtime().input_editor;
    }
    app.focus_area = crate::app::FocusArea::None;
    iced::widget::operation::focus(app.session_state.input_editor_id.clone())
}

/// Consume the same tree release used by the source widget and global subscription.
pub(crate) fn release_tree_drop(app: &mut App) -> iced::Task<Message> {
    move_drop::release(app).unwrap_or_else(iced::Task::none)
}

#[cfg(test)]
#[path = "file_tree_external_drop_tests.rs"]
mod external_drop_tests;
