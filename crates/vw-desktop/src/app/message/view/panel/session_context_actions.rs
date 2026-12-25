use std::path::PathBuf;

use crate::app::message::{ProjectMessage, ViewMessage};
use crate::app::state::ToastKind;
use crate::app::{App, Message, models};
use desktop_workspace::views::modals::create_project::{
    CreateProjectModalState, create_project_name_input_id,
};
use desktop_workspace::views::project::components::sessions_panel::SessionForkMode;
use desktop_workspace::views::project::layout::work_sidebar::project_label;
use iced::Task;

pub(crate) fn sanitize_export_filename(title: &str) -> String {
    let trimmed = title.trim();
    let base: String = trimmed
        .chars()
        .map(|ch| {
            if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0')
                || ch.is_control()
            {
                '-'
            } else {
                ch
            }
        })
        .collect();
    let collapsed = base.trim_matches([' ', '.', '-']);
    if collapsed.is_empty() {
        "chat-transcript".to_owned()
    } else {
        collapsed.chars().take(80).collect()
    }
}

pub(crate) fn format_session_markdown(
    title: &str,
    directory: &str,
    messages: &[models::ChatMessage],
) -> String {
    let heading = if title.trim().is_empty() { "会话记录" } else { title.trim() };
    let mut out = format!("# {heading}\n");
    if !directory.trim().is_empty() {
        out.push_str(&format!("\n- 工作目录: `{}`\n", directory.trim()));
    }
    for msg in messages {
        let role_header = match msg.role {
            models::ChatRole::User => "User".to_owned(),
            models::ChatRole::Assistant => match msg.model.as_deref().filter(|m| !m.is_empty()) {
                Some(model) => format!("Assistant ({model})"),
                None => "Assistant".to_owned(),
            },
            models::ChatRole::System => "System".to_owned(),
            models::ChatRole::Developer => "Developer".to_owned(),
            models::ChatRole::Tool => "Tool".to_owned(),
        };
        let body = msg.content.trim();
        if body.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {role_header}\n\n{body}\n"));
    }
    out
}

fn find_known_session<'a>(app: &'a App, session_id: &str) -> Option<&'a session_info::Info> {
    app.session_state
        .sessions
        .iter()
        .chain(app.workspace_state.project_sessions.values().flatten())
        .find(|s| s.id == session_id)
}

fn find_owner_project_path(app: &App, session_id: &str) -> Option<String> {
    for path in &app.workspace_state.recent_projects {
        if app
            .workspace_state
            .project_sessions
            .get(path)
            .is_some_and(|list| list.iter().any(|s| s.id == session_id))
        {
            return Some(path.clone());
        }
    }
    app.workspace_state
        .project_sessions
        .iter()
        .find(|(_, list)| list.iter().any(|s| s.id == session_id))
        .map(|(path, _)| path.clone())
}

fn cached_messages_for_markdown(app: &App, session_id: &str) -> Option<Vec<models::ChatMessage>> {
    if app.session_state.active_session_id.as_deref() == Some(session_id)
        && !app.chat_view.chat.is_empty()
    {
        return Some(app.chat_view.chat.clone());
    }
    app.cached_chat_messages(session_id).filter(|msgs| !msgs.is_empty()).map(|msgs| msgs.to_vec())
}

async fn resolve_markdown_transcript(
    session_id: String,
    directory: String,
    fallback_title: String,
    cached: Option<Vec<models::ChatMessage>>,
) -> Result<(String, String), String> {
    if let Some(messages) = cached {
        let md = format_session_markdown(&fallback_title, &directory, &messages);
        return Ok((fallback_title, md));
    }
    let client = crate::app::gateway_client().map_err(|err| err.to_string())?;
    let gateway = gateway_session::GatewaySessionClient::new(client.transport().clone());
    let dir_opt = (!directory.trim().is_empty()).then_some(directory.as_str());
    if let Ok(Some(ui_session)) = gateway.session_ui_get(&session_id, dir_opt).await {
        let title = if ui_session.title.trim().is_empty() {
            fallback_title
        } else {
            ui_session.title.clone()
        };
        let md = format_session_markdown(&title, &directory, &ui_session.messages);
        return Ok((title, md));
    }
    let raw_messages: Vec<message_types::WithParts> =
        gateway.session_messages(&session_id, dir_opt).await?;
    let (messages, _) =
        desktop_workspace::project_message::session::lifecycle::loaded_chat_from_gateway_messages(
            raw_messages,
            crate::app::components::chat_panel::message_view::COMPACTION_COMPLETED_TEXT,
        );
    let md = format_session_markdown(&fallback_title, &directory, &messages);
    Ok((fallback_title, md))
}

