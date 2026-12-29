use super::super::{Commands, CommandsUpdate, Icon, IconUpdate};
use super::*;
use git2::Repository;
use std::ffi::OsString;
use std::path::Path;
use tempfile::TempDir;
use uuid::Uuid;

struct PathGuard {
    old: Option<OsString>,
}

impl PathGuard {
    fn without_git() -> Self {
        let old = std::env::var_os("PATH");
        unsafe { std::env::set_var("PATH", "") };
        Self { old }
    }
}

impl Drop for PathGuard {
    fn drop(&mut self) {
        match &self.old {
            Some(value) => unsafe { std::env::set_var("PATH", value) },
            None => unsafe { std::env::remove_var("PATH") },
        }
    }
}

fn signature() -> git2::Signature<'static> {
    git2::Signature::now("Vibe Window", "vw@example.com").expect("signature")
}

fn commit_tree(repo: &Repository, message: &str) -> git2::Oid {
    let tree_id = {
        let mut index = repo.index().expect("index");
        index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).expect("add all");
        index.write().expect("index write");
        index.write_tree().expect("tree")
    };
    let tree = repo.find_tree(tree_id).expect("tree");
    let sig = signature();
    let parents = repo
        .head()
        .ok()
        .and_then(|head| head.peel_to_commit().ok())
        .into_iter()
        .collect::<Vec<_>>();
    let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parent_refs).expect("commit")
}

fn repo_with_initial_commit(path: &Path) -> Repository {
    let repo = Repository::init(path).expect("repo init");
    std::fs::write(path.join("README.md"), "demo\n").expect("readme");
    commit_tree(&repo, "initial");
    repo
}

fn add_linked_worktree(repo: &Repository, name: &str, path: &Path) {
    let opts = git2::WorktreeAddOptions::new();
    repo.worktree(name, path, Some(&opts)).expect("linked worktree");
}

#[test]
fn project_id_is_deterministic_for_path() {
    let path = Path::new("/tmp/vibe-window-project");
    assert_eq!(project_id_from_directory(path), project_id_from_directory(path));
}

#[test]
fn now_ms_returns_millisecond_timestamp() {
    assert!(now_ms() > 1_000_000_000_000);
}

#[tokio::test]
async fn storage_operation_runs_without_tokio_runtime_context() {
    run_storage_operation(|| {
        assert!(tokio::runtime::Handle::try_current().is_err());
        Ok(())
    })
    .await
    .expect("storage operation should return");
}

fn project_info(updated: u64) -> Info {
    Info {
        id: "project-1".to_string(),
        worktree: "/repo/alpha".to_string(),
        vcs: Some(Vcs::Git),
        name: Some("alpha".to_string()),
        icon: None,
        commands: None,
        time: TimeInfo { created: 1, updated, initialized: None },
        sandboxes: vec!["/repo/alpha-worktree".to_string()],
    }
}

#[test]
fn project_discovery_changed_ignores_time_only_changes() {
    let previous = project_info(100);
    let next = project_info(200);

    assert!(!project_discovery_changed(&previous, &next));
}

#[test]
fn project_discovery_changed_detects_discovery_field_changes() {
    let previous = project_info(100);
    let mut next = project_info(100);
    next.sandboxes.push("/repo/alpha-feature".to_string());

    assert!(project_discovery_changed(&previous, &next));
}

#[test]
fn project_id_changes_for_different_paths() {
    let first = Path::new("/tmp/vibe-window-project-a");
    let second = Path::new("/tmp/vibe-window-project-b");

    assert_ne!(project_id_from_directory(first), project_id_from_directory(second));
}

#[test]
fn project_id_canonicalizes_existing_path_aliases() {
    let temp = TempDir::new().expect("tempdir should create");
    let project = temp.path().join("project");
    let nested = project.join("nested");
    std::fs::create_dir_all(&nested).expect("nested directory should create");

    assert_eq!(project_id_from_directory(&project), project_id_from_directory(&nested.join("..")));
}

#[test]
fn find_git_entry_accepts_worktree_file_marker() {
    let temp = TempDir::new().expect("tempdir should create");
    let root = temp.path().join("repo");
    let nested = root.join("src");
    std::fs::create_dir_all(&nested).expect("nested directory should create");
    std::fs::write(root.join(".git"), "gitdir: ../metadata/worktrees/repo")
        .expect("git marker should write");

    let (found_root, git_entry) = find_git_entry(&nested).expect("git marker should be found");
    assert_eq!(found_root, root);
    assert_eq!(git_entry, found_root.join(".git"));
}

