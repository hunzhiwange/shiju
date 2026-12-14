use crate::git_panel::repository_ops;
use iced::Task;

pub mod history;

#[derive(Debug, Clone)]
pub enum RepositoryMessage {
    ShowHistory(bool),
    RefreshRepository,
    LoadMoreHistory,
    RepositoryReady {
        path: String,
        generation: u64,
        result:
            Result<repository_ops::RepositorySnapshot, desktop_i18n::workflow::Feedback>,
    },
    SelectHistoryCommit(String),
    History(history::Message),
    HistoryDetailReady {
        path: String,
        generation: u64,
        sha: String,
        result: Result<repository_ops::HistoryDetail, desktop_i18n::workflow::Feedback>,
    },
    SelectHistoryFile(usize),
    OpenHistoryFileMenu(usize),
    CloseHistoryFileMenu,
    PreviewHistoryFile(usize),
    CopyHistoryFile(usize),
    RunRemote(repository_ops::RemoteAction),
    RemoteFinished {
        path: String,
        action: repository_ops::RemoteAction,
        result: Result<Option<vw_api_git::GitTrackingStatus>, desktop_i18n::workflow::Feedback>,
    },
}
pub enum Effect {
    CopyCode(String),
    CopyHistoryHash(history::HashCopy, String),
    ScheduleHashCopyExpiry(history::HashCopy),
    PreviewSnapshot { key: String, path: String, title: String, content: String },
    Toast { success: bool, message: desktop_i18n::workflow::Feedback },
    RefreshAfterMutation,
    ScheduleAnimationTick,
}

type Gateway = Result<
    (vw_gateway_client::GatewayClient, vw_api_project::TenantScopeDto),
    desktop_i18n::workflow::Feedback,
>;

async fn load_history_detail(
    gateway: Gateway,
    path: &str,
    sha: &str,
) -> Result<repository_ops::HistoryDetail, desktop_i18n::workflow::Feedback> {
    let (client, tenant_scope) = gateway?;
    let client = gateway_project::GatewayProjectClient::new(client.transport().clone());
    let context = client.git_resolve(&tenant_scope, path).await?;
    client
        .git_history_detail(&vw_api_git::GitHistoryDetailRequest {
            project_id: context.project_id,
            worktree_id: context.worktree_id,
            sha: sha.to_owned(),
        })
        .await
        .map_err(Into::into)
}

pub fn advance_remote_animation(state: &mut repository_ops::RepositoryState) -> bool {
    if !state.remote_busy {
        return false;
    }
    state.remote_animation_frame = state.remote_animation_frame.wrapping_add(1);
    true
}

