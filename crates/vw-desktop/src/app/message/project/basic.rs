//! 项目消息的基础处理器模块
//!
//! 本模块负责处理与项目管理相关的各种消息，包括：
//! - 打开文件、文件夹、项目
//! - 文件树导航和展开/折叠
//! - 文件索引管理
//! - Git 变更文件显示
//! - 文件树项添加到聊天
//!
//! 该模块是项目消息处理的核心，协调文件系统操作和 UI 状态更新。

use crate::app::message::project::ProjectMessage;
use crate::app::message::project::helpers::{append_local_attachments, load_project_info_task};
use crate::app::state::{WorkResourceMode, WorkspaceMode};

use crate::app::{App, Message, Screen};
use serde_json::{Map, Value, json};
use std::time::Duration;

fn schedule_file_manager_refresh_tick() -> iced::Task<Message> {
    crate::app::message::after(
        Duration::from_millis(90),
        Message::Project(ProjectMessage::FileManagerRefreshAnimationTick),
    )
}

/// 工作模式下打开变更相关视图时，立刻切到「工作空间文件」并取消聊天独占。
fn reveal_work_workspace_files(app: &mut App) -> Option<iced::Task<Message>> {
    if !matches!(app.navigation_tabs.screen, Screen::Project) || app.navigation_mode.workspace_mode != WorkspaceMode::Work {
        return None;
    }
    let need_reveal = !app.navigation_workspace.work_resources_visible
        || app.navigation_workspace.work_resource_mode != WorkResourceMode::WorkspaceFiles
        || app.navigation_workspace.work_chat_fullscreen
        || app.navigation_workspace.work_chat_half_fullscreen;
    if !need_reveal {
        return None;
    }
    app.navigation_workspace.work_resources_visible = true;
    app.navigation_workspace.work_resource_mode = WorkResourceMode::WorkspaceFiles;
    app.navigation_workspace.work_chat_fullscreen = false;
    app.navigation_workspace.work_chat_half_fullscreen = false;
    Some(iced::Task::done(Message::View(
        crate::app::message::ViewMessage::WorkResourceModeSelected(
            WorkResourceMode::WorkspaceFiles,
        ),
    )))
}

/// 切到文件管理器「更改」页，并展开变更路径上的目录。
fn ensure_file_manager_changes_expanded(
    app: &mut App,
    extra_paths: impl IntoIterator<Item = String>,
) -> iced::Task<Message> {
    app.file_manager.show_file_manager = true;
    let mut fields = Map::from_iter([("show_file_manager".into(), Value::Bool(true))]);
    if !app.file_manager.file_manager_show_changes {
        app.file_manager.file_manager_show_changes = true;
        fields.insert("file_manager_show_changes".into(), Value::Bool(true));
    }
    let mut paths = app.git.git_changed_files.clone();
    paths.extend(extra_paths);
    let keys: Vec<String> = crate::app::components::file_tree::change_list_expand_keys(
        paths.iter().map(String::as_str),
    )
    .into_iter()
    .collect();
    for key in keys {
        app.ensure_file_tree_dir_expanded(key);
    }
    fields.insert("file_tree_expanded".into(), json!(app.workspace_state.file_tree_expanded));
    app.save_desktop_preferences(fields)
}

#[cfg(test)]
#[path = "basic_tests.rs"]
mod basic_tests;

