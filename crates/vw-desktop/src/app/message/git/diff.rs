#[cfg(test)]
use super::GitMessage;
use crate::app::{App, Message};
#[cfg(test)]
pub(super) fn update(app: &mut App, message: GitMessage) -> iced::Task<Message> {
    super::update(app, message)
}

use crate::app::message::{ChatMessage, chat::stream::changes};
use desktop_session::session_gateway::changes::{CardAction, ChangeContext, Load};
use desktop_workspace::workspace_state::{ChangeAction, ChangePanel};
use iced::Task;

pub(crate) fn panel(app: &App) -> Option<&ChangePanel> {
    app.session_state.changes.panel(&changes::context(app)?)
}

pub(crate) fn repo_matches_context(repo: Option<&str>, ctx: &ChangeContext) -> bool {
    let Some(repo) = repo else { return false };
    ctx.directory
        .as_deref()
        .is_none_or(|dir| std::path::Path::new(dir) == std::path::Path::new(repo))
}

pub(crate) fn message(epoch: u64, action: ChangeAction) -> Message {
    Message::Chat(Box::new(ChatMessage::ChangeCard(CardAction::Panel { epoch, action })))
}

pub(crate) fn open(
    app: &mut App,
    ctx: &ChangeContext,
    anchor: String,
    file: Option<String>,
) -> Task<Message> {
    if anchor.trim().is_empty() || changes::context(app).as_ref() != Some(ctx) {
        return Task::none();
    }
    app.session_state.changes.open_panel(ctx, anchor, file, false);
    app.git.git_diff_context_menu = None;
    app.git.git_diff_selected_lines.clear();
    app.git.git_diff_selected_range = None;
    app.git.git_worktree_options_loading = false;
    app.git.git_changed_files_loading = false;
    app.git.git_diff_file_metas_loading = false;
    app.git.git_diff_contents_loading.clear();
    app.git.git_repository.loading = false;
    app.git.git_repository.detail_loading = false;
    app.file_manager.file_manager_changes_refreshing = false;
    app.git.git_diff_file_menu = None;
    app.git.git_repository.file_menu = None;
    app.git.git_worktree_menu_open = false;
    app.git.file_to_discard = None;
    app.git.git_diff_comment_draft = None;
    app.git.git_diff_dragging = false;
    app.git.git_diff_drag_range = None;
    app.git.show_git_copy_modal = false;
    app.git.show_git_custom_diff_modal = false;
    app.git.show_git_filter_help_modal = false;
    app.git.show_git_filter_options = false;
    app.file_tree_interaction.file_tree_menu_path = None;
    app.file_tree_interaction.file_tree_menu_source = None;
    app.project_find.active_find_results_tab_id = None;
    app.file_manager.select_changes(true);
    super::effects::show_changes(app);
    load(app, ctx)
}

fn load(app: &mut App, ctx: &ChangeContext) -> Task<Message> {
    let state = &mut app.session_state.changes;
    let Some(panel) = state.panel(ctx) else { return Task::none() };
    let turn = panel.turn().map(str::to_owned);
    if let Some(req) = state.details(ctx, turn.as_deref(), None) {
        return changes::fetch(vec![req]);
    }
    sync(app, ctx)
}

// Only the currently displayed scope may drive layout. Hover replies and
// background card summaries must not scroll an already positioned preview.
pub(crate) fn sync(app: &mut App, ctx: &ChangeContext) -> Task<Message> {
    let state = &mut app.session_state.changes;
    let Some(panel) = state.panel(ctx) else { return Task::none() };
    let turn = panel.turn();
    let detail = match state.detail(ctx, turn, None) {
        None if !matches!(state.summary(ctx, turn), Some(Load::Loading)) => {
            return changes::fetch(state.refresh_panel(ctx).into_iter().collect());
        }
        Some(Load::Ready(detail)) if panel.revision != Some(detail.revision) => detail,
        Some(Load::Ready(_)) => return Task::none(),
        _ => {
            let panel = state.panel_mut(ctx).unwrap();
            panel.revision = None;
            panel.focused_path = None;
            return Task::none();
        }
    };
    let revision = detail.revision;
    let files: Vec<_> =
        detail.files.iter().map(|d| (d.file.file_id.clone(), d.file.path.clone())).collect();
    let panel = state.panel_mut(ctx).unwrap();
    panel.revision = Some(revision);
    panel.locate(files.iter().map(|(id, path)| (id.as_str(), path.as_str())));
    panel.directories = desktop_file_tree::tree_list::change_list_expand_keys(
        files.iter().map(|(_, path)| path.as_str()),
    )
    .into_iter()
    .filter(|dir| !panel.collapsed_directories.contains(dir))
    .collect();
    reveal(app)
}

