use super::{GitMessage, Source};
use crate::app::{App, Message};
use desktop_git_ui::message_git::repository::history::{self, HashCopy};
use desktop_git_ui::message_git::repository::{self, Effect, RepositoryMessage as Local};
use iced::Task;

pub(super) fn update(app: &mut App, source: Source, message: GitMessage) -> Task<Message> {
    let message = match message {
        GitMessage::RemoteAnimationTick => {
            return if repository::advance_remote_animation(
                &mut source.state_mut(app).git_repository,
            ) {
                schedule_animation_tick(source)
            } else {
                Task::none()
            };
        }
        GitMessage::ShowHistory(value) => Local::ShowHistory(value),
        GitMessage::RefreshRepository => Local::RefreshRepository,
        GitMessage::LoadMoreHistory => Local::LoadMoreHistory,
        GitMessage::RepositoryReady { path, generation, result } => {
            Local::RepositoryReady { path, generation, result }
        }
        GitMessage::SelectHistoryCommit(value) => Local::SelectHistoryCommit(value),
        GitMessage::History(value) => Local::History(value),
        GitMessage::HistoryDetailReady { path, generation, sha, result } => {
            Local::HistoryDetailReady { path, generation, sha, result }
        }
        GitMessage::SelectHistoryFile(value) => Local::SelectHistoryFile(value),
        GitMessage::OpenHistoryFileMenu(value) => Local::OpenHistoryFileMenu(value),
        GitMessage::CloseHistoryFileMenu => Local::CloseHistoryFileMenu,
        GitMessage::PreviewHistoryFile(value) => Local::PreviewHistoryFile(value),
        GitMessage::CopyHistoryFile(value) => Local::CopyHistoryFile(value),
        GitMessage::RunRemote(value) => Local::RunRemote(value),
        GitMessage::RemoteFinished { path, action, result } => {
            Local::RemoteFinished { path, action, result }
        }
        _ => unreachable!("unexpected repository message"),
    };
    let path = source.repo_path(app);
    let show_changes = path.is_some() && matches!(message, Local::ShowHistory(false));
    let gateway = source.client(app).map(|client| {
        let scope = client.endpoint().tenant_scope().clone();
        (client, scope)
    }).map_err(Into::into);
    let mut effects = Vec::new();
    let git = source.state_mut(app);
    let task = repository::update(
        &mut git.git_repository,
        &mut git.selected_branch,
        path,
        git.git_commit_in_progress,
        gateway,
        &mut effects,
        message,
    )
    .map(move |message| {
        source.message(match message {
            Local::ShowHistory(value) => GitMessage::ShowHistory(value),
            Local::RefreshRepository => GitMessage::RefreshRepository,
            Local::LoadMoreHistory => GitMessage::LoadMoreHistory,
            Local::RepositoryReady { path, generation, result } => {
                GitMessage::RepositoryReady { path, generation, result }
            }
            Local::SelectHistoryCommit(value) => GitMessage::SelectHistoryCommit(value),
            Local::History(value) => GitMessage::History(value),
            Local::HistoryDetailReady { path, generation, sha, result } => {
                GitMessage::HistoryDetailReady { path, generation, sha, result }
            }
            Local::SelectHistoryFile(value) => GitMessage::SelectHistoryFile(value),
            Local::OpenHistoryFileMenu(value) => GitMessage::OpenHistoryFileMenu(value),
            Local::CloseHistoryFileMenu => GitMessage::CloseHistoryFileMenu,
            Local::PreviewHistoryFile(value) => GitMessage::PreviewHistoryFile(value),
            Local::CopyHistoryFile(value) => GitMessage::CopyHistoryFile(value),
            Local::RunRemote(value) => GitMessage::RunRemote(value),
            Local::RemoteFinished { path, action, result } => {
                GitMessage::RemoteFinished { path, action, result }
            }
        })
    });
    let mut tasks = vec![task];
    if show_changes {
        tasks.push(Task::done(source.message(GitMessage::RefreshChangedFiles)));
        tasks.push(Task::done(source.message(GitMessage::RefreshDiffFileMetas)));
    }
    for effect in effects {
        let task = match effect {
            Effect::CopyCode(content) => Task::done(Message::CopyCode(content)),
            Effect::CopyHistoryHash(copy, text) => copy_history_hash(source, copy, text),
            Effect::ScheduleHashCopyExpiry(copy) => crate::app::message::after(
                std::time::Duration::from_secs(2),
                source.message(GitMessage::History(history::Message::HashCopyExpired(copy))),
            ),
            Effect::PreviewSnapshot { key, path, title, content } => {
                #[cfg(not(target_arch = "wasm32"))]
                if !source.is_inline() {
                    tasks.push(crate::app::git_workbench::preview_snapshot(
                        app, key, path, title, content,
                    ));
                    continue;
                }
                Task::done(Message::Preview(Box::new(crate::app::message::PreviewMessage::OpenSnapshot {
                    key,
                    path,
                    title,
                    content,
                })))
            }
            Effect::Toast { success, message } => app.show_message_toast(
                if success {
                    crate::app::state::ToastKind::Success
                } else {
                    crate::app::state::ToastKind::Error
                },
                message.message(),
            ),
            Effect::RefreshAfterMutation => {
                source.after_mutation(app)
            }
            Effect::ScheduleAnimationTick => schedule_animation_tick(source),
        };
        tasks.push(task);
    }
    Task::batch(tasks)
}

fn schedule_animation_tick(source: Source) -> Task<Message> {
    crate::app::message::after(
        std::time::Duration::from_millis(
            crate::app::components::status_animation::ACTIVITY_ANIMATION_INTERVAL_MS,
        ),
        source.message(GitMessage::RemoteAnimationTick),
    )
}

fn copy_history_hash(source: Source, copy: HashCopy, text: String) -> Task<Message> {
    #[cfg(not(target_arch = "wasm32"))]
    let task = crate::app::message::write_native_clipboard(text).map(|result| result.is_ok());
    #[cfg(target_arch = "wasm32")]
    let task = iced::clipboard::write(text).chain(Task::done(true));

    task.map(move |success| {
        source.message(GitMessage::History(history::Message::HashCopyFinished(copy.clone(), success)))
    })
}