/// 处理项目相关的消息
///
/// 该函数是项目消息的主要分发器，根据不同的消息类型执行相应的操作，
/// 如打开文件/文件夹、管理设计文档、处理文件树交互等。
///
/// # 参数
///
/// * `app` - 应用程序状态的可变引用，用于更新 UI 状态和执行操作
/// * `message` - 要处理的项目消息枚举
///
/// # 返回值
///
/// 返回 `Option<iced::Task<Message>>`：
/// - `Some(task)` - 返回需要执行的异步任务
/// - `None` - 该消息不需要处理或未实现
///
/// # 示例
///
/// ```ignore
/// if let Some(task) = handle(&mut app, ProjectMessage::OpenFolderPressed) {
///     // 执行返回的任务
/// }
/// ```
pub(crate) fn handle(app: &mut App, message: ProjectMessage) -> Option<iced::Task<Message>> {
    if desktop_workspace::basic::handle_input(&mut app.project_input, &mut app.session_state.files, &message) {
        return Some(iced::Task::none());
    }
    match message {
        // 处理"打开文件"按钮点击事件
        // 在非 wasm32 平台上弹出文件选择对话框，选择后打开预览
        ProjectMessage::OpenFilePressed => Some(iced::Task::perform(
            desktop_workspace::basic::pick_file(),
            |opt| {
                if let Some(path) = opt {
                    Message::Preview(crate::app::message::PreviewMessage::Open(path))
                } else {
                    Message::None
                }
            },
        )),
        // 处理"打开文件夹"按钮点击事件
        // 在非 wasm32 平台上弹出文件夹选择对话框，选择后打开项目并建立索引
        ProjectMessage::OpenFolderPressed => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                Some(crate::app::workbench_projects::update(
                    app,
                    crate::app::workbench_projects::Event::Add,
                ))
            }
            #[cfg(target_arch = "wasm32")]
            Some(iced::Task::none())
        }
        // 处理"打开项目"按钮点击事件
        // 如果输入框为空则使用当前目录，否则使用输入的路径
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
            Some(if task_settings::project_path(app) != previous.as_deref() {
                task_settings::active_tab(app).map_or_else(iced::Task::none, |tab| task_settings::load(app, tab))
            } else {
                iced::Task::none()
            })
        }

        ProjectMessage::AttachmentFilesPick => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                Some(iced::Task::perform(
                    desktop_workspace::basic::pick_attachments(),
                    |picked| Message::Project(ProjectMessage::AttachmentFilesPicked(picked)),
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
                // 网关快照可能先于本地缓存读取到达，不能用纯文件列表覆盖目录树。
                if !app.has_file_index(&path) {
                    app.set_file_index(&path, result.files);
                }
            }
            if result.needs_refresh && app.navigation_tabs.project_path.is_some() {
                return Some(crate::app::message::project::helpers::refresh_file_index(app));
            }
            Some(iced::Task::none())
        }
        ProjectMessage::FileTreeSnapshotReady { project_path, snapshot } => {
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
        // 处理文件索引就绪事件
        // 当文件索引构建完成后，将其设置到应用程序状态中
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
        // 处理文件树目录展开/折叠切换事件
        // 切换指定目录的展开状态，并保存到配置中
        ProjectMessage::ToggleTreeDir(dir) => {
            app.toggle_file_tree_dir_expanded(dir);
            // 将展开的目录列表序列化并保存到配置
            Some(app.save_desktop_preference("file_tree_expanded", json!(app.workspace_state.file_tree_expanded)))
        }
        // 处理文件管理器显示模式切换事件
        // 切换文件管理器在"文件浏览"和"Git 变更"模式之间
        ProjectMessage::FileManagerShowChanges(b) => {
            app.file_manager.select_changes(b);
            app.project_find.active_find_results_tab_id = None;
            if app.navigation_tabs.screen == Screen::Project
                && app.navigation_mode.workspace_mode == WorkspaceMode::Code
            {
                app.navigation_panels.show_diff = true;
                app.chat_interaction.chat_panel_half_fullscreen = false;
            }
            if b {
                // 当切换到"变更"模式时，清除活动预览选择，
                // 以便右侧面板可以渲染 Git diff 面板而不是停留在已打开的预览标签页
                app.navigation_tabs.active_preview_path = None;
            }
            let mut fields = Map::from_iter([
                ("file_manager_show_changes".into(), Value::Bool(b)),
                ("show_file_manager".into(), Value::Bool(true)),
            ]);
            let reveal = if b {
                // 工作模式：立刻切到「工作空间文件」，避免变更列表藏在概览/浏览器后面
                let reveal = reveal_work_workspace_files(app);
                // 自动展开包含变更文件的目录（键需带 chg: 前缀，并覆盖每一层祖先）
                for key in crate::app::components::file_tree::change_list_expand_keys(
                    app.git.git_changed_files.iter().map(String::as_str),
                ) {
                    app.ensure_file_tree_dir_expanded(key);
                }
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
            let Some(refresh) = app.file_manager.begin_changes_refresh(app.git.git_changed_files_loading) else {
                return Some(iced::Task::none());
            };
            let mut tasks = vec![iced::Task::done(Message::Git(
                crate::app::message::GitMessage::RefreshGitPanelData,
            ))];
            if refresh.schedule_tick {
                tasks.push(schedule_file_manager_refresh_tick());
            }
            Some(iced::Task::batch(tasks))
        }
        ProjectMessage::FileManagerRefreshFileTree => {
            let Some(refresh) = app.file_manager.begin_tree_refresh() else {
                return Some(iced::Task::none());
            };
            let mut tasks = vec![crate::app::message::project::helpers::refresh_file_index(app)];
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
        // 处理打开 Git 变更文件事件
        // 工作模式先跳到「工作空间文件 → 更改」，目录未展开则立刻展开，再聚焦该变更文件
        ProjectMessage::OpenChangedFile(path) => {
            let mut tasks = Vec::new();
            if let Some(task) = reveal_work_workspace_files(app) {
                tasks.push(task);
            }
            app.project_find.active_find_results_tab_id = None;
            tasks.push(ensure_file_manager_changes_expanded(app, std::iter::once(path.clone())));
            tasks.push(iced::Task::done(Message::Git(crate::app::message::GitMessage::FocusFile(
                path,
            ))));
            Some(iced::Task::batch(tasks))
        }
        // 处理将文件树项添加到聊天的事件
        // 在聊天输入框的光标位置插入文件引用（格式：@相对路径:行号:列号）
        ProjectMessage::FileTreeAddToChat { path, line, column } => {
            if let Some(root) = &app.navigation_tabs.project_path
                && let Some(mention) = desktop_workspace::basic::file_mention(root, &path, line, column)
            {
                // 关闭文件搜索弹窗
                app.input_suggestions.clear_files();
                app.refresh_file_search_cache();
                // 获取当前会话的运行时并插入文件引用
                let runtime = app.current_session_runtime_mut();
                // 将光标移动到文档末尾
                runtime.input_editor.perform(iced::widget::text_editor::Action::Move(
                    iced::widget::text_editor::Motion::DocumentEnd,
                ));
                // 在光标位置插入文件引用
                crate::app::ui::chat::insert_at_cursor(&mut runtime.input_editor, &mention);
                // 如果没有活动会话，同步输入编辑器状态
                if app.session_state.active_session_id.is_none() {
                    let runtime = app.current_session_runtime();
                    app.session_state.input_editor = runtime.input_editor;
                }
                app.focus_area = crate::app::FocusArea::None;
                // 返回聚焦输入框的任务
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
                    Message::Project(ProjectMessage::ProjectBranchesLoaded {
                        project_path: snapshot.project_path,
                        selected_branch: snapshot.selected_branch,
                        branches: snapshot.branches,
                    })
                },
            );
            #[cfg(not(target_arch = "wasm32"))]
            Some(iced::Task::batch(vec![info_task, branch_task]))
        }
        _ => None,
    }
}
