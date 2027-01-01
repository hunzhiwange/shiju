use super::{ProjectMessage, helpers::run_find_task};
use crate::app::{App, AppTab, Message, Screen};
use desktop_file_tree::state::ReplaceAction;
use desktop_workspace::project_message::find::{FindEffect, FindMessage};
pub(crate) fn handle(app: &mut App, message: ProjectMessage) -> Option<iced::Task<Message>> {
    let message = FindMessage::try_from(message).ok()?;
    match &message {
        FindMessage::FileTreeFindReplace(_, ReplaceAction::Confirm)
            if app.file_tree_interaction.file_tree_operation_in_progress =>
        {
            return Some(iced::Task::none());
        }
        FindMessage::FileTreeFindReplace(_, ReplaceAction::Finished(_)) => {
            app.file_tree_interaction.file_tree_operation_in_progress = false;
        }
        _ => {}
    }
    let needs_search = matches!(
        &message,
        FindMessage::FileTreeFindReplace(id, ReplaceAction::Request)
            if app.project_find.find_results_tabs.iter().any(|tab| &tab.id == id && tab.needs_replace_search())
    );
    let files = if needs_search || matches!(
        &message,
        FindMessage::FileTreeFindRun(_) | FindMessage::FileTreeFindRefreshActive
            | FindMessage::FileTreeFindReplace(_, ReplaceAction::Finished(Ok(_)))
    ) {
        app.current_file_index().to_vec()
    } else {
        Vec::new()
    };
    let effects = desktop_workspace::project_message::find::handle(
        &mut app.project_find,
        app.navigation_tabs.project_path.as_deref(),
        files,
        message,
    );
    let mut tasks = Vec::new();
    for effect in effects {
        match effect {
            FindEffect::None => {}
            FindEffect::ShowFileManager => {
                app.file_manager.show_file_manager = true;
                if app.navigation_mode.workspace_mode == crate::app::state::WorkspaceMode::Code {
                    app.navigation_workspace.code_resources_hidden = false;
                    app.navigation_workspace.code_resource_mode =
                        crate::app::state::WorkResourceMode::WorkspaceFiles;
                }
            }
            FindEffect::Replace { tab_id, root, matches, replacement } => {
                app.file_tree_interaction.file_tree_operation_in_progress = true;
                let previews = app.navigation_tabs.preview_tabs.iter().filter(|tab| {
                    !tab.read_only && matches.iter().any(|item| item.path == tab.path)
                });
                let unsaved = previews.clone().any(|tab| tab.is_dirty);
                let reload = if unsaved {
                    iced::Task::none()
                } else {
                    iced::Task::batch(previews.map(|tab| {
                        crate::app::message::preview::tab::reload_after_replace(&root, tab)
                    }))
                };
                let replace = iced::Task::perform(
                    desktop_workspace::project_message::tasks::replace_matches(
                        crate::app::gateway_client(), root, matches, replacement, unsaved,
                    ),
                    move |action| {
                        Message::Project(Box::new(ProjectMessage::FileTreeFindReplace(tab_id.clone(), action)))
                    },
                );
                tasks.push(replace.chain(reload));
            }
            FindEffect::Search {
                request_id,
                tab_id,
                title,
                scope_path,
                query,
                replace_text,
                case_sensitive,
                whole_word,
                use_regex,
                files,
            } => {
                let task = run_find_task(
                    request_id,
                    tab_id.clone(),
                    title,
                    scope_path,
                    query,
                    replace_text,
                    case_sensitive,
                    whole_word,
                    use_regex,
                    files,
                );
                tasks.push(app.project_find.track_search(tab_id, request_id, task));
            }
            FindEffect::Open { id, count } => {
                let open_tab_id = format!("find:{id}");
                if !app.navigation_tabs.open_tabs.iter().any(|t| t.id == open_tab_id) {
                    app.navigation_tabs.open_tabs.push(AppTab {
                        id: open_tab_id.clone(),
                        title: desktop_i18n::I18n::new(app.general_settings.desktop_locale).format("查找结果 %u", &[count.into()]).expect("valid search result title"),
                        screen: Screen::Project,
                        project_path: app.navigation_tabs.project_path.clone(),
                    });
                }
                app.navigation_tabs.active_tab_id = Some(open_tab_id);
                app.navigation_tabs.screen = Screen::Project;
                tasks.push(
                    app.save_desktop_preference("show_file_manager", serde_json::Value::Bool(true)),
                );
            }
            FindEffect::Close { id, closing_active_find, active_find } => {
                let open_tab_id = format!("find:{id}");
                let closing_active_open =
                    app.navigation_tabs.active_tab_id.as_deref() == Some(open_tab_id.as_str());
                app.navigation_tabs.open_tabs.retain(|tab| tab.id != open_tab_id);
                if closing_active_find
                    && let Some(active_find_id) = active_find.as_deref()
                    && let Some(tab) = app
                        .navigation_tabs
                        .open_tabs
                        .iter()
                        .find(|tab| tab.id == format!("find:{active_find_id}"))
                {
                    app.navigation_tabs.active_tab_id = Some(tab.id.clone());
                    app.navigation_tabs.screen = tab.screen;
                } else if closing_active_open {
                    app.navigation_tabs.active_tab_id =
                        app.navigation_tabs.open_tabs.last().map(|tab| tab.id.clone());
                    if let Some(tab) = app.navigation_tabs.active_tab_id.as_deref().and_then(|id| {
                        app.navigation_tabs.open_tabs.iter().find(|tab| tab.id == id)
                    }) {
                        app.navigation_tabs.screen = tab.screen;
                    }
                }
            }
            FindEffect::Preview { path, line, column } => {
                app.preview_state.pending_preview_goto =
                    Some((path.clone(), line.saturating_sub(1), column.saturating_sub(1)));
                tasks.push(iced::Task::done(Message::Preview(Box::new(
                    crate::app::message::preview::PreviewMessage::Open(path),
                ))));
            }
        }
    }
    Some(iced::Task::batch(tasks))
}
#[cfg(test)]
#[path = "find_tests.rs"]
mod find_tests;
