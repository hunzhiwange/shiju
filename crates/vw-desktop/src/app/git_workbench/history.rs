use super::{App, Event, GitMessage, Message, Task, files, same_endpoint, update, update_git};
use desktop_file_tree::ProjectMessage;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HistoryPage {
    project: Option<String>,
    content: Content,
}

#[derive(Clone, PartialEq, Eq)]
enum Content {
    Changes,
    History,
    Files(Option<(String, String)>),
}

impl HistoryPage {
    pub(crate) fn current(app: &App) -> Self {
        let state = &app.git_workbench;
        let content = if state.show_editor {
            let file = state
                .checkout_directory()
                .zip(state.files.active_preview().and_then(files::Preview::path))
                .map(|(directory, path)| (directory.to_owned(), path.to_owned()));
            Content::Files(file)
        } else if state.git.git_repository.history {
            Content::History
        } else {
            Content::Changes
        };
        Self { project: state.selected.clone(), content }
    }

    pub(crate) fn available(&self, app: &App) -> bool {
        let state = &app.git_workbench;
        let Some(endpoint) = state.endpoint.as_ref() else { return false };
        if !same_endpoint(endpoint, &crate::app::config::gateway_client_endpoint()) {
            return false;
        }
        let Some(id) = self.project.as_ref() else { return state.selected.is_none() };
        let Some(project) = state.projects.iter().find(|project| project.id == *id) else {
            return false;
        };
        match &self.content {
            Content::Files(Some((directory, _))) => {
                if self.project == state.selected {
                    state.checkout_directory() == Some(directory.as_str())
                } else {
                    project.directory == *directory
                }
            }
            _ => true,
        }
    }

    pub(crate) fn restore(&self, app: &mut App) -> Task<Message> {
        let project = self
            .project
            .as_ref()
            .filter(|id| app.git_workbench.selected.as_ref() != Some(*id))
            .map_or_else(Task::none, |id| update(app, Event::SelectProject(id.clone())));
        let content = match &self.content {
            Content::Files(Some((directory, path)))
                if app.git_workbench.checkout_directory() == Some(directory.as_str()) =>
            {
                files::open_file(&mut app.git_workbench, path.clone(), None)
            }
            Content::Files(None) => files::update(
                app,
                files::Event::Tree(ProjectMessage::FileManagerShowChanges(false)),
            ),
            Content::Files(Some(_)) => Task::none(),
            Content::History
                if !app.git_workbench.git.git_repository.history
                    || app.git_workbench.show_editor =>
            {
                let changes = files::update(
                    app,
                    files::Event::Tree(ProjectMessage::FileManagerShowChanges(true)),
                );
                Task::batch([changes, update_git(app, GitMessage::ShowHistory(true))])
            }
            Content::Changes => {
                files::update(app, files::Event::Tree(ProjectMessage::FileManagerShowChanges(true)))
            }
            Content::History => Task::none(),
        };
        Task::batch([project, content])
    }

    pub(crate) fn loading_from(&self, current: &Self, app: &App) -> Option<bool> {
        (self.project == current.project
            && self.content == Content::History
            && current.content == Content::Changes)
            .then_some(app.git_workbench.repo_loading)
    }
}

pub(crate) fn blocked(app: &App) -> bool {
    let state = &app.git_workbench;
    state.busy()
        || state.files.closing_preview_id.is_some()
        || state.git.git_diff_comment_draft.is_some()
}