pub fn update(
    state: &mut repository_ops::RepositoryState,
    selected_branch: &mut Option<String>,
    current_path: Option<String>,
    commit_in_progress: bool,
    gateway: Gateway,
    effects: &mut Vec<Effect>,
    message: RepositoryMessage,
) -> Task<RepositoryMessage> {
    match message {
        RepositoryMessage::ShowHistory(history) => {
            state.history = history && current_path.clone().is_some();
            state.commit_menu = None;
            Task::done(RepositoryMessage::RefreshRepository)
        }
        RepositoryMessage::History(message) => {
            history::update(state, current_path.as_deref(), gateway, effects, message)
                .map(RepositoryMessage::History)
        }
        RepositoryMessage::LoadMoreHistory => {
            if state.loading {
                return Task::none();
            }
            state.limit = (state.limit + 100).min(10_000);
            Task::done(RepositoryMessage::RefreshRepository)
        }
        RepositoryMessage::RefreshRepository => {
            let path = current_path.clone();
            let state = &mut (*state);
            state.generation = state.generation.wrapping_add(1);
            if state.repo_path != path {
                let history = state.history;
                let remote_busy = state.remote_busy;
                let remote_action = state.remote_action;
                let generation = state.generation;
                *state = repository_ops::RepositoryState {
                    history,
                    remote_busy,
                    remote_action,
                    generation,
                    copy_request: state.copy_request,
                    ..Default::default()
                };
            }
            state.repo_path = path.clone();
            let Some(path) = path else {
                state.history = false;
                state.loading = false;
                state.detail_loading = false;
                state.error = None;
                return Task::none();
            };
            state.limit = state.limit.max(100);
            state.loading = true;
            state.detail_loading = false;
            state.error = None;
            let generation = state.generation;
            let limit = if state.history { state.limit } else { 1 };
            Task::perform(
                async move {
                    let result = async {
                        let (client, tenant_scope) = gateway?;
                        let client =
                            gateway_project::GatewayProjectClient::new(client.transport().clone());
                        let context = client.git_resolve(&tenant_scope, &path).await?;
                        client
                            .git_repository(
                                &vw_api_git::GitRepositoryRequest {
                                    project_id: context.project_id,
                                    worktree_id: context.worktree_id,
                                    limit,
                                },
                            )
                            .await.map_err(Into::into)
                    }
                    .await;
                    (path, generation, result)
                },
                |(path, generation, result)| {
                    RepositoryMessage::RepositoryReady { path, generation, result }
                },
            )
        }
        RepositoryMessage::RepositoryReady { path, generation, result } => {
            if current_path.clone().as_deref() != Some(&path)
                || state.generation != generation
            {
                return Task::none();
            }
            let state = &mut (*state);
            state.loading = false;
            match result {
                Ok(snapshot) => {
                    (*selected_branch) = snapshot.branch.clone();
                    let selected = state
                        .selected
                        .clone()
                        .filter(|sha| snapshot.commits.iter().any(|commit| &commit.sha == sha))
                        .or_else(|| snapshot.commits.first().map(|commit| commit.sha.clone()));
                    state.snapshot = snapshot;
                    if state.history
                        && let Some(sha) = selected
                    {
                        if state.selected.as_deref() == Some(&sha) && state.detail.is_some() {
                            return Task::none();
                        }
                        return Task::done(RepositoryMessage::SelectHistoryCommit(sha));
                    }
                    state.selected = None;
                    state.detail = None;
                    state.show_full_hash = false;
                    state.commit_menu = None;
                }
                Err(error) => state.error = Some(error),
            }
            Task::none()
        }
        RepositoryMessage::SelectHistoryCommit(sha) => {
            let Some(path) = current_path.clone() else {
                return Task::none();
            };
            let state = &mut (*state);
            if state.repo_path.as_deref() != Some(&path)
                || !state.snapshot.commits.iter().any(|commit| commit.sha == sha)
            {
                return Task::none();
            }
            if state.selected.as_deref() == Some(&sha) {
                if state.detail_loading || state.detail.is_some() {
                    return Task::none();
                }
            } else {
                state.show_full_hash = false;
            }
            state.selected = Some(sha.clone());
            state.detail = None;
            state.selected_file = None;
            state.file_menu = None;
            state.commit_menu = None;
            state.detail_loading = true;
            let generation = state.generation;
            Task::perform(
                async move {
                    let result = load_history_detail(gateway, &path, &sha).await;
                    (path, generation, sha, result)
                },
                |(path, generation, sha, result)| {
                    RepositoryMessage::HistoryDetailReady { path, generation, sha, result }
                },
            )
        }
        RepositoryMessage::HistoryDetailReady { path, generation, sha, result } => {
            if current_path.clone().as_deref() != Some(&path)
                || state.generation != generation
                || state.selected.as_deref() != Some(&sha)
            {
                return Task::none();
            }
            let state = &mut (*state);
            state.detail_loading = false;
            match result {
                Ok(detail) => state.detail = Some(detail),
                Err(error) => state.error = Some(error),
            }
            Task::none()
        }
        RepositoryMessage::OpenHistoryFileMenu(index) => {
            state.file_menu = Some(index);
            Task::none()
        }
        RepositoryMessage::CloseHistoryFileMenu => {
            state.file_menu = None;
            Task::none()
        }
        action @ (RepositoryMessage::PreviewHistoryFile(_) | RepositoryMessage::CopyHistoryFile(_)) => {
            let (RepositoryMessage::PreviewHistoryFile(index) | RepositoryMessage::CopyHistoryFile(index)) =
                &action
            else {
                unreachable!()
            };
            let snapshot = state
                .detail
                .as_ref()
                .and_then(|detail| detail.files.get(*index))
                .and_then(|file| {
                    if matches!(
                        file.status,
                        vw_api_git::GitFileStatus::Deleted
                    ) {
                        file.old_content.clone()
                    } else {
                        file.new_content.clone()
                    }
                    .map(|content| (file.path.clone(), content))
                });
            state.file_menu = None;
            let Some((path, content)) = snapshot else {
                return Task::none();
            };
            if matches!(action, RepositoryMessage::CopyHistoryFile(_)) {
                { effects.push(Effect::CopyCode(content)); Task::none() }
            } else {
                let sha = state.selected.as_deref().unwrap_or_default();
                let title = format!(
                    "{} @ {}",
                    std::path::Path::new(&path).file_name().unwrap_or_default().to_string_lossy(),
                    repository_ops::short_commit_sha(sha)
                );
                let key = format!(
                    "git-history://{}/{sha}/{path}",
                    state.repo_path.as_deref().unwrap_or_default()
                );
                effects.push(Effect::PreviewSnapshot {
                    key,
                    path,
                    title,
                    content,
                });
                Task::none()
            }
        }
        RepositoryMessage::SelectHistoryFile(index) => {
            state.file_menu = None;
            state.selected_file =
                if state.selected_file == Some(index) { None } else { Some(index) };
            Task::none()
        }
        RepositoryMessage::RunRemote(action) => {
            if state.history || state.remote_busy || commit_in_progress {
                return Task::none();
            }
            let Some(path) = current_path.clone() else {
                return Task::none();
            };
            state.remote_busy = true;
            state.remote_action = Some(action);
            state.remote_animation_frame = 0;
            effects.push(Effect::ScheduleAnimationTick);
            Task::perform(
                async move {
                    let result = async {
                        let (client, tenant_scope) = gateway?;
                        let client =
                            gateway_project::GatewayProjectClient::new(client.transport().clone());
                        let context = client.git_resolve(&tenant_scope, &path).await?;
                        let response = client
                            .git_remote(&vw_api_git::GitRemoteRequest {
                                project_id: context.project_id,
                                worktree_id: context.worktree_id,
                                action,
                            })
                            .await
                            .map_err(desktop_i18n::git::remote_error)?;
                        if response.ok {
                            Ok(response.tracking)
                        } else {
                            Err("网关未完成 Git 同步".into())
                        }
                    }
                    .await;
                    (path, action, result)
                },
                |(path, action, result)| RepositoryMessage::RemoteFinished { path, action, result },
            )
        }
        RepositoryMessage::RemoteFinished { path, action, result } => {
            state.remote_busy = false;
            state.remote_action = None;
            let success = result.is_ok();
            let (tracking, message) = match result {
                Ok(tracking) => (
                    tracking,
                    desktop_i18n::workflow::Feedback::from(match action {
                        repository_ops::RemoteAction::Fetch => "获取完成",
                        repository_ops::RemoteAction::Pull => "拉取完成",
                        repository_ops::RemoteAction::Push => "推送完成",
                    }),
                ),
                Err(error) => (None, error),
            };
            effects.push(Effect::Toast { success, message });
            if current_path.as_deref() != Some(&path) {
                return Task::none();
            }
            if let Some(tracking) = tracking
                && !state.loading
                && state.repo_path.as_deref() == Some(&path)
                && state.snapshot.branch.as_deref() == Some(&tracking.branch)
                && state.snapshot.commits.first().is_some_and(|c| c.sha == tracking.head_sha)
            {
                state.snapshot.upstream = true;
                state.snapshot.ahead_behind = Some(tracking.ahead_behind);
                return Task::none();
            }
            if action != repository_ops::RemoteAction::Pull {
                return Task::done(RepositoryMessage::RefreshRepository);
            }
            effects.push(Effect::RefreshAfterMutation);
            Task::none()
        }
    }
}

#[cfg(test)]
#[path = "repository_tests.rs"]
mod tests;