fn close_session_context_menus(app: &mut App) {
    app.workspace_state.session_menu_id = None;
    app.workspace_state.session_menu_anchor = None;
    app.navigation_sidebar.custom_section_menu = None;
    app.workspace_state.project_tools_menu_path = None;
}

fn default_parent_directory(app: &App) -> String {
    if let Some(active) = app.navigation_tabs.project_path.as_deref()
        && let Some(parent) = std::path::Path::new(active).parent()
        && !parent.as_os_str().is_empty()
    {
        return parent.to_string_lossy().into_owned();
    }
    if let Some(first) = app.workspace_state.recent_projects.first()
        && let Some(parent) = std::path::Path::new(first).parent()
        && !parent.as_os_str().is_empty()
    {
        return parent.to_string_lossy().into_owned();
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(user_dirs) = directories::UserDirs::new() {
        return user_dirs.home_dir().to_string_lossy().into_owned();
    }
    String::new()
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_secondary_window(project: Option<&str>, session: Option<&str>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--new-window");
    if let Some(proj) = project.filter(|p| !p.trim().is_empty()) {
        cmd.arg("--open-project").arg(proj);
    }
    if let Some(sid) = session.filter(|s| !s.trim().is_empty()) {
        cmd.arg("--open-session").arg(sid);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn().map(|_| ()).map_err(|err| err.to_string())
}

pub(super) fn open_create_project_modal(app: &mut App) -> Task<Message> {
    close_session_context_menus(app);
    let parent = default_parent_directory(app);
    app.navigation_sidebar.create_project_modal = Some(CreateProjectModalState::new(parent));
    iced::widget::operation::focus(create_project_name_input_id())
}

pub(super) fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    match message {
        ViewMessage::OpenNewWindow => {
            close_session_context_menus(app);
            #[cfg(not(target_arch = "wasm32"))]
            if let Err(err) = spawn_secondary_window(None, None) {
                return app.show_localized_toast(
                    ToastKind::Error,
                    "无法打开新窗口：%s",
                    vec![err.into()],
                );
            }
            Task::none()
        }
        ViewMessage::OpenSessionInNewWindow { session_id, directory } => {
            close_session_context_menus(app);
            #[cfg(not(target_arch = "wasm32"))]
            {
                let project =
                    find_owner_project_path(app, &session_id).unwrap_or_else(|| directory.clone());
                if let Err(err) = spawn_secondary_window(Some(&project), Some(&session_id)) {
                    return app.show_localized_toast(
                        ToastKind::Error,
                        "无法打开新窗口：%s",
                        vec![err.into()],
                    );
                }
            }
            #[cfg(target_arch = "wasm32")]
            let _ = (session_id, directory);
            Task::none()
        }
        ViewMessage::CopySessionDirectory(directory) => {
            close_session_context_menus(app);
            if directory.trim().is_empty() {
                return Task::none();
            }
            let toast = app.show_localized_toast(ToastKind::Success, "已复制工作目录", vec![]);
            Task::batch([iced::clipboard::write(directory).map(|_: ()| Message::CopyDone), toast])
        }
        ViewMessage::CopySessionMarkdown { session_id, directory } => {
            close_session_context_menus(app);
            let title = find_known_session(app, &session_id)
                .map(|s| crate::app::i18n::other::session_title(app, &session_id, &s.title))
                .unwrap_or_default();
            let cached = cached_messages_for_markdown(app, &session_id);
            Task::perform(
                async move {
                    resolve_markdown_transcript(session_id, directory, title, cached)
                        .await
                        .map(|(_, md)| md)
                },
                |res| Message::View(ViewMessage::SessionMarkdownCopyLoaded(res)),
            )
        }
        ViewMessage::SessionMarkdownCopyLoaded(result) => match result {
            Ok(markdown) => {
                let toast =
                    app.show_localized_toast(ToastKind::Success, "已复制为 Markdown", vec![]);
                Task::batch([
                    iced::clipboard::write(markdown).map(|_: ()| Message::CopyDone),
                    toast,
                ])
            }
            Err(error) => {
                app.show_localized_toast(ToastKind::Error, "复制会话失败：%s", vec![error.into()])
            }
        },
        ViewMessage::ShareSession { session_id, directory } => {
            close_session_context_menus(app);
            let title = find_known_session(app, &session_id)
                .map(|s| crate::app::i18n::other::session_title(app, &session_id, &s.title))
                .unwrap_or_default();
            let cached = cached_messages_for_markdown(app, &session_id);
            Task::perform(
                async move {
                    let (resolved_title, markdown) =
                        resolve_markdown_transcript(session_id, directory, title, cached).await?;
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let filename = format!("{}.md", sanitize_export_filename(&resolved_title));
                        let Some(handle) = rfd::AsyncFileDialog::new()
                            .set_file_name(&filename)
                            .add_filter("Markdown", &["md"])
                            .save_file()
                            .await
                        else {
                            return Ok(false);
                        };
                        std::fs::write(handle.path(), markdown.as_bytes())
                            .map_err(|err| err.to_string())?;
                        Ok(true)
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        let _ = (resolved_title, markdown);
                        Ok(false)
                    }
                },
                |res| Message::View(ViewMessage::SessionShareFinished(res)),
            )
        }
        ViewMessage::SessionShareFinished(result) => match result {
            Ok(true) => app.show_localized_toast(ToastKind::Success, "已导出会话记录", vec![]),
            Ok(false) => Task::none(),
            Err(error) => {
                app.show_localized_toast(ToastKind::Error, "导出会话失败：%s", vec![error.into()])
            }
        },
        ViewMessage::ToggleSessionUnread { session_id, unread } => {
            close_session_context_menus(app);
            if unread {
                app.get_session_runtime_mut(&session_id).has_unseen_success = true;
            } else {
                app.mark_session_viewed(&session_id);
            }
            Task::none()
        }
        ViewMessage::MoveSessionToProject { session_id, source_directory, target_directory } => {
            close_session_context_menus(app);
            if target_directory.trim().is_empty() {
                return Task::none();
            }
            let old_project_id = find_known_session(app, &session_id)
                .map(|s| s.project_id.clone())
                .unwrap_or_default();
            let sid = session_id.clone();
            let target_dir = target_directory.clone();
            Task::perform(
                async move {
                    let client = crate::app::gateway_client().map_err(|err| err.to_string())?;
                    let dir_opt =
                        (!source_directory.trim().is_empty()).then_some(source_directory.as_str());
                    gateway_session::GatewaySessionClient::new(client.transport().clone())
                        .session_update::<session_info::Info>(
                            &sid,
                            dir_opt,
                            &vw_api_session::GatewaySessionPatchBody {
                                directory: Some(target_dir),
                                ..Default::default()
                            },
                        )
                        .await
                },
                move |result| {
                    Message::View(ViewMessage::SessionMovedToProjectFinished {
                        session_id,
                        old_project_id,
                        target_directory,
                        result,
                    })
                },
            )
        }
        ViewMessage::SessionMovedToProjectFinished {
            session_id,
            old_project_id,
            target_directory,
            result,
        } => match result {
            Ok(updated) => {
                for list in app.workspace_state.project_sessions.values_mut() {
                    list.retain(|s| s.id != session_id);
                }
                app.session_state.sessions.retain(|s| s.id != session_id);

                let dst_list = app
                    .workspace_state
                    .project_sessions
                    .entry(target_directory.clone())
                    .or_default();
                dst_list.insert(0, updated.clone());
                if app.navigation_tabs.project_path.as_deref() == Some(target_directory.as_str()) {
                    app.session_state.sessions.insert(0, updated.clone());
                }

                let mut tasks = Vec::new();
                if !old_project_id.is_empty()
                    && old_project_id != updated.project_id
                    && app
                        .session_ui_projection
                        .pinned
                        .contains(&(old_project_id.clone(), session_id.clone()))
                {
                    app.session_ui_projection
                        .apply_pin((old_project_id.clone(), session_id.clone()), false);
                    app.session_ui_projection
                        .apply_pin((updated.project_id.clone(), session_id.clone()), true);
                    tasks.push(app.set_session_pin(old_project_id, session_id.clone(), false));
                    tasks.push(app.set_session_pin(
                        updated.project_id.clone(),
                        session_id.clone(),
                        true,
                    ));
                }

                if app.session_state.active_session_id.as_deref() == Some(session_id.as_str())
                    && app.navigation_tabs.project_path.as_deref()
                        != Some(target_directory.as_str())
                {
                    tasks.push(Task::done(Message::Project(
                        ProjectMessage::OpenProjectSessionPressed(
                            updated.directory.clone(),
                            updated.id.clone(),
                        ),
                    )));
                }

                let label = project_label(
                    &app.workspace_state.recent_projects,
                    &app.workspace_state.recent_projects_edits,
                    &target_directory,
                );
                tasks.push(app.show_localized_toast(
                    ToastKind::Success,
                    "已移动会话至「%s」",
                    vec![label.into()],
                ));
                Task::batch(tasks)
            }
            Err(error) => {
                app.show_localized_toast(ToastKind::Error, "移动会话失败：%s", vec![error.into()])
            }
        },
        ViewMessage::ForkSessionFromMenu { session_id, directory, mode } => {
            close_session_context_menus(app);
            let owner_project_path =
                find_owner_project_path(app, &session_id).unwrap_or_else(|| directory.clone());
            Task::perform(
                async move {
                    let client = crate::app::gateway_client().map_err(|err| err.to_string())?;
                    let dir_opt = (!directory.trim().is_empty()).then_some(directory.as_str());
                    let target = match mode {
                        SessionForkMode::Local => {
                            vw_api_session::GatewaySessionForkTarget::SameDirectory
                        }
                        SessionForkMode::NewWorktree => {
                            vw_api_session::GatewaySessionForkTarget::Worktree { name: None }
                        }
                    };
                    gateway_session::GatewaySessionClient::new(client.transport().clone())
                        .session_fork::<session_info::Info>(
                            &session_id,
                            dir_opt,
                            &Some(vw_api_session::GatewaySessionForkBody {
                                target: Some(target),
                                ..Default::default()
                            }),
                        )
                        .await
                },
                move |result| {
                    Message::View(ViewMessage::SessionForkFromMenuFinished {
                        owner_project_path,
                        result,
                    })
                },
            )
        }
        ViewMessage::SessionForkFromMenuFinished { owner_project_path, result } => match result {
            Ok(info) => {
                let target_project = if owner_project_path.trim().is_empty() {
                    info.directory.clone()
                } else {
                    owner_project_path
                };
                desktop_workspace::project_message::session::lifecycle::cache_project_session(
                    &mut app.session_state.sessions,
                    &mut app.workspace_state.project_sessions,
                    target_project,
                    info.clone(),
                );
                Task::done(Message::Project(ProjectMessage::OpenProjectSessionPressed(
                    info.directory,
                    info.id,
                )))
            }
            Err(error) => {
                app.show_localized_toast(ToastKind::Error, "分叉会话失败：%s", vec![error.into()])
            }
        },
        ViewMessage::OpenCreateProjectModal => open_create_project_modal(app),
        ViewMessage::CreateProjectNameChanged(name) => {
            if let Some(modal) = app.navigation_sidebar.create_project_modal.as_mut() {
                modal.name = name;
                modal.error = None;
            }
            Task::none()
        }
        ViewMessage::CreateProjectParentChanged(parent) => {
            if let Some(modal) = app.navigation_sidebar.create_project_modal.as_mut() {
                modal.parent_directory = parent;
                modal.error = None;
            }
            Task::none()
        }
        ViewMessage::CreateProjectInitGitToggled(checked) => {
            if let Some(modal) = app.navigation_sidebar.create_project_modal.as_mut() {
                modal.init_git = checked;
            }
            Task::none()
        }
        ViewMessage::CreateProjectBrowseParent => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let start_dir = app
                    .navigation_sidebar
                    .create_project_modal
                    .as_ref()
                    .map(|m| PathBuf::from(m.parent_directory.trim()))
                    .filter(|p| p.is_dir());
                return Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new();
                        if let Some(dir) = start_dir {
                            dialog = dialog.set_directory(dir);
                        }
                        dialog
                            .pick_folder()
                            .await
                            .and_then(|f| f.path().to_str().map(str::to_owned))
                    },
                    |picked| Message::View(ViewMessage::CreateProjectParentPicked(picked)),
                );
            }
            #[cfg(target_arch = "wasm32")]
            Task::none()
        }
        ViewMessage::CreateProjectParentPicked(picked) => {
            if let Some(dir) = picked
                && let Some(modal) = app.navigation_sidebar.create_project_modal.as_mut()
            {
                modal.parent_directory = dir;
                modal.error = None;
            }
            Task::none()
        }
        ViewMessage::CreateProjectOpenExistingFolder => {
            app.navigation_sidebar.create_project_modal = None;
            Task::done(Message::Project(ProjectMessage::OpenFolderPressed))
        }
        ViewMessage::CreateProjectCancelled => {
            if app.navigation_sidebar.create_project_modal.as_ref().is_none_or(|m| !m.creating) {
                app.navigation_sidebar.create_project_modal = None;
            }
            Task::none()
        }
        ViewMessage::CreateProjectSubmitted => {
            let Some(modal) = app.navigation_sidebar.create_project_modal.as_mut() else {
                return Task::none();
            };
            if modal.creating {
                return Task::none();
            }
            let Some(target_path) = modal.resolved_target_path() else {
                return Task::none();
            };
            let init_git = modal.init_git;
            modal.creating = true;
            modal.error = None;
            Task::perform(
                async move { create_project_directory_on_disk(target_path, init_git) },
                |res| Message::View(ViewMessage::CreateProjectFinished(res)),
            )
        }
        ViewMessage::CreateProjectFinished(result) => match result {
            Ok(created_dir) => {
                app.navigation_sidebar.create_project_modal = None;
                #[cfg(not(target_arch = "wasm32"))]
                return crate::app::workbench_projects::open_directory(app, created_dir);
                #[cfg(target_arch = "wasm32")]
                return app.open_project_and_index(created_dir);
            }
            Err(error) => {
                if let Some(modal) = app.navigation_sidebar.create_project_modal.as_mut() {
                    modal.creating = false;
                    modal.error = Some(error.clone());
                }
                app.show_localized_toast(ToastKind::Error, "创建项目失败：%s", vec![error.into()])
            }
        },
        _ => Task::none(),
    }
}

pub(crate) fn create_project_directory_on_disk(
    target_path: PathBuf,
    init_git: bool,
) -> Result<String, String> {
    let parent = target_path.parent().ok_or_else(|| "Invalid parent directory".to_owned())?;
    if !parent.is_dir() {
        return Err(format!("Parent directory does not exist: {}", parent.display()));
    }
    std::fs::create_dir_all(&target_path).map_err(|err| err.to_string())?;
    #[cfg(not(target_arch = "wasm32"))]
    if init_git && !target_path.join(".git").exists() {
        let _ = std::process::Command::new("git")
            .arg("init")
            .current_dir(&target_path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(target_arch = "wasm32")]
    let _ = init_git;
    target_path
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| "Project path is not valid UTF-8".to_owned())
}

#[cfg(test)]
#[path = "session_context_actions_tests.rs"]
mod tests;
