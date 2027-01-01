use crate::app::{App, Message, message};
pub(crate) use desktop_git_ui::git_panel::left_panel::traverse_commit_focus;
pub use desktop_git_ui::git_panel::ops::{
    DiffFileMeta, checkout_branch, current_branch, list_branches,
};
use desktop_git_ui::page;
fn input(app: &App) -> page::ViewContext<'_> {
    let context_path = crate::app::message::git::git_context_path_for_app(app);
    page::ViewContext {
        git: &app.git,
        app_theme: &app.appearance.app_theme,
        desktop_locale: app.general_settings.desktop_locale,
        project_path: &app.navigation_tabs.project_path,
        repo_path: repo_for_display(app, context_path.as_deref()).map(str::to_owned),
        context_path,
        code_mode: false,
        refresh_frame: app.file_manager.file_manager_refresh_frame,
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
    }
}
fn map(message: page::Message) -> Message {
    match message {
        page::Message::Git(value) => Message::Git(Box::new(value)),
        page::Message::None => Message::None,
        #[cfg(not(target_arch = "wasm32"))]
        page::Message::OpenTerminal => {
            Message::GitWorkbench(Box::new(crate::app::git_workbench::Event::ToggleBottomTerminal(None)))
        }
        #[cfg(target_arch = "wasm32")]
        page::Message::OpenTerminal => Message::View(Box::new(message::ViewMessage::ToggleTerminalPanel)),
        page::Message::ToggleSummary => Message::View(Box::new(message::ViewMessage::ToggleGitDiffSummary)),
        page::Message::CopyCode(text) => Message::CopyCode(text),
        page::Message::AppendChat(text) => Message::Chat(Box::new(message::ChatMessage::AppendText(text))),
        page::Message::OpenUrl(url) => Message::View(Box::new(message::ViewMessage::OpenUrlExternal(url))),
    }
}
pub fn view(app: &App) -> iced::Element<'_, Message> {
    use desktop_session::session_gateway::changes::Load;
    use crate::app::message::{chat::stream::changes, git::diff};
    if let Some(ctx) = changes::context(app)
        && let Some(panel) = app.session_state.changes.panel(&ctx)
    {
        let details = match app.session_state.changes.detail(&ctx, panel.turn(), None) {
            Some(Load::Ready(data)) => Ok(data),
            Some(Load::Failed) => Err("变更加载失败"),
            _ => Err("正在加载变更"),
        };
        let turns = app.chat_view.chat.iter()
            .zip(&app.chat_view.chat_message_ids)
            .filter(|(message, _)| message.role == session_ui_types::ChatRole::User)
            .enumerate()
            .filter_map(|(index, (_, id))| id.as_deref().map(|id| (index + 1, id)))
            .collect();
        let epoch = panel.epoch;
        return page::session_view(
            desktop_i18n::I18n::new(app.general_settings.desktop_locale),
            &app.appearance.app_theme,
            panel,
            turns,
            diff::repo_matches_context(displayed_repo_path(app).as_deref(), &ctx),
            details,
        ).map(move |action| diff::message(epoch, action));
    }
    let content = git_view(app);
    crate::app::message::git::file_menu::overlay(
        app, &app.git, crate::app::message::git::Source::Inline, content,
    )
}

fn git_view(app: &App) -> iced::Element<'_, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let input = input(app);
        let leading =
            crate::app::git_workbench::inline_header_leading(app, input.repo_path.as_deref());
        return page::view_with_project_picker(&input, leading, map);
    }
    #[cfg(target_arch = "wasm32")]
    page::view(&input(app)).map(map)
}
pub(crate) fn diff_comment_modal(app: &App) -> Option<iced::Element<'_, Message>> {
    app.git.git_diff_comment_draft.as_ref()?;
    page::diff_comment_modal(&input(app)).map(|element| element.map(map))
}
pub(crate) fn discard_file_modal(app: &App) -> Option<iced::Element<'_, Message>> {
    app.git.file_to_discard.as_ref()?;
    page::discard_file_modal(&input(app)).map(|element| element.map(map))
}
pub fn embedded_custom_text_diff_view(
    app: &App,
    title: String,
    file: Option<String>,
    before: String,
    after: String,
    close_message: Option<Message>,
    preview: desktop_git_ui::state::TextDiffPreview,
) -> iced::Element<'_, Message> {
    let close = close_message.as_ref().map(|_| page::Message::None);
    page::embedded_custom_text_diff_view(&input(app), title, file, before, after, close, preview).map(
        move |event| match event {
            page::Message::None => close_message.clone().unwrap_or(Message::None),
            event => map(event),
        },
    )
}
pub fn changed_files_in_repo(path: &str) -> Vec<String> {
    desktop_git_ui::git_panel::ops::get_changed_file_paths(path)
}
pub fn changed_files(app: &App) -> Vec<String> {
    app.navigation_tabs.project_path.as_deref().map(changed_files_in_repo).unwrap_or_default()
}
// Rendering only needs the last known repository. Commands still validate the
// checkout with git_repo_path_for_app before reading or changing files.
pub(crate) fn displayed_repo_path(app: &App) -> Option<String> {
    let context = crate::app::message::git::git_context_path_for_app(app);
    repo_for_display(app, context.as_deref()).map(str::to_owned)
}

fn repo_for_display<'a>(app: &'a App, context: Option<&'a str>) -> Option<&'a str> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    let project = app.navigation_tabs.project_path.as_deref();
    let known = |path: &str| {
        (app.workspace_state.project_is_git_repo && project == Some(path))
            || app.git.git_changed_files_repo_path.as_deref() == Some(path)
            || app.git.git_diff_file_metas_repo_path.as_deref() == Some(path)
            || app.git.git_repository.repo_path.as_deref() == Some(path)
            || (app.git.git_worktree_options_project_path.as_deref() == project
                && app.git.git_worktree_options.iter().any(|tree| tree.directory == path))
    };
    if let Some(selected) = app.git.selected_git_worktree_directory.as_deref() {
        let selected = selected.trim();
        return (!selected.is_empty() && known(selected)).then_some(selected);
    }
    context.filter(|path| known(path)).or_else(|| project.filter(|path| known(path)))
}

pub(crate) fn git_repo_path_for_app(app: &App) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let active = app.session_state.active_session_id
            .as_ref()
            .and_then(|id| app.session_state.sessions.iter().find(|s| &s.id == id))
            .map(|s| s.directory.as_str());
        desktop_git_ui::git_panel::ops::git_repo_path(
            app.git.selected_git_worktree_directory.as_deref(),
            active,
            app.navigation_tabs.project_path.as_deref(),
        )
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn get_diff_file_metas_for_repo_path(path: &str) -> Vec<DiffFileMeta> {
    desktop_git_ui::git_panel::ops::get_diff_file_metas_for_repo_path(path)
}
pub(crate) fn load_diff_content_for_repo_path(path: &str, meta: &DiffFileMeta) -> (String, String) {
    desktop_git_ui::git_panel::ops::load_diff_content_for_repo_path(path, meta)
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn get_diff_file_metas_for_repo_path(_path: &str) -> Vec<DiffFileMeta> {
    Vec::new()
}
#[cfg(test)]
mod repository_tests;

#[cfg(test)]
pub(crate) use desktop_git_ui::git_panel::repository_ops;