#[test]
fn find_git_entry_returns_none_without_marker_in_ancestors() {
    let temp = TempDir::new().expect("tempdir should create");
    let nested = temp.path().join("project").join("src");
    std::fs::create_dir_all(&nested).expect("nested directory should create");

    assert!(find_git_entry(&nested).is_none());
}

#[test]
fn project_discovery_changed_detects_user_visible_fields() {
    let previous = project_info(100);

    let mut renamed = previous.clone();
    renamed.name = Some("renamed".to_string());
    assert!(project_discovery_changed(&previous, &renamed));

    let mut icon = previous.clone();
    icon.icon =
        Some(Icon { url: Some("data:image/png;base64,xx".to_string()), ..Default::default() });
    assert!(project_discovery_changed(&previous, &icon));

    let mut commands = previous.clone();
    commands.commands = Some(Commands { start: Some("cargo run".to_string()) });
    assert!(project_discovery_changed(&previous, &commands));
}

#[test]
fn project_discovery_changed_detects_worktree_and_vcs_changes() {
    let previous = project_info(100);

    let mut worktree = previous.clone();
    worktree.worktree = "/repo/beta".to_string();
    assert!(project_discovery_changed(&previous, &worktree));

    let mut vcs = previous.clone();
    vcs.vcs = None;
    assert!(project_discovery_changed(&previous, &vcs));
}

fn stored_project(id: &str, sandbox: &Path) -> Info {
    Info {
        id: id.to_string(),
        worktree: sandbox.to_string_lossy().to_string(),
        vcs: None,
        name: None,
        icon: None,
        commands: None,
        time: TimeInfo { created: 1, updated: 1, initialized: None },
        sandboxes: vec![sandbox.to_string_lossy().to_string(), "/definitely/missing".to_string()],
    }
}

#[tokio::test]
async fn update_list_sandbox_and_initialized_round_trip() {
    let temp = TempDir::new().expect("tempdir should create");
    let id = format!("test-project-{}", Uuid::new_v4());
    let sandbox = temp.path().join("sandbox");
    std::fs::create_dir_all(&sandbox).expect("sandbox should create");
    let info = stored_project(&id, &sandbox);

    crate::store_local_test_project(&info).expect("project should write");
    let scope = crate::project_scope_for_default_tenant(id.as_str())
        .expect("project scope should build");

    let updated = update(
        &scope,
        UpdateInput {
            project_id: id.clone(),
            name: Some(Some("Demo".to_string())),
            icon: Some(IconUpdate {
                url: Some(Some("https://example.test/icon.png".to_string())),
                override_icon: Some(Some(String::new())),
                color: Some(Some("#fff".to_string())),
            }),
            commands: Some(CommandsUpdate { start: Some(Some("cargo run".to_string())) }),
        },
    )
    .await
    .expect("project should update");
    assert_eq!(updated.name.as_deref(), Some("Demo"));
    assert_eq!(updated.icon.as_ref().and_then(|i| i.override_icon.as_deref()), None);
    assert_eq!(updated.commands.as_ref().and_then(|c| c.start.as_deref()), Some("cargo run"));

    let listed = list(&crate::default_tenant_scope())
        .await
        .expect("projects should list");
    let listed_project = listed.iter().find(|p| p.id == id).expect("project should be listed");
    assert_eq!(listed_project.sandboxes, vec![sandbox.to_string_lossy().to_string()]);

    let sandbox2 = temp.path().join("sandbox2");
    std::fs::create_dir_all(&sandbox2).expect("second sandbox should create");
    let sandbox2_s = sandbox2.to_string_lossy().to_string();
    let added = add_sandbox(&scope, &sandbox2_s).await.expect("sandbox add");
    assert!(added.sandboxes.iter().any(|p| p == &sandbox2_s));
    let added_again = add_sandbox(&scope, &sandbox2_s).await.expect("sandbox add");
    assert_eq!(added_again.sandboxes.iter().filter(|p| *p == &sandbox2_s).count(), 1);

    let existing = sandboxes(&scope).await.expect("sandboxes should read");
    assert!(existing.iter().any(|p| p == &sandbox2_s));

    let removed = remove_sandbox(&scope, &sandbox2_s).await.expect("sandbox remove");
    assert!(!removed.sandboxes.iter().any(|p| p == &sandbox2_s));

    set_initialized(&scope).await.expect("project should initialize");
    let initialized = crate::read_local_test_project(&id)
        .expect("project should read")
        .expect("project should exist");
    assert!(initialized.time.initialized.is_some());

    let cleared = update(
        &scope,
        UpdateInput {
            project_id: id.clone(),
            name: None,
            icon: None,
            commands: Some(CommandsUpdate { start: Some(Some(String::new())) }),
        },
    )
    .await
    .expect("project should clear commands");
    assert!(cleared.commands.is_none());

    crate::remove_local_test_project(&id).expect("cleanup should succeed");
}

