use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use crate::app::{App, Message, cli_workbench, config, state::ToastKind};
use iced::Task;
use iced::widget::{Id, pane_grid::Pane};

pub(super) fn open(app: &mut App, instance: &Id, pane: Pane, paths: &[PathBuf]) -> Task<Message> {
    app.file_tree_interaction.clear_drag();
    let panes = &app.terminal.panes;
    if &panes.instance != instance
        || panes.grid.get(pane).is_none()
        || panes.grid.maximized().is_some_and(|visible| visible != pane)
    {
        return Task::none();
    }
    if !config::gateway_client_endpoint().is_loopback() {
        return app.show_localized_toast(ToastKind::Error, "远端终端只能通过网关 PTY 打开", vec![]);
    }

    let mut directories = HashSet::new();
    let mut tasks = Vec::new();
    let mut expanded = false;
    let before = app.terminal.tabs.len();
    for path in paths {
        match working_directory(path) {
            Ok(directory) if directories.insert(directory) => {
                expanded |= expand_project_directory(app, directory);
                tasks.push(crate::app::message::project::file_tree::open_terminal_in_pane(
                    app,
                    pane,
                    directory.to_path_buf(),
                    false,
                ));
            }
            Ok(_) => {}
            Err(error) => tasks.push(app.show_localized_toast(
                ToastKind::Error,
                "无法打开路径 %s：%s",
                vec![path.to_string_lossy().into_owned().into(), error.to_string().into()],
            )),
        }
    }
    if expanded {
        tasks.push(app.save_desktop_preference(
            "file_tree_expanded",
            serde_json::json!(app.workspace_state.file_tree_expanded),
        ));
    }
    if app.terminal.tabs.len() > before
        && app
            .terminal_ssh
            .terminal_ssh_visible(app.terminal_project_path(), app.terminal.active_group())
        && let Some(window) = app.main_window_id
    {
        let event = cli_workbench::Surface::Terminal
            .event(cli_workbench::Event::Window(window, cli_workbench::Action::ShowLocalTerminal));
        tasks.push(cli_workbench::update(app, event));
    }
    Task::batch(tasks)
}

fn working_directory(path: &Path) -> std::io::Result<&Path> {
    use std::io::ErrorKind;

    if !path.is_absolute() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let metadata = path.metadata()?;
    if metadata.is_dir() {
        Ok(path)
    } else if metadata.is_file() {
        path.parent().ok_or_else(|| ErrorKind::InvalidInput.into())
    } else {
        Err(ErrorKind::InvalidInput.into())
    }
}

fn expand_project_directory(app: &mut App, directory: &Path) -> bool {
    let Some(root) = app.navigation_tabs.project_path.clone() else {
        return false;
    };
    let Ok(relative) = directory.strip_prefix(&root) else {
        return false;
    };
    if !relative.components().all(|part| matches!(part, Component::Normal(_))) {
        return false;
    }
    let Some(relative) = relative.to_str() else {
        return false;
    };
    let relative = relative.replace(std::path::MAIN_SEPARATOR, "/");
    app.file_tree_interaction.collapsed_project_roots.remove(&root);
    let before = app.workspace_state.file_tree_expanded.len();
    if !relative.is_empty() {
        for folder in desktop_file_tree::reveal::ancestors(&relative).chain([relative.as_str()]) {
            app.ensure_file_tree_dir_expanded(folder.to_owned());
        }
    }
    app.workspace_state.file_tree_expanded.len() != before
}

#[cfg(test)]
#[path = "drop_paths_tests.rs"]
mod tests;