fn reveal(app: &App) -> Task<Message> {
    let Some(panel) = panel(app) else { return Task::none() };
    let Some(path) = panel.focused_path.as_deref() else { return Task::none() };
    let (scroll, row) = desktop_git_ui::page::session_scroll_ids(panel);
    let diff = desktop_file_tree::reveal::scroll_to_header(scroll, row).discard();
    match app.navigation_tabs.project_path.as_deref() {
        Some(root) => {
            Task::batch([diff, desktop_file_tree::reveal::scroll_to_file(root, path).discard()])
        }
        None => diff,
    }
}

pub(crate) fn action(app: &mut App, epoch: u64, action: ChangeAction) -> Task<Message> {
    let Some(ctx) = changes::context(app) else { return Task::none() };
    let state = &mut app.session_state.changes;
    let Some(panel) = state.panel(&ctx).filter(|p| p.epoch == epoch) else { return Task::none() };
    match action {
        ChangeAction::Session | ChangeAction::Turn(_) => {
            let session = matches!(action, ChangeAction::Session);
            let anchor = match action {
                ChangeAction::Turn(id) => id,
                _ => panel.anchor.clone(),
            };
            if panel.session == session && panel.anchor == anchor {
                return Task::none();
            }
            state.open_panel(&ctx, anchor, None, session);
            return load(app, &ctx);
        }
        ChangeAction::Git => {
            let repo = crate::app::components::git_panel::git_repo_path_for_app(app);
            if repo_matches_context(repo.as_deref(), &ctx) {
                app.session_state.changes.close_panel();
                return super::Source::Inline.after_mutation(app);
            }
        }
        ChangeAction::Refresh => {
            state.panel_mut(&ctx).unwrap().revision = None;
            return changes::fetch(state.refresh_panel(&ctx).into_iter().collect());
        }
        ChangeAction::FileMenu(path) => {
            let point = app.cursor_position;
            return crate::app::message::chat::input::file_menu::open(
                app, desktop_chat_tools::card_input::FileMenuRequest { path, point },
            );
        }
        ChangeAction::Filter(filter) => state.panel_mut(&ctx).unwrap().filter = filter,
        ChangeAction::Directory(dir) => {
            let panel = state.panel_mut(&ctx).unwrap();
            if panel.directories.remove(&dir) {
                panel.collapsed_directories.insert(dir);
            } else {
                panel.collapsed_directories.remove(&dir);
                panel.directories.insert(dir);
            }
        }
        ChangeAction::TreeFile(ref id) | ChangeAction::File(ref id) => {
            let Some(Load::Ready(details)) = state.detail(&ctx, panel.turn(), None) else {
                return Task::none();
            };
            let Some(index) = details.files.iter().position(|d| &d.file.file_id == id) else {
                return Task::none();
            };
            let Some(path) = panel.paths.get(index).cloned() else { return Task::none() };
            let panel = state.panel_mut(&ctx).unwrap();
            if matches!(action, ChangeAction::File(_))
                && panel.selected.as_ref() == Some(id)
                && !panel.selected_collapsed
            {
                panel.selected_collapsed = true;
                return Task::none();
            }
            panel.selected_collapsed = false;
            panel.selected = Some(id.clone());
            if matches!(action, ChangeAction::File(_)) {
                panel.filter.clear();
            }
            for dir in desktop_file_tree::tree_list::change_list_expand_keys([path.as_str()]) {
                panel.collapsed_directories.remove(&dir);
                panel.directories.insert(dir);
            }
            panel.focused_path = Some(path);
            super::effects::show_changes(app);
            return reveal(app);
        }
    }
    Task::none()
}
