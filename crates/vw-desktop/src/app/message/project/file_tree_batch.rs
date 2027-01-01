use super::*;
pub(super) use desktop_workspace::file_tree::top_level_paths;
use desktop_workspace::operations::Operation;
use std::path::Path;

pub(super) async fn execute(operation: Operation) -> Result<Option<String>, String> {
    match operation {
        Operation::Create { root, path, kind } => {
            super::super::helpers::gateway_create_path(&root, &path, kind).await.map(|_| None)
        }
        Operation::Duplicate { root, path } => gateway_duplicate_path(&root, &path).await,
        Operation::Copy { root, source, target } => {
            gateway_copy_path(&root, &source, &target).await.map(|_| Some(target))
        }
        Operation::Move { root, source, target } => {
            gateway_move_path(&root, &source, &target).await.map(|_| Some(target))
        }
        Operation::Delete { root, path, recursive } => {
            gateway_delete_path(&root, &path, recursive).await.map(|_| None)
        }
    }
}

pub(super) fn menu_paths(app: &App) -> Vec<String> {
    let visible = app
        .navigation_tabs
        .project_path
        .as_deref()
        .map(|root| crate::app::components::file_tree::selection::visible_paths(app, root))
        .unwrap_or_default();
    app.file_tree_interaction.menu_paths(app.navigation_tabs.project_path.as_deref(), &visible)
}

pub(super) fn duplicate(app: &mut App, root: String, paths: Vec<String>) -> iced::Task<Message> {
    app.file_tree_interaction.file_tree_operation_in_progress = true;
    desktop_workspace::operations::tasks::duplicate(root, paths, execute).map(file_event)
}

pub(super) fn siblings(app: &App, directory: &Path) -> Vec<String> {
    let Some(root) = app.navigation_tabs.project_path.as_deref().map(Path::new) else {
        return Vec::new();
    };
    let Some(mut node) = app.current_file_tree_model() else { return Vec::new() };
    let Ok(relative) = directory.strip_prefix(root) else { return Vec::new() };
    for part in relative {
        let Some(child) = node.children.get(part.to_string_lossy().as_ref()) else {
            return Vec::new();
        };
        node = child;
    }
    node.files.iter().map(|file| root.join(file))
        .chain(node.children.keys().map(|name| directory.join(name)))
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

pub(super) fn paste(app: &mut App, destination: &str) -> iced::Task<Message> {
    let mut directory = Path::new(destination);
    if !is_directory_path(destination, app.current_file_index()) {
        directory = directory.parent().unwrap_or(directory);
    }
    let entries = siblings(app, directory);
    let Some((root, clipboard, targets)) = app.file_tree_interaction.prepare_paste(
        app.navigation_tabs.project_path.as_deref(),
        &entries,
        &directory.to_string_lossy(),
    ) else {
        return iced::Task::none();
    };
    desktop_workspace::operations::tasks::paste(root, clipboard, targets, execute).map(file_event)
}
pub(super) fn delete(app: &mut App) -> iced::Task<Message> {
    let current = app.navigation_tabs.project_path.as_deref();
    let Some((root, paths)) = app.file_tree_interaction.prepare_delete(
        current,
        app.workspace_state.current_file_index(current),
    ) else {
        return iced::Task::none();
    };
    desktop_workspace::operations::tasks::delete(root, paths, execute).map(file_event)
}
pub(super) fn file_event(event: desktop_workspace::operations::tasks::FileEvent) -> Message {
    Message::Project(Box::new(event.into_message()))
}
#[cfg(test)]
#[path = "file_tree_batch_tests.rs"]
mod tests;
