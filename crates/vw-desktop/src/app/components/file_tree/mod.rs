mod adapter;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use adapter::map as map_message;
pub(crate) mod inline_rename;
pub(crate) mod model;
pub(crate) mod selection;
mod tree_list;
use crate::app::{App, Message};
pub(crate) use desktop_file_tree::tree_list::change_list_expand_keys;
pub fn view(app: &App) -> iced::Element<'_, Message> {
    desktop_file_tree::view(adapter::inputs(app)).map(adapter::map)
}
pub fn view_file_manager(app: &App) -> iced::Element<'_, Message> {
    use crate::app::message::{chat::stream::changes, git::diff};
    use desktop_file_tree::{Message::Project, ProjectMessage as Tree};
    use desktop_session::session_gateway::changes::Load;
    use desktop_workspace::workspace_state::ChangeAction;
    let mut input = adapter::inputs(app);
    if input.file_manager_show_changes
        && let Some(ctx) = changes::context(app)
        && let Some(panel) = app.session_state.changes.panel(&ctx)
    {
        let detail = app.session_state.changes.detail(&ctx, panel.turn(), None);
        let paths = match detail {
            Some(Load::Ready(_)) => panel.paths.as_slice(),
            _ => &[],
        };
        input.drag_enabled = false;
        input.file_tree_menu_path = &None;
        input.file_tree_rename_path = &None;
        input.file_tree_expanded_set = &panel.directories;
        input.file_filter = &panel.filter;
        input.git_focused_file = &panel.focused_path;
        input.git_changed_files_loading = matches!(detail, None | Some(Load::Loading));
        input.file_manager_changes_refreshing = false;
        input.find_results_tabs = &[];
        input.active_find_results_tab_id = &None;
        let epoch = panel.epoch;
        let root = std::path::Path::new(input.project_path.as_deref().unwrap_or_default());
        return desktop_file_tree::view_file_manager_with_changes(input, paths).map(move |event| {
            let action = match event {
                Project(Tree::OpenChangedFile(path)) => {
                    let Some(Load::Ready(details)) = detail else { return Message::None };
                    let Some(index) = paths.iter().position(|label| label == &path) else {
                        return Message::None;
                    };
                    let Some(item) = details.files.get(index) else { return Message::None };
                    ChangeAction::TreeFile(item.file.file_id.clone())
                }
                Project(Tree::FileTreeRightClicked(path, source, ..)) if source == "changes-file" => {
                    let Some(Load::Ready(details)) = detail else { return Message::None };
                    // Labels can be disambiguated with " (2)". Use the original path for actions.
                    let clicked = std::path::Path::new(&path);
                    let Some(index) = paths.iter().position(|label| root.join(label) == clicked)
                    else { return Message::None };
                    let Some(item) = details.files.get(index) else { return Message::None };
                    ChangeAction::FileMenu(item.file.path.clone())
                }
                Project(Tree::FileManagerRefreshChanges) => ChangeAction::Refresh,
                Project(Tree::ToggleTreeDir(dir)) => ChangeAction::Directory(dir),
                Project(Tree::FileManagerFilterChanged(filter)) => ChangeAction::Filter(filter),
                Project(Tree::FileManagerShowChanges(false)) => return adapter::map(event),
                _ => return Message::None,
            };
            diff::message(epoch, action)
        });
    }
    if let Some(project_path) = input.project_path.as_ref()
        && !input.file_manager_show_changes
    {
        let saved = &app.workspace_state;
        let options = desktop_file_tree::VirtualFileTreeOptions {
            viewport: if saved.file_tree_viewport_project.as_ref() == Some(project_path) {
                saved.file_tree_viewport
            } else {
                Default::default()
            },
            ..Default::default()
        };
        return desktop_file_tree::view_file_manager_virtualized(
            input,
            input.git_changed_files,
            true,
            options,
            Some(Box::new(move |viewport| {
                Project(Tree::FileTreeViewportChanged {
                    project_path: project_path.clone(),
                    offset_y: viewport.absolute_offset().y,
                    height: viewport.bounds().height,
                })
            })),
        )
        .map(adapter::map);
    }
    desktop_file_tree::view_file_manager(input).map(adapter::map)
}
#[cfg(test)]
mod mod_tests;
#[cfg(test)]
mod tree_list_tests;
