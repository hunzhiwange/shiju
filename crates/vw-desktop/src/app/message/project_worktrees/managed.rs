//! Desktop mapping for workspace lifecycle effects.
use crate::app::{App, Message};
use super::WorktreeSettingsMessage;
use iced::Task;
pub use desktop_settings_workspace::messages::ManagedMessage;

pub(super) fn finish(app: &mut App, task: Task<WorktreeSettingsMessage>, effects: Vec<desktop_settings_workspace::lifecycle::Effect>) -> Task<Message> {
    let mut tasks = Vec::new();
    for effect in effects {
        use desktop_settings_workspace::lifecycle::Effect;
        tasks.push(match effect {
            Effect::CopyPath(path) => Task::done(Message::CopyCode(path)),
            Effect::Reveal(path) => {
                let endpoint = crate::app::gateway_client_endpoint();
                Task::perform(
                    async move {
                        desktop_config::config_file_manager::open_gateway_directory_locally(&endpoint, &path).await
                    },
                    |result| Message::ProjectWorktrees(WorktreeSettingsMessage::RevealFinished(result)),
                )
            }
            Effect::Toast { success, message } => app.show_localized_toast(
                if success { crate::app::state::ToastKind::Success } else { crate::app::state::ToastKind::Error },
                message, vec![],
            ),
            Effect::Open { project, directory } => crate::app::message::project::open_existing_checkout(app, project, directory),
        });
    }
    tasks.push(task.map(|event| Message::ProjectWorktrees(event)));
    Task::batch(tasks)
}
pub(crate) fn update(app: &mut App, event: ManagedMessage) -> Task<Message> {
    let inventory_loaded = matches!(event, ManagedMessage::Loaded { .. });
    let previous_generation = app.worktree_settings.managed.generation;
    let current = crate::app::state::worktree_identity(app);
    let client = crate::app::gateway_client();
    let mut effects = Vec::new();
    let task = desktop_settings_workspace::managed::update(
        &mut app.worktree_settings, event, current,
        app.session_state.session_view_cache.navigation_generation, client, &mut effects,
    );
    let task = finish(app, task, effects);
    let state = &app.worktree_settings;
    let load_cleanup = inventory_loaded
        && previous_generation == state.managed.generation
        && !state.managed.loading
        && state.cleanup.project.is_none()
        && state.managed.inventory.as_ref().is_some_and(|group| group.project.git.is_repo);
    if load_cleanup {
        return Task::batch([task, super::cleanup::update(app, super::cleanup::CleanupMessage::Refresh)]);
    }
    task
}
