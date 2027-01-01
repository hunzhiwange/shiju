use crate::app::{App, Message};
use iced::Task;

mod effects;
pub(crate) mod file_menu;
mod repository;
mod shared;
pub(crate) use shared::git_context_path_for_app;
mod stage_commit;

pub use desktop_git_ui::message_git::messages::{ExpandDirection, GitMessage};

#[derive(Clone, Copy)]
pub(crate) enum Source {
    Inline,
    #[cfg(not(target_arch = "wasm32"))]
    Workbench(u64),
}

impl Source {
    fn is_inline(self) -> bool {
        matches!(self, Self::Inline)
    }

    pub(crate) fn message(self, message: GitMessage) -> Message {
        match self {
            Self::Inline => Message::Git(Box::new(message)),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench(epoch) => Message::GitWorkbench(Box::new(
                crate::app::git_workbench::Event::Git(epoch, Box::new(message)),
            )),
        }
    }

    fn state_mut(self, app: &mut App) -> &mut desktop_git_ui::state::State {
        match self {
            Self::Inline => &mut app.git,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench(_) => &mut app.git_workbench.git,
        }
    }

    fn project_path(self, app: &App) -> Option<String> {
        match self {
            Self::Inline => app.navigation_tabs.project_path.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench(_) => app.git_workbench.project_directory().map(str::to_owned),
        }
    }

    fn repo_path(self, app: &App) -> Option<String> {
        match self {
            Self::Inline => crate::app::components::git_panel::git_repo_path_for_app(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench(_) => app.git_workbench.repo_path(),
        }
    }

    fn context_path(self, app: &App) -> Option<String> {
        match self {
            Self::Inline => shared::git_context_path_for_app(app),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench(_) => self.repo_path(app),
        }
    }

    fn client(self, app: &App) -> Result<vw_gateway_client::GatewayClient, String> {
        match self {
            Self::Inline => crate::app::gateway_client(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Workbench(_) => app.git_workbench.client(),
        }
    }

    fn after_mutation(self, app: &mut App) -> Task<Message> {
        desktop_git_ui::message_git::controller::after_mutation(self.state_mut(app))
            .map(move |message| self.message(message))
    }
}

pub fn update(app: &mut App, message: GitMessage) -> Task<Message> {
    update_from(app, Source::Inline, message)
}

pub(crate) fn update_from(app: &mut App, source: Source, message: GitMessage) -> Task<Message> {
    // A chat patch replaces the session or history view in the same inline panel.
    if source.is_inline() && matches!(&message, GitMessage::OpenChatTextDiff { .. }) {
        app.session_state.changes.close_panel();
        app.git.git_repository.history = false;
    }
    if let GitMessage::OpenChatFileMenu(path) = message {
        let request = desktop_chat_tools::card_input::FileMenuRequest {
            path,
            point: app.cursor_position,
        };
        return super::chat::input::file_menu::open(app, request);
    }
    if source.is_inline() && diff::panel(app).is_some() {
        match &message {
            GitMessage::ToggleFullscreen | GitMessage::ToggleHalfFullscreen | GitMessage::ToggleTextDiff(_) => {}
            GitMessage::StageAllFinished(_) | GitMessage::CommitSelectedFinished(_) => {
                app.git.git_commit_in_progress = false;
                return Task::none();
            }
            GitMessage::RemoteFinished { .. } => {
                app.git.git_repository.remote_busy = false;
                app.git.git_repository.remote_action = None;
                return Task::none();
            }
            _ => return Task::none(),
        }
    }
    match &message {
        GitMessage::OpenDiffFileMenu(_) | GitMessage::OpenHistoryFileMenu(_) => {
            file_menu::anchor(app, source);
        }
        GitMessage::CloseDiffFileMenu | GitMessage::CloseHistoryFileMenu | GitMessage::CancelDiscardFile => {
            source.state_mut(app).file_menu_anchor = None;
        }
        _ => {}
    }
    match message {
        GitMessage::ResizeHistory(event) => {
            source.state_mut(app).resize_history(event);
            Task::none()
        }
        GitMessage::DiffFileAction(action) => file_menu::apply(app, source, action),
        GitMessage::RevealDiffFile(file) => {
            let state = source.state_mut(app);
            state.git_diff_file_menu = None;
            state.git_repository.file_menu = None;
            let relative = std::path::Path::new(&file);
            let Some(root) = source.repo_path(app).filter(|_| {
                !file.is_empty()
                    && relative.components().all(|part| matches!(part, std::path::Component::Normal(_)))
            }) else {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "无法在文件夹中显示文件",
                    vec![],
                );
            };
            let path = std::path::Path::new(&root).join(relative).to_string_lossy().into_owned();
            reveal_path(source.client(app), path)
        }
        message @ (GitMessage::RemoteAnimationTick
        | GitMessage::ShowHistory(_)
        | GitMessage::RefreshRepository
        | GitMessage::LoadMoreHistory
        | GitMessage::RepositoryReady { .. }
        | GitMessage::SelectHistoryCommit(_)
        | GitMessage::History(_)
        | GitMessage::HistoryDetailReady { .. }
        | GitMessage::OpenHistoryFileMenu(_)
        | GitMessage::CloseHistoryFileMenu
        | GitMessage::PreviewHistoryFile(_)
        | GitMessage::CopyHistoryFile(_)
        | GitMessage::SelectHistoryFile(_)
        | GitMessage::RunRemote(_)
        | GitMessage::RemoteFinished { .. }) => repository::update(app, source, message),
        message => effects::update(app, source, message, desktop_git_ui::message_git::controller::update),
    }
}

pub(crate) fn reveal_path(
    client: Result<vw_gateway_client::GatewayClient, String>,
    path: String,
) -> Task<Message> {
    use crate::app::message::ViewMessage;

    Task::perform(
        async move {
            let result = match client {
                Ok(client) => {
                    crate::app::config::reveal_gateway_path(client.endpoint(), &path).await
                }
                Err(error) => Err(error),
            };
            ViewMessage::PathRevealFinished { path, result }
        },
        |msg| Message::View(Box::new(msg)),
    )
}

#[cfg(test)]
#[path = "diff_tests.rs"]
mod diff_tests;

#[cfg(test)]
#[path = "modal_tests.rs"]
mod modal_tests;

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod refresh_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod repository_tests;

pub(crate) mod diff;

#[cfg(test)]
mod modal;

#[cfg(test)]
mod refresh;
