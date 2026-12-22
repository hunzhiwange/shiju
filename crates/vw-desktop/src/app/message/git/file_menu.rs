use super::{GitMessage, Source};
use crate::app::{
    App, Message, components::chat_panel::file_menu as menu,
    message::chat::input::file_menu as files, state::ToastKind,
};
use desktop_git_ui::{git_panel::utils::FileStatus, state::State};
use desktop_session::message::chat::input::context_menus::{FileMenu, FileMenuAction as Action};
use iced::{Element, Task, widget::Space};

fn root(app: &App, source: Source) -> Option<String> {
    // Prefer the checkout that supplied the visible diff, including linked worktrees.
    let state = match source {
        Source::Inline => &app.git,
        #[cfg(not(target_arch = "wasm32"))]
        Source::Workbench(_) => &app.git_workbench.git,
    };
    let loaded = if state.diff_read_only() {
        &state.git_repository.repo_path
    } else {
        &state.git_diff_file_metas_repo_path
    };
    loaded.clone().or_else(|| source.context_path(app))
}

pub(super) fn anchor(app: &mut App, source: Source) {
    app.session_state.chat_context_menu.close();
    let point = app.cursor_position;
    let root = root(app, source);
    let state = source.state_mut(app);
    state.file_menu_anchor = root.map(|root| (root, point));
    state.git_diff_file_menu = None;
    state.git_repository.file_menu = None;
    state.git_diff_context_menu = None;
}

fn target(state: &State) -> Option<(&str, Option<usize>)> {
    if state.diff_read_only() {
        let history = &state.git_repository;
        let index = history.file_menu?;
        let file = history.detail.as_ref()?.files.get(index)?;
        Some((&file.path, Some(index)))
    } else {
        Some((&state.git_diff_file_menu.as_ref()?.file, None))
    }
}

pub(crate) fn overlay<'a>(
    app: &App,
    state: &State,
    source: Source,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let active = target(state)
        .zip(state.file_menu_anchor.as_ref())
        .filter(|(_, (directory, _))| root(app, source).as_ref() == Some(directory));
    let (menu, point, close) = match active {
        Some(((path, index), (_, point))) => {
            let rollback = index
                .is_none()
                .then(|| source.message(GitMessage::RevertDiffFile(path.to_owned())));
            let menu = menu::view(
                app,
                |action| source.message(GitMessage::DiffFileAction(action)),
                rollback,
            );
            let close = if index.is_some() {
                GitMessage::CloseHistoryFileMenu
            } else {
                GitMessage::CloseDiffFileMenu
            };
            (menu, Some((point.x, point.y)), source.message(close))
        }
        None => (Space::new().into(), None, Message::None),
    };
    desktop_chat_view::panel::context_menu_overlay(content, menu, point.is_some(), point, close)
}

pub(super) fn apply(app: &mut App, source: Source, action: Action) -> Task<Message> {
    let state = source.state_mut(app);
    let Some((path, index)) = target(state) else { return Task::none() };
    let path = path.to_owned();
    state.git_diff_file_menu = None;
    state.git_repository.file_menu = None;
    let Some((directory, _)) = state.file_menu_anchor.take() else { return Task::none() };
    if root(app, source).as_deref() != Some(directory.as_str()) {
        return Task::none();
    }
    let client = source.client(app);
    if client.is_err() {
        return app.show_localized_toast(ToastKind::Error, "网关已切换，请刷新项目列表", vec![]);
    }
    if action == Action::Preview {
        let message = match index {
            Some(index) => GitMessage::PreviewHistoryFile(index),
            None => GitMessage::PreviewDiffFile(path),
        };
        return super::update_from(app, source, message);
    }
    if matches!(action, Action::OpenEditor | Action::CopyContents | Action::SaveAs) {
        let state = source.state_mut(app);
        let selected = state.git_repository.selected.clone();
        // Never substitute the working copy for a selected commit or a deleted file.
        let snapshot = if let Some(index) = index {
            let file =
                state.git_repository.detail.as_ref().and_then(|detail| detail.files.get(index));
            Some(file.and_then(|file| {
                if matches!(file.status, vw_api_git::GitFileStatus::Deleted) {
                    file.old_content.as_ref()
                } else {
                    file.new_content.as_ref()
                }
            }))
        } else if state
            .git_diff_file_metas
            .iter()
            .any(|meta| meta.path == path && meta.status == FileStatus::Deleted)
        {
            Some(state.git_diff_contents.get(&path).map(|(before, _)| before))
        } else {
            None
        }
        .map(|content| content.cloned());
        if let Some(snapshot) = snapshot {
            let Some(text) = snapshot else {
                return app.show_localized_toast(ToastKind::Error, "文件内容暂不可用", vec![]);
            };
            return match action {
                Action::OpenEditor => {
                    let name = std::path::Path::new(&path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let (key, title) = if index.is_some() {
                        let sha = selected.as_deref().unwrap_or_default();
                        let short: String = sha.chars().take(8).collect();
                        (
                            format!("git-history://{directory}/{sha}/{path}"),
                            format!("{name} @ {short}"),
                        )
                    } else {
                        (format!("git-deleted://{directory}/{path}"), name.into_owned())
                    };
                    crate::app::message::preview::snapshot::open_standalone(
                        app, key, path, title, text,
                    )
                }
                Action::CopyContents => iced::clipboard::write(text),
                Action::SaveAs => files::save_snapshot(app, path, text),
                _ => unreachable!(),
            };
        }
    }
    if action == Action::OpenEditor {
        let absolute = std::path::Path::new(&directory).join(&path).to_string_lossy().into_owned();
        return crate::app::message::preview::tab::open_standalone(
            app,
            absolute,
            None,
            None,
            Some(directory),
        );
    }
    if action == Action::AddToChat {
        let absolute = std::path::Path::new(&directory).join(&path).to_string_lossy().into_owned();
        #[cfg(not(target_arch = "wasm32"))]
        if !source.is_inline() {
            return crate::app::git_workbench::add_to_chat(app, &directory, vec![absolute]);
        }
        // A different Git checkout can be selected alongside the active conversation.
        let directory = app.chat_file_directory().unwrap_or(&directory).to_owned();
        return files::execute(
            app,
            FileMenu { directory, path: absolute, github_commit: None },
            action,
            client,
        );
    }
    let github_commit = if index.is_some() && action == Action::GitHub {
        let Some(commit) = source.state_mut(app).git_repository.selected.clone() else {
            return app.show_localized_toast(
                ToastKind::Error,
                "当前提交中没有可打开的 GitHub 文件",
                vec![],
            );
        };
        Some(commit)
    } else {
        None
    };
    files::execute(app, FileMenu { directory, path, github_commit }, action, client)
}

#[cfg(test)]
#[path = "file_menu_tests.rs"]
mod tests;