#[tokio::test]
async fn sandboxes_returns_empty_for_missing_project() {
    let id = format!("missing-project-{}", Uuid::new_v4());
    let scope = crate::project_scope_for_default_tenant(id)
        .expect("project scope should build");
    assert!(sandboxes(&scope).await.expect("missing project should be empty").is_empty());
}

#[tokio::test]
async fn get_filters_missing_sandbox_paths() {
    let temp = TempDir::new().expect("tempdir should create");
    let id = format!("get-project-{}", Uuid::new_v4());
    let sandbox = temp.path().join("sandbox");
    std::fs::create_dir(&sandbox).expect("sandbox should create");
    let info = stored_project(&id, &sandbox);
    crate::store_local_test_project(&info).expect("project should write");
    let scope = crate::project_scope_for_default_tenant(id.as_str())
        .expect("project scope should build");

    let loaded = get(&scope).await.expect("project should read").expect("project should exist");
    assert_eq!(loaded.sandboxes, vec![sandbox.to_string_lossy().to_string()]);

    crate::remove_local_test_project(&id).expect("cleanup should succeed");
}

#[tokio::test]
async fn update_rejects_project_id_outside_scope() {
    let scope = crate::project_scope_for_default_tenant("scope-project")
        .expect("project scope should build");

    let error = update(
        &scope,
        UpdateInput {
            project_id: "different-project".to_string(),
            name: None,
            icon: None,
            commands: None,
        },
    )
    .await
    .expect_err("mismatched project id should fail");

    assert_eq!(error.to_string(), "project update id must match project scope");
}

#[tokio::test]
async fn update_preserves_omitted_nested_fields_and_clears_explicit_fields() {
    let temp = TempDir::new().expect("tempdir should create");
    let id = format!("partial-update-project-{}", Uuid::new_v4());
    let sandbox = temp.path().join("sandbox");
    std::fs::create_dir(&sandbox).expect("sandbox should create");
    let mut info = stored_project(&id, &sandbox);
    info.name = Some("Original".to_string());
    info.icon = Some(Icon {
        url: Some("https://example.test/original.png".to_string()),
        override_icon: Some("custom-icon".to_string()),
        color: Some("#123456".to_string()),
    });
    info.commands = Some(Commands { start: Some("cargo run".to_string()) });
    crate::store_local_test_project(&info).expect("project should write");
    let scope = crate::project_scope_for_default_tenant(id.as_str())
        .expect("project scope should build");

    let updated = update(
        &scope,
        UpdateInput {
            project_id: id.clone(),
            name: Some(None),
            icon: Some(IconUpdate { url: None, override_icon: Some(None), color: None }),
            commands: Some(CommandsUpdate { start: None }),
        },
    )
    .await
    .expect("project should update");

    assert!(updated.name.is_none());
    assert_eq!(
        updated.icon,
        Some(Icon {
            url: Some("https://example.test/original.png".to_string()),
            override_icon: None,
            color: Some("#123456".to_string()),
        })
    );
    assert_eq!(updated.commands, Some(Commands { start: Some("cargo run".to_string()) }));

    crate::remove_local_test_project(&id).expect("cleanup should succeed");
}

#[tokio::test]
async fn set_initialized_returns_not_found_for_missing_project() {
    let id = format!("missing-initialized-project-{}", Uuid::new_v4());
    let scope = crate::project_scope_for_default_tenant(id.as_str())
        .expect("project scope should build");

    let error =
        set_initialized(&scope).await.expect_err("initializing a missing project should fail");
    assert_eq!(error.to_string(), format!("project not found: {id}"));
}

