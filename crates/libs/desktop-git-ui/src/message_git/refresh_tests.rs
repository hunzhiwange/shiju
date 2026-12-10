use crate::git_panel::{ops::DiffFileMeta, utils::FileStatus};
use crate::message_git::controller::{self, Context};
use crate::message_git::messages::GitMessage;
use crate::state::State as Fixture;

fn test_app() -> Fixture {
    Fixture::default()
}

fn update(app: &mut Fixture, ctx: &Context, message: GitMessage) {
    let _ = controller::update(app, ctx, &mut Vec::new(), message);
}

#[test]
fn diff_file_metas_ready_ignores_stale_repo_path() {
    let mut app = Fixture {
        git_diff_file_metas_repo_path: Some("/current".to_string()),
        git_diff_file_metas_loading: true,
        ..Default::default()
    };

    update(
        &mut app,
        &Context::default(),
        GitMessage::DiffFileMetasReady { repo_path: Some("/old".to_string()), metas: Vec::new() },
    );

    assert!(app.git_diff_file_metas.is_empty());
    assert!(app.git_diff_file_metas_loading);
}
#[test]
fn diff_file_metas_ready_clears_cached_diff_contents() {
    let mut app = Fixture {
        git_diff_file_metas_repo_path: Some("/repo".to_string()),
        git_diff_file_metas_loading: true,
        ..Default::default()
    };
    app.git_diff_contents.insert("old.rs".to_string(), ("old".to_string(), "new".to_string()));
    app.git_diff_contents_loading.insert("pending.rs".to_string());

    update(
        &mut app,
        &Context::default(),
        GitMessage::DiffFileMetasReady { repo_path: Some("/repo".to_string()), metas: Vec::new() },
    );

    assert!(!app.git_diff_file_metas_loading);
    assert!(app.git_diff_file_metas.is_empty());
    assert!(app.git_diff_contents.is_empty());
    assert!(app.git_diff_contents_loading.is_empty());
}

fn diff_meta(path: &str, insertions: usize) -> DiffFileMeta {
    DiffFileMeta {
        path: path.into(),
        status: FileStatus::Modified,
        submodule_needs_commit: false,
        #[cfg(not(target_arch = "wasm32"))]
        old_oid: None,
        old_size: 10,
        new_size: 20,
        new_exists: true,
        insertions,
        deletions: 0,
    }
}

fn refresh_metas(app: &mut Fixture, ctx: &Context, metas: Vec<DiffFileMeta>) {
    update(app, ctx, GitMessage::RefreshDiffFileMetas);
    update(app, ctx, GitMessage::DiffFileMetasReady { repo_path: ctx.repo_path.clone(), metas });
}

#[test]
fn diff_refresh_selects_new_files_and_preserves_manual_exclusions() {
    let mut app = test_app();
    let ctx = Context { repo_path: Some("/repo".into()), ..Context::default() };
    refresh_metas(&mut app, &ctx, vec![diff_meta("keep.rs", 2), diff_meta("binary.dat", 0)]);

    let mut selected: Vec<_> = app.staged_files_selected.iter().map(String::as_str).collect();
    selected.sort_unstable();
    assert_eq!(selected, ["binary.dat", "keep.rs"]);

    update(&mut app, &ctx, GitMessage::ToggleStageFile("keep.rs".into(), false));
    refresh_metas(&mut app, &ctx, vec![diff_meta("keep.rs", 3), diff_meta("new.rs", 1)]);

    assert_eq!(app.staged_files_selected, ["new.rs"]);
}

#[test]
fn submodule_selection_requires_a_new_reference() {
    let mut app = test_app();
    let ctx = Context { repo_path: Some("/repo".into()), ..Context::default() };
    let mut submodule = diff_meta("deps/nested", 0);
    submodule.submodule_needs_commit = true;
    refresh_metas(&mut app, &ctx, vec![submodule.clone()]);
    update(&mut app, &ctx, GitMessage::ToggleStageFile(submodule.path.clone(), true));
    update(
        &mut app,
        &ctx,
        GitMessage::SetVisibleFilesSelected { files: vec![submodule.path.clone()], selected: true },
    );
    assert!(app.staged_files_selected.is_empty());

    submodule.submodule_needs_commit = false;
    refresh_metas(&mut app, &ctx, vec![submodule.clone()]);
    assert_eq!(app.staged_files_selected, ["deps/nested"]);
    update(&mut app, &ctx, GitMessage::ToggleStageFile(submodule.path.clone(), false));
    assert!(app.staged_files_selected.is_empty());
    update(&mut app, &ctx, GitMessage::ToggleStageFile(submodule.path.clone(), true));
    assert_eq!(app.staged_files_selected, ["deps/nested"]);

    submodule.submodule_needs_commit = true;
    refresh_metas(&mut app, &ctx, vec![submodule]);
    assert!(app.staged_files_selected.is_empty());
}

#[test]
fn diff_refresh_selects_same_named_file_in_a_different_repository() {
    let mut app = test_app();
    let mut ctx = Context { repo_path: Some("/first".into()), ..Context::default() };
    refresh_metas(&mut app, &ctx, vec![diff_meta("shared.rs", 1), diff_meta("old.rs", 1)]);
    update(&mut app, &ctx, GitMessage::ToggleStageFile("shared.rs".into(), false));

    ctx.repo_path = Some("/second".into());
    refresh_metas(&mut app, &ctx, vec![diff_meta("shared.rs", 1)]);

    assert_eq!(app.staged_files_selected, ["shared.rs"]);
}
