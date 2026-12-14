use super::{update as domain_update, RepositoryMessage as GitMessage, Effect};
use crate::git_panel::repository_ops::{RepositoryState, RepositorySnapshot, HistoryDetail};
fn update(state: &mut RepositoryState, message: GitMessage) {
    let path = state.repo_path.clone();
    let _ = domain_update(state, &mut None, path, false, Err("unused gateway".into()), &mut Vec::<Effect>::new(), message);
}
#[test]
fn history_results_ignore_old_generation_and_old_commit_selection() {
    let mut state = RepositoryState::default();
    let project = tempfile::tempdir().expect("temporary repository");
    let _repo = git2::Repository::init(project.path()).expect("init repository");
    let path = project.path().to_string_lossy().into_owned();
    state.repo_path = Some(path.clone());
    state.generation = 2;
    state.loading = true;
    update(
        &mut state,
        GitMessage::RepositoryReady {
            path: path.clone(),
            generation: 1,
            result: Ok(RepositorySnapshot { branch: Some("stale".into()), ..Default::default() }),
        },
    );
    assert!(state.loading);
    assert!(state.snapshot.branch.is_none());
    state.selected = Some("newer".into());
    state.detail_loading = true;
    update(
        &mut state,
        GitMessage::HistoryDetailReady {
            path,
            generation: 2,
            sha: "older".into(),
            result: Ok(HistoryDetail { message: "stale".into(), files: vec![] }),
        },
    );
    assert!(state.detail_loading);
    assert!(state.detail.is_none());
}
#[test]
fn history_file_selection_expands_one_file_and_closes_others() {
    let mut state = RepositoryState::default();
    update(&mut state, GitMessage::SelectHistoryFile(0));
    assert_eq!(state.selected_file, Some(0));
    update(&mut state, GitMessage::SelectHistoryFile(1));
    assert_eq!(state.selected_file, Some(1));
    update(&mut state, GitMessage::SelectHistoryFile(1));
    assert_eq!(state.selected_file, None);
}

#[test]
fn history_hash_copy_targets_the_clicked_commit_and_renews_its_feedback() {
    use super::history::Message;
    use crate::git_panel::repository_ops::HistoryCopyKind;

    let sha = format!("12345678{}", "a".repeat(32));
    let selected = "a".repeat(40);
    let mut state = RepositoryState::default();
    state.repo_path = Some("repo".into());
    state.selected = Some(selected.clone());
    state.snapshot.commits.push(vw_api_git::GitHistoryCommitDto {
        sha: sha.clone(),
        summary: "another commit".into(),
        author: "author".into(),
        time: 0,
    });

    fn send(state: &mut RepositoryState, message: Message) -> Vec<Effect> {
        let mut effects = Vec::new();
        let _ = domain_update(
            state,
            &mut None,
            Some("repo".into()),
            false,
            Err("unused gateway".into()),
            &mut effects,
            GitMessage::History(message),
        );
        effects
    }

    let kind = HistoryCopyKind::ShortHash;
    let first = send(&mut state, Message::Copy(sha.clone(), kind)).pop();
    let Some(Effect::CopyHistoryHash(first, text)) = first else {
        panic!("expected short hash clipboard write");
    };
    assert_eq!(text, "12345678");
    assert_eq!(state.selected.as_deref(), Some(selected.as_str()));
    assert!(state.copied_hashes.is_empty());
    let effects = send(&mut state, Message::HashCopyFinished(first.clone(), true));
    assert!(matches!(effects.as_slice(), [Effect::ScheduleHashCopyExpiry(_)]));

    let second = send(&mut state, Message::Copy(sha.clone(), kind)).pop();
    let Some(Effect::CopyHistoryHash(second, _)) = second else {
        panic!("expected repeated clipboard write");
    };
    let _ = send(&mut state, Message::HashCopyFinished(second.clone(), true));
    let _ = send(&mut state, Message::HashCopyExpired(first));
    assert!(state.copied_hashes.contains_key(&(sha, kind)));
    let _ = send(&mut state, Message::HashCopyExpired(second));
    assert!(state.copied_hashes.is_empty());
}

#[test]
fn remote_animation_advances_only_while_syncing() {
    let mut state = RepositoryState::default();
    assert!(!super::advance_remote_animation(&mut state));
    assert_eq!(state.remote_animation_frame, 0);
    state.remote_busy = true;
    assert!(super::advance_remote_animation(&mut state));
    assert_eq!(state.remote_animation_frame, 1);
    state.remote_busy = false;
    assert!(!super::advance_remote_animation(&mut state));
    assert_eq!(state.remote_animation_frame, 1);
}

#[test]
fn unchanged_remote_operations_keep_history_and_skip_worktree_refresh() {
    use vw_api_git::{GitHistoryCommitDto, GitRemoteAction, GitTrackingStatus};

    let mut state = RepositoryState::default();
    state.repo_path = Some("repo".into());
    state.snapshot.branch = Some("main".into());
    state.snapshot.commits.push(GitHistoryCommitDto {
        sha: "head".into(),
        summary: "summary".into(),
        author: "author".into(),
        time: 0,
    });
    state.selected = Some("head".into());
    state.detail = Some(HistoryDetail { message: "message".into(), files: vec![] });

    for action in [GitRemoteAction::Push, GitRemoteAction::Fetch, GitRemoteAction::Pull] {
        let mut effects = vec![];
        state.remote_busy = true;
        state.snapshot.ahead_behind = Some((1, 0));
        let task = domain_update(
            &mut state,
            &mut None,
            Some("repo".into()),
            false,
            Err("unused gateway".into()),
            &mut effects,
            GitMessage::RemoteFinished {
                path: "repo".into(),
                action,
                result: Ok(Some(GitTrackingStatus {
                    branch: "main".into(),
                    head_sha: "head".into(),
                    ahead_behind: (0, 0),
                })),
            },
        );
        assert!(iced_runtime::task::into_stream(task).is_none());
        assert!(matches!(effects.as_slice(), [Effect::Toast { success: true, .. }]));
        assert!(!state.remote_busy);
        assert!(state.snapshot.upstream);
        assert_eq!(state.snapshot.ahead_behind, Some((0, 0)));
        assert!(state.detail.is_some());
    }
    update(&mut state, GitMessage::SelectHistoryCommit("head".into()));
    assert!(state.detail.is_some());
}

#[test]
fn pull_refreshes_files_only_for_the_current_checkout() {
    for (current, refresh) in [("repo", true), ("other", false)] {
        let mut state = RepositoryState::default();
        let mut effects = vec![];
        let _ = domain_update(
            &mut state,
            &mut None,
            Some(current.into()),
            false,
            Err("unused gateway".into()),
            &mut effects,
            GitMessage::RemoteFinished {
                path: "repo".into(),
                action: vw_api_git::GitRemoteAction::Pull,
                result: Ok(None),
            },
        );
        assert_eq!(effects.iter().any(|e| matches!(e, Effect::RefreshAfterMutation)), refresh);
    }
}