#[tokio::test]
async fn update_returns_not_found_for_missing_project() {
    let id = format!("missing-update-project-{}", Uuid::new_v4());
    let scope = crate::project_scope_for_default_tenant(id.as_str())
        .expect("project scope should build");

    let error = update(
        &scope,
        UpdateInput { project_id: id.clone(), name: None, icon: None, commands: None },
    )
    .await
    .expect_err("updating a missing project should fail");
    assert_eq!(error.to_string(), format!("project not found: {id}"));
}

#[tokio::test]
async fn add_sandbox_returns_not_found_for_missing_project() {
    let id = format!("missing-add-sandbox-project-{}", Uuid::new_v4());
    let scope = crate::project_scope_for_default_tenant(id.as_str())
        .expect("project scope should build");

    let error = add_sandbox(&scope, "/missing/sandbox")
        .await
        .expect_err("adding a sandbox to a missing project should fail");
    assert_eq!(error.to_string(), format!("project not found: {id}"));
}

#[tokio::test]
async fn remove_sandbox_returns_not_found_for_missing_project() {
    let id = format!("missing-remove-sandbox-project-{}", Uuid::new_v4());
    let scope = crate::project_scope_for_default_tenant(id.as_str())
        .expect("project scope should build");

    let error = remove_sandbox(&scope, "/missing/sandbox")
        .await
        .expect_err("removing a sandbox from a missing project should fail");
    assert_eq!(error.to_string(), format!("project not found: {id}"));
}

#[tokio::test]
async fn git2_project_discovery_works_without_git_executable() {
    let _async_env_lock = crate::test_support::global_async_env_lock().lock().await;

    let committed = TempDir::new().expect("committed tempdir");
    let empty = TempDir::new().expect("empty tempdir");
    let linked_root = TempDir::new().expect("linked root tempdir");
    let primary_path = linked_root.path().join("primary");
    let linked_path = linked_root.path().join("linked-wt");
    std::fs::create_dir_all(&primary_path).expect("primary dir");

    repo_with_initial_commit(committed.path());
    Repository::init(empty.path()).expect("empty repo");

    let primary = repo_with_initial_commit(&primary_path);
    add_linked_worktree(&primary, "linked-discovery", &linked_path);
    drop(primary);

    let tenant = crate::default_tenant_scope();
    let _path = PathGuard::without_git();

    let (committed_info, _) =
        from_directory(&tenant, committed.path()).await.expect("committed discover");
    assert_eq!(committed_info.vcs, Some(Vcs::Git));
    assert_eq!(committed_info.id, project_id_from_directory(committed.path()));

    let (empty_first, _) = from_directory(&tenant, empty.path()).await.expect("empty discover");
    assert_eq!(empty_first.vcs, Some(Vcs::Git));
    assert!(!empty_first.id.is_empty());
    let (empty_second, _) = from_directory(&tenant, empty.path()).await.expect("empty rediscover");
    assert_eq!(empty_second.vcs, Some(Vcs::Git));
    assert_eq!(empty_second.id, empty_first.id);

    let (linked_info, linked_sandbox) =
        from_directory(&tenant, &linked_path).await.expect("linked worktree discover");
    let (primary_info, _) = from_directory(&tenant, &primary_path).await.expect("primary discover");
    assert_eq!(linked_info.vcs, Some(Vcs::Git));
    assert_eq!(linked_info.id, primary_info.id);
    assert_eq!(linked_info.worktree, primary_path.canonicalize().unwrap().to_str().unwrap());
    assert_eq!(linked_info.sandboxes, vec![linked_sandbox]);

    let _ = crate::remove_local_test_project(&committed_info.id);
    let _ = crate::remove_local_test_project(&empty_first.id);
    let _ = crate::remove_local_test_project(&linked_info.id);
}

#[tokio::test]
async fn independent_clones_ignore_copied_project_id_and_preserve_registered_project() {
    let temp = TempDir::new().expect("tempdir");
    let source = temp.path().join("source");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    let source_repo = repo_with_initial_commit(&source);
    let legacy_id = source_repo.head().unwrap().target().unwrap().to_string();
    for checkout in [&first, &second] {
        let repo =
            Repository::clone(source.to_str().unwrap(), checkout).expect("clone from source");
        assert_eq!(repo.head().unwrap().target().unwrap().to_string(), legacy_id);
        std::fs::write(repo.path().join("vibewindow"), &legacy_id).expect("old cached ID");
    }

    let first = first.canonicalize().expect("canonical first checkout");
    let second = second.canonicalize().expect("canonical second checkout");
    let mut registered = stored_project(&legacy_id, &first);
    registered.vcs = Some(Vcs::Git);
    registered.name = Some("Registered checkout".to_string());
    crate::store_local_test_project(&registered).expect("store legacy project");
    let tenant = crate::default_tenant_scope();

    let (copy, _) =
        from_directory_with_work_properties(&tenant, &second, None).await.expect("open copy first");
    let (original, _) =
        from_directory_with_work_properties(&tenant, &first, None).await.expect("open original");
    let (reopened, _) =
        from_directory_with_work_properties(&tenant, &second, None).await.expect("reopen copy");
    assert_ne!(copy.id, legacy_id);
    assert_eq!(copy.worktree, second.to_str().unwrap());
    assert_eq!(copy.name, None);
    assert_eq!(original.id, legacy_id);
    assert_eq!(original.worktree, first.to_str().unwrap());
    assert_eq!(original.name, registered.name);
    assert_eq!(reopened.id, copy.id);
    assert_eq!(reopened.worktree, copy.worktree);

    crate::remove_local_test_project(&copy.id).expect("remove copy");
    crate::remove_local_test_project(&original.id).expect("remove original");
}

#[tokio::test]
async fn plain_directory_inside_git_checkout_keeps_its_own_project_on_reopen() {
    let temp = TempDir::new().expect("tempdir");
    let root = temp.path().join("bloodshot");
    Repository::init(&root).expect("init parent repository");
    let child = root.join("target/talk");
    std::fs::create_dir_all(&child).expect("create nested directory");
    let tenant = crate::default_tenant_scope();
    let (parent, _) = from_directory(&tenant, &root).await.expect("open parent");
    let (project, sandbox) = from_directory_with_work_properties(&tenant, &child, None)
        .await
        .expect("register nested directory");
    assert_ne!(project.id, parent.id);
    assert_eq!(project.worktree, child.to_str().unwrap());
    assert_eq!(sandbox, project.worktree);
    assert_eq!(project.vcs, None);
    let (reopened, _) = from_directory(&tenant, &child).await.expect("reopen nested directory");
    assert_eq!(reopened.id, project.id);

    crate::remove_local_test_project(&project.id).expect("remove child");
    crate::remove_local_test_project(&parent.id).expect("remove parent");
}

#[tokio::test]
async fn plain_project_copies_have_separate_ids_and_reopen_by_directory() {
    let temp = TempDir::new().expect("tempdir");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    for directory in [&first, &second] {
        std::fs::create_dir(directory).expect("create directory");
        std::fs::write(directory.join("README.md"), "same content").expect("write content");
    }
    let tenant = crate::default_tenant_scope();
    let (first, _) = from_directory(&tenant, &first).await.expect("open first directory");
    let (copy, _) = from_directory(&tenant, &second).await.expect("open second directory");
    let (reopened, _) = from_directory(&tenant, second.join(".")).await.expect("reopen copy");
    assert_ne!(first.id, copy.id);
    assert_eq!(reopened.id, copy.id);

    crate::remove_local_test_project(&first.id).expect("remove first");
    crate::remove_local_test_project(&copy.id).expect("remove copy");
}

#[test]
fn builtin_workspace_registration_preserves_existing_project_identity() -> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let store = crate::store::ProjectStore::new(agent_database::GlobalDatabase::new(
        home.path().join("projects.sqlite3"),
    )?)?;
    let tenant = TenantScope::default();
    let directory = config_runtime_paths::builtin_workspace_project_dir(home.path());

    ensure_builtin_workspace_project(&store, home.path())?;
    assert!(directory.is_dir());
    let projects = store.list(&tenant)?;
    assert_eq!(projects.len(), 1);
    let mut existing = projects.into_iter().next().unwrap();
    assert_eq!(Path::new(&existing.worktree), directory.as_path());
    assert_eq!(existing.name.as_deref(), Some("workspace"));

    store.delete(&ProjectScope::new(tenant.clone(), ProjectId::from(existing.id.as_str()))?)?;
    existing.id = "existing-git-project".to_owned();
    existing.name = Some("Old name".to_owned());
    existing.vcs = Some(Vcs::Git);
    store.create(&tenant, &existing)?;

    ensure_builtin_workspace_project(&store, home.path())?;
    ensure_builtin_workspace_project(&store, home.path())?;
    existing.name = Some("workspace".to_owned());
    assert_eq!(store.list(&tenant)?, vec![existing]);
    Ok(())
}
