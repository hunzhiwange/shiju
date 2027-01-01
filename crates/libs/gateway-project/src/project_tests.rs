use super::*;
use crate::project;
use agent_files as file;
use axum::Json;
use axum::body::Body;
use axum::extract::{Extension, Path, Query};
use axum::http::{Request, StatusCode};
use std::ffi::OsString;
use std::path::Path as FsPath;
use tempfile::TempDir;
use tower::ServiceExt;
use uuid::Uuid;
use vw_api_project::{
    ListProjectChangeRecordsRequest, ListProjectsRequest, ProjectStatus, ResolveProjectRequest,
    UpdateProjectRequest,
};
use vw_api_transport::{ProjectId, ProjectScope, TenantScope};
use vw_api_worktree::{
    CreateWorktreeRequest, DeleteWorktreeRequest, ResetMode, ResetWorktreeRequest,
};

struct PathGuard {
    old: Option<OsString>,
    _bin_dir: TempDir,
}

impl PathGuard {
    fn without_git() -> Self {
        let bin_dir = TempDir::new().expect("git stub bin dir");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let stub = bin_dir.path().join("git");
            std::fs::write(&stub, "#!/bin/sh\necho 'git stub: blocked' >&2\nexit 1\n")
                .expect("write git stub");
            let mut perms = std::fs::metadata(&stub).expect("stub metadata").permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&stub, perms).expect("stub permissions");
        }
        #[cfg(windows)]
        {
            let stub = bin_dir.path().join("git.cmd");
            std::fs::write(&stub, "@echo off\r\necho git stub: blocked 1>&2\r\nexit /b 1\r\n")
                .expect("write git stub");
        }
        let old = std::env::var_os("PATH");
        unsafe { std::env::set_var("PATH", bin_dir.path()) };
        Self { old, _bin_dir: bin_dir }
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

#[test]
fn router_builds_with_app_state() {
    let _: axum::Router<()> = router();
}

#[tokio::test]
async fn project_routes_require_explicit_tenant_scope() {
    let app = router::<()>()
        .layer(axum::middleware::from_fn(
            crate::app::agent::gateway::middleware::tenant_scope_middleware,
        ))
        .with_state(());
    let old = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/projects/platforms/platform-a/companies/company-a")
                .header(vw_api_transport::PLATFORM_ID_HEADER, "platform-a")
                .header(vw_api_transport::COMPANY_ID_HEADER, "company-a")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(old.status(), StatusCode::NOT_FOUND);

    let current = app
        .oneshot(
            Request::builder()
                .uri("/projects")
                .header(vw_api_transport::PLATFORM_ID_HEADER, "platform-a")
                .header(vw_api_transport::COMPANY_ID_HEADER, "company-a")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_ne!(current.status(), StatusCode::NOT_FOUND);
}

fn project_info(id: &str, worktree: String, sandboxes: Vec<String>) -> project::Info {
    project::Info {
        id: id.to_string(),
        worktree,
        vcs: None,
        name: None,
        icon: None,
        commands: None,
        time: project::TimeInfo { created: 10, updated: 20, initialized: None },
        sandboxes,
    }
}

fn store_project(info: &project::Info) {
    project::store_local_test_project(info).expect("project should write");
}

fn remove_project(project_id: &str) {
    project::remove_local_test_project(project_id).expect("project should clean up");
}

fn default_tenant_scope() -> Extension<TenantScope> {
    Extension(project::default_tenant_scope())
}

fn local_project_path(project_id: impl Into<String>) -> Path<String> {
    Path(project_id.into())
}

fn local_worktree_path(
    project_id: impl Into<String>,
    worktree_id: impl Into<String>,
) -> Path<(String, String)> {
    Path((project_id.into(), worktree_id.into()))
}

fn write_file(path: &FsPath, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent dir");
    }
    std::fs::write(path, content).expect("file write");
}

fn commit_all(repo: &git2::Repository, message: &str) {
    let mut index = repo.index().expect("index");
    index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).expect("add all");
    let tree_id = index.write_tree().expect("tree");
    let tree = repo.find_tree(tree_id).expect("tree lookup");
    let signature = git2::Signature::now("Vibe Window", "vibe@example.test").expect("signature");
    let parents = repo
        .head()
        .ok()
        .and_then(|head| head.target())
        .and_then(|oid| repo.find_commit(oid).ok())
        .into_iter()
        .collect::<Vec<_>>();
    let parent_refs = parents.iter().collect::<Vec<_>>();
    repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &parent_refs)
        .expect("commit");
    index.write().expect("index write");
}

#[test]
fn gateway_git_metadata_works_without_git_executable() {
    let _env_lock =
        crate::test_support::global_env_lock().lock().unwrap_or_else(|e| e.into_inner());

    let temp = TempDir::new().expect("tempdir");
    let repo = git2::Repository::init(temp.path()).expect("repo init");
    write_file(&temp.path().join("README.md"), "clean\n");
    write_file(&temp.path().join("tracked.txt"), "one\ntwo\n");
    commit_all(&repo, "initial");
    write_file(&temp.path().join("tracked.txt"), "one\ntwo\nthree\n");
    write_file(&temp.path().join("new.txt"), "alpha\nbeta\n");
    drop(repo);

    let directory = temp.path().to_string_lossy().to_string();
    let mut info = project_info("project-git2-metadata", directory.clone(), vec![]);
    info.vcs = Some(project::Vcs::Git);

    let _path = PathGuard::without_git();

    let dto = map_project(&info, project_host());
    assert!(dto.git.is_repo);
    assert!(dto.git.has_uncommitted_changes);
    let branch = dto.current_branch.expect("current branch should resolve without git CLI");
    assert!(!branch.is_empty());
    assert_ne!(branch, "HEAD");

    let worktree = map_worktree("project-git2-metadata", &info, directory.clone());
    assert_eq!(worktree.branch, branch);

    let changed = file::status_git(temp.path());
    let tracked = changed
        .iter()
        .find(|info| info.path == "tracked.txt" && info.status == file::Status::Modified)
        .expect("modified tracked file should be reported without git CLI");
    assert_eq!(tracked.added, 1);
    assert_eq!(tracked.removed, 0);

    let added = changed
        .iter()
        .find(|info| info.path == "new.txt" && info.status == file::Status::Added)
        .expect("untracked file should be reported without git CLI");
    assert_eq!(added.added, 2);
    assert_eq!(added.removed, 0);
}

#[tokio::test]
async fn load_project_filters_missing_sandboxes_and_maps_missing_project() {
    let temp = TempDir::new().expect("tempdir");
    let id = format!("handler-project-{}", Uuid::new_v4());
    let existing = temp.path().join("sandbox");
    std::fs::create_dir_all(&existing).expect("sandbox dir");
    let info = project_info(
        &id,
        existing.to_string_lossy().to_string(),
        vec![existing.to_string_lossy().to_string(), "/definitely/missing".to_string()],
    );
    store_project(&info);

    let scope = project::project_scope_for_default_tenant(id.clone()).expect("scope");
    let loaded = load_project(&scope).await.expect("project should load");
    assert_eq!(loaded.sandboxes, vec![existing.to_string_lossy().to_string()]);

    remove_project(&id);
    let missing = load_project(&scope).await.expect_err("missing project should map to not found");
    assert_eq!(missing.status, axum::http::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn project_get_and_update_round_trip_storage() {
    let temp = TempDir::new().expect("tempdir");
    let id = format!("handler-project-update-{}", Uuid::new_v4());
    let info = project_info(&id, temp.path().to_string_lossy().to_string(), Vec::new());
    store_project(&info);

    let Json(response) = project_get_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(id.clone()),
    )
    .await
    .expect("project should get");
    assert_eq!(response.project.id.0, id);

    let error = project_update_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(id.clone()),
        Json(UpdateProjectRequest { task_prefix: Some("DHB-".to_string()), ..Default::default() }),
    )
    .await
    .expect_err("project update should reject a trailing separator");
    assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
    assert!(error.message.contains("task prefix must "));

    let Json(response) = project_update_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(id.clone()),
        Json(UpdateProjectRequest {
            name: Some("Updated".to_string()),
            task_prefix: Some("DHB-1_2.3".to_string()),
            active_worktree_id: None,
            icon: Some(vw_api_project::IconUpdateDto {
                override_icon: Some("rocket".to_string()),
                color: Some("#123456".to_string()),
            }),
            commands: Some(vw_api_project::CommandsUpdateDto {
                start: Some("cargo run".to_string()),
            }),
        }),
    )
    .await
    .expect("project should update");

    assert_eq!(response.project.name, "Updated");
    assert_eq!(response.task_prefix.as_deref(), Some("DHB-1_2.3"));
    remove_project(&id);
}

#[tokio::test]
async fn project_get_missing_project_returns_not_found() {
    let error = project_get_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(format!("handler-project-get-missing-{}", Uuid::new_v4())),
    )
    .await
    .expect_err("missing project should fail");

    assert_eq!(error.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(error.message, "project not found");
}

#[tokio::test]
async fn project_routes_do_not_cross_tenant_for_same_project_id() {
    let temp = TempDir::new().expect("tempdir");
    let first_dir = temp.path().join("first");
    let second_dir = temp.path().join("second");
    std::fs::create_dir_all(&first_dir).expect("first dir");
    std::fs::create_dir_all(&second_dir).expect("second dir");
    let project_id = format!("shared-project-{}", Uuid::new_v4());
    let first_tenant = TenantScope::new("platform-a", "company-a").expect("first tenant");
    let second_tenant = TenantScope::new("platform-b", "company-b").expect("second tenant");
    let first = project_info(&project_id, first_dir.to_string_lossy().into_owned(), Vec::new());
    let second = project_info(&project_id, second_dir.to_string_lossy().into_owned(), Vec::new());
    let store = project::runtime_store().expect("project store");
    store.create(&first_tenant, &first).expect("first project");
    store.create(&second_tenant, &second).expect("second project");

    let Json(first_response) = project_get_v1(
        Extension(project_host()),
        Extension(first_tenant.clone()),
        Path(project_id.clone()),
    )
    .await
    .expect("first response");
    let Json(second_response) = project_get_v1(
        Extension(project_host()),
        Extension(second_tenant.clone()),
        Path(project_id.clone()),
    )
    .await
    .expect("second response");

    assert_eq!(first_response.project.directory, first_dir.to_string_lossy());
    assert_eq!(second_response.project.directory, second_dir.to_string_lossy());
    store
        .delete(
            &ProjectScope::new(first_tenant, ProjectId::from(project_id.as_str())).expect("scope"),
        )
        .expect("delete first");
    store
        .delete(&ProjectScope::new(second_tenant, ProjectId::from(project_id)).expect("scope"))
        .expect("delete second");
}

#[tokio::test]
async fn project_update_missing_project_returns_bad_request() {
    let err = project_update_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(format!("handler-project-missing-{}", Uuid::new_v4())),
        Json(UpdateProjectRequest::default()),
    )
    .await
    .expect_err("missing project should fail");

    assert_eq!(err.status, axum::http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn project_list_filters_sorts_limits_and_cursors() {
    let temp = TempDir::new().expect("tempdir");
    let token = Uuid::new_v4().to_string();
    let alpha_dir = temp.path().join("alpha");
    let beta_dir = temp.path().join("beta");
    std::fs::create_dir_all(&alpha_dir).expect("alpha dir");
    std::fs::create_dir_all(&beta_dir).expect("beta dir");
    let alpha_id = format!("handler-list-alpha-{}", Uuid::new_v4());
    let beta_id = format!("handler-list-beta-{}", Uuid::new_v4());
    let mut alpha = project_info(&alpha_id, alpha_dir.to_string_lossy().to_string(), Vec::new());
    alpha.name = Some(format!("Alpha {token}"));
    alpha.time.updated = 100;
    let mut beta = project_info(&beta_id, beta_dir.to_string_lossy().to_string(), Vec::new());
    beta.name = Some(format!("Beta {token}"));
    beta.time.updated = 200;
    store_project(&alpha);
    store_project(&beta);

    let mut host = project_host();
    host.session_count = |directory| {
        assert_eq!(FsPath::new(directory).file_name().unwrap(), "beta");
        7
    };
    let Json(page) = project_list_v1(
        Extension(host),
        default_tenant_scope(),
        Query(ListProjectsRequest {
            cursor: None,
            limit: Some(1),
            query: Some(token.clone()),
            status: Some(ProjectStatus::Ready),
        }),
    )
    .await
    .expect("projects should list");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id.0, beta_id);
    assert_eq!(page.items[0].session_count, Some(7));
    assert_eq!(page.next_cursor.as_deref(), Some(beta_id.as_str()));

    let Json(next_page) = project_list_v1(
        Extension(project_host()),
        default_tenant_scope(),
        Query(ListProjectsRequest {
            cursor: page.next_cursor,
            limit: Some(50),
            query: Some(token),
            status: Some(ProjectStatus::Ready),
        }),
    )
    .await
    .expect("next projects should list");
    assert!(next_page.items.iter().any(|item| item.id.0 == alpha_id));

    remove_project(&alpha_id);
    remove_project(&beta_id);
}

#[tokio::test]
async fn project_list_handles_missing_cursor_blank_query_and_status_miss() {
    let temp = TempDir::new().expect("tempdir");
    let id = format!("handler-list-miss-{}", Uuid::new_v4());
    let info = project_info(&id, temp.path().to_string_lossy().to_string(), Vec::new());
    store_project(&info);

    let Json(page) = project_list_v1(
        Extension(project_host()),
        default_tenant_scope(),
        Query(ListProjectsRequest {
            cursor: Some("missing-cursor".to_string()),
            limit: Some(0),
            query: Some("   ".to_string()),
            status: Some(ProjectStatus::Indexing),
        }),
    )
    .await
    .expect("projects should list");

    assert!(page.items.is_empty());
    assert_eq!(page.next_cursor, None);
    remove_project(&id);
}

#[tokio::test]
async fn project_list_uses_name_directory_and_id_tie_breakers() {
    let temp = TempDir::new().expect("tempdir");
    let token = Uuid::new_v4().to_string();
    let directory_a = temp.path().join("a");
    let directory_b = temp.path().join("b");
    std::fs::create_dir_all(&directory_a).expect("directory a");
    std::fs::create_dir_all(&directory_b).expect("directory b");

    let alpha_id = format!("tie-alpha-{token}");
    let same_a_first_id = format!("tie-a-first-{token}");
    let same_a_second_id = format!("tie-a-second-{token}");
    let same_b_id = format!("tie-b-{token}");
    let fixtures = [
        (&alpha_id, format!("Alpha {token}"), &directory_b),
        (&same_a_first_id, format!("Same {token}"), &directory_a),
        (&same_a_second_id, format!("Same {token}"), &directory_a),
        (&same_b_id, format!("Same {token}"), &directory_b),
    ];
    for (id, name, directory) in &fixtures {
        let mut info = project_info(id, directory.to_string_lossy().to_string(), Vec::new());
        info.name = Some(name.clone());
        info.time.updated = 100;
        store_project(&info);
    }

    let Json(page) = project_list_v1(
        Extension(project_host()),
        default_tenant_scope(),
        Query(ListProjectsRequest {
            cursor: None,
            limit: Some(20),
            query: Some(token),
            status: None,
        }),
    )
    .await
    .expect("projects should list");

    let ids = page.items.into_iter().map(|item| item.id.0).collect::<Vec<_>>();
    assert_eq!(
        ids,
        vec![
            alpha_id.clone(),
            same_a_first_id.clone(),
            same_a_second_id.clone(),
            same_b_id.clone(),
        ]
    );

    for (id, _, _) in fixtures {
        remove_project(id);
    }
}

#[tokio::test]
async fn project_list_searches_directory_case_insensitively() {
    let temp = TempDir::new().expect("tempdir");
    let token = Uuid::new_v4().to_string();
    let directory = temp.path().join(format!("DirectoryNeedle-{token}"));
    std::fs::create_dir_all(&directory).expect("project dir");
    let id = format!("handler-directory-search-{token}");
    let mut info = project_info(&id, directory.to_string_lossy().to_string(), Vec::new());
    info.name = Some("Neutral Project".to_string());
    store_project(&info);

    let Json(page) = project_list_v1(
        Extension(project_host()),
        default_tenant_scope(),
        Query(ListProjectsRequest {
            cursor: None,
            limit: None,
            query: Some(format!("DIRECTORYNEEDLE-{token}")),
            status: None,
        }),
    )
    .await
    .expect("projects should list");

    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id.0, id);
    remove_project(&id);
}

#[tokio::test]
async fn project_change_records_requires_directory() {
    let err = project_change_records_v1(
        default_tenant_scope(),
        local_project_path("missing"),
        Query(ListProjectChangeRecordsRequest { directory: None }),
    )
    .await
    .expect_err("directory is required");

    assert_eq!(err.status, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(err.message, "directory is required");
}

#[tokio::test]
async fn project_change_records_rejects_blank_and_unowned_directory() {
    let blank = project_change_records_v1(
        default_tenant_scope(),
        local_project_path("missing"),
        Query(ListProjectChangeRecordsRequest { directory: Some(" \t ".to_string()) }),
    )
    .await
    .expect_err("blank directory should fail");
    assert_eq!(blank.status, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(blank.message, "directory is required");

    let temp = TempDir::new().expect("tempdir");
    let owned = temp.path().join("owned");
    let unrelated = temp.path().join("unrelated");
    std::fs::create_dir_all(&owned).expect("owned dir");
    std::fs::create_dir_all(&unrelated).expect("unrelated dir");
    let id = format!("handler-project-unowned-changes-{}", Uuid::new_v4());
    let info = project_info(&id, owned.to_string_lossy().to_string(), Vec::new());
    store_project(&info);

    let unowned = project_change_records_v1(
        default_tenant_scope(),
        local_project_path(id.clone()),
        Query(ListProjectChangeRecordsRequest {
            directory: Some(unrelated.to_string_lossy().to_string()),
        }),
    )
    .await
    .expect_err("unowned directory should fail");

    assert_eq!(unowned.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(unowned.message, "project directory not found");
    remove_project(&id);
}

#[tokio::test]
async fn metadata_views_skip_project_status_and_session_count() {
    let temp = TempDir::new().unwrap();
    let repo = git2::Repository::init(temp.path()).unwrap();
    write_file(&temp.path().join("README.md"), "initial\n");
    commit_all(&repo, "initial");
    write_file(&temp.path().join("README.md"), "modified\n");
    let id = format!("metadata-{}", Uuid::new_v4());
    let mut info = project_info(&id, temp.path().to_string_lossy().into_owned(), vec![]);
    info.vcs = Some(project::Vcs::Git);
    store_project(&info);
    let app = gateway_project::router::<()>(gateway_project::ProjectHost {
        session_count: |_| panic!("metadata must not load sessions"),
        ..project_host()
    })
    .layer(default_tenant_scope());
    let resolve = Request::post("/projects/resolve?view=metadata")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::json!({"directory": info.worktree}).to_string()))
        .unwrap();
    let get = Request::get(format!("/projects/{id}?view=metadata")).body(Body::empty()).unwrap();
    for request in [resolve, get] {
        let by_directory = request.method() == axum::http::Method::POST;
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 16384).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["project"]["id"], id);
        assert_eq!(body["project"]["git"], serde_json::json!({"is_repo": true}));
        if by_directory {
            assert!(body["project"]["current_branch"].is_string());
        }
    }
    remove_project(&id);
}

#[tokio::test]
async fn project_resolve_and_change_records_handle_plain_directory() {
    let temp = TempDir::new().expect("tempdir");

    let Json(resolved) = project_resolve_v1(
        Extension(project_host()),
        default_tenant_scope(),
        Json(ResolveProjectRequest {
            directory: temp.path().to_string_lossy().to_string(),
            create_if_missing: true,
        }),
    )
    .await
    .expect("plain directory should resolve");
    assert_eq!(resolved.project.directory, temp.path().to_string_lossy());

    let Json(reopened) = project_resolve_v1(
        Extension(project_host()),
        default_tenant_scope(),
        Json(ResolveProjectRequest {
            directory: temp.path().join(".").to_string_lossy().into_owned(),
            create_if_missing: true,
        }),
    )
    .await
    .expect("alternate spelling should reopen the project");
    assert_eq!(reopened.project.id, resolved.project.id);
    assert_eq!(reopened.project.directory, resolved.project.directory);

    let Json(changes) = project_change_records_v1(
        default_tenant_scope(),
        local_project_path(resolved.project.id.0.clone()),
        Query(ListProjectChangeRecordsRequest {
            directory: Some(temp.path().to_string_lossy().to_string()),
        }),
    )
    .await
    .expect("plain directory changes should list");
    assert!(changes.items.is_empty());

    remove_project(&resolved.project.id.0);
}

#[tokio::test]
async fn project_resolve_without_create_does_not_persist_missing_directory() {
    let temp = TempDir::new().expect("tempdir");
    let directory = temp.path().to_string_lossy().to_string();

    let error = project_resolve_v1(
        Extension(project_host()),
        default_tenant_scope(),
        Json(ResolveProjectRequest { directory: directory.clone(), create_if_missing: false }),
    )
    .await
    .expect_err("unregistered directory should not resolve");

    assert_eq!(error.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(error.message, "project directory not found");
    let projects = project::list(&project::default_tenant_scope()).await.expect("list projects");
    assert!(!projects.iter().any(|info| project_owns_directory(info, &directory)));
}

#[tokio::test]
async fn project_resolve_reuses_registered_project_in_both_modes() {
    let temp = TempDir::new().expect("tempdir");
    let directory = temp.path().to_string_lossy().to_string();
    let id = format!("handler-project-resolve-existing-{}", Uuid::new_v4());
    store_project(&project_info(&id, directory.clone(), Vec::new()));

    for create_if_missing in [false, true] {
        let Json(resolved) = project_resolve_v1(
            Extension(project_host()),
            default_tenant_scope(),
            Json(ResolveProjectRequest { directory: directory.clone(), create_if_missing }),
        )
        .await
        .expect("registered directory should resolve");

        assert_eq!(resolved.project.id.0, id);
    }
    remove_project(&id);
}

#[tokio::test]
async fn project_resolve_uses_submodule_checkout_and_repairs_legacy_root() {
    let temp = TempDir::new().expect("tempdir");
    let root = temp.path().canonicalize().expect("canonical fixture root");
    git2::Repository::init(&root).expect("superproject init");
    let metadata = root.join(".git/modules/packages/submodule");
    let checkout = root.join("packages/submodule");
    let mut options = git2::RepositoryInitOptions::new();
    options.no_dotgit_dir(true).mkpath(true).workdir_path(&checkout);
    git2::Repository::init_opts(&metadata, &options).expect("submodule init");
    let checkout = checkout.to_str().expect("checkout path").to_owned();
    let resolve = |directory| {
        project_resolve_v1(
            Extension(project_host()),
            default_tenant_scope(),
            Json(ResolveProjectRequest { directory, create_if_missing: true }),
        )
    };

    let Json(opened) = resolve(metadata.to_str().expect("metadata path").to_owned())
        .await
        .expect("open submodule using its Git directory");
    assert_eq!(opened.project.directory, checkout);
    assert_eq!(opened.project.name, "submodule");
    remove_project(&opened.project.id.0);

    let mut legacy = project_info(
        &opened.project.id.0,
        metadata.parent().unwrap().to_str().unwrap().to_owned(),
        vec![checkout.clone()],
    );
    legacy.vcs = Some(project::Vcs::Git);
    store_project(&legacy);

    let Json(reopened) = resolve(checkout.clone()).await.expect("reopen submodule checkout");
    assert_eq!(reopened.project.id, opened.project.id);
    assert_eq!(reopened.project.directory, checkout);
    let scope = ProjectScope::new(project::default_tenant_scope(), reopened.project.id.clone())
        .expect("project scope");
    let stored = load_project(&scope).await.expect("repaired project");
    assert!(stored.sandboxes.is_empty());
    remove_project(&reopened.project.id.0);
}

#[tokio::test]
async fn project_change_records_uses_stored_sandbox_match() {
    let temp = TempDir::new().expect("tempdir");
    let repo = git2::Repository::init(temp.path()).expect("repo init");
    write_file(&temp.path().join("README.md"), "clean\n");
    commit_all(&repo, "initial");
    write_file(&temp.path().join("README.md"), "dirty\n");
    let id = format!("handler-project-changes-{}", Uuid::new_v4());
    let mut info = project_info(
        &id,
        temp.path().join("primary").to_string_lossy().to_string(),
        vec![temp.path().to_string_lossy().to_string()],
    );
    info.vcs = Some(project::Vcs::Git);
    store_project(&info);

    let Json(response) = project_change_records_v1(
        default_tenant_scope(),
        local_project_path(id.clone()),
        Query(ListProjectChangeRecordsRequest {
            directory: Some(format!("{}/", temp.path().to_string_lossy())),
        }),
    )
    .await
    .expect("project changes should list");

    assert!(response.items.iter().any(|item| item.path == "README.md"));
    remove_project(&id);
}

#[tokio::test]
async fn project_worktrees_return_empty_for_non_git_project() {
    let temp = TempDir::new().expect("tempdir");
    let id = format!("handler-project-worktrees-{}", Uuid::new_v4());
    let info = project_info(&id, temp.path().to_string_lossy().to_string(), Vec::new());
    store_project(&info);

    let Json(response) = project_worktrees_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(id.clone()),
    )
    .await
    .expect("worktrees should list");

    assert_eq!(response.primary_directory.as_deref(), Some(info.worktree.as_str()));
    assert!(response.items.is_empty());
    remove_project(&id);
}

#[tokio::test]
async fn project_worktrees_list_git_project_primary_worktree() {
    let temp = TempDir::new().expect("tempdir");
    let repo = git2::Repository::init(temp.path()).expect("repo init");
    write_file(&temp.path().join("README.md"), "demo\n");
    commit_all(&repo, "initial");
    let tenant = project::default_tenant_scope();
    let (info, _) = project::from_directory(&tenant, temp.path()).await.expect("project discover");

    let Json(response) = project_worktrees_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(info.id.clone()),
    )
    .await
    .expect("worktrees should list");
    let expected_directory =
        std::fs::canonicalize(temp.path()).expect("canonical temp").to_string_lossy().to_string();

    assert_eq!(response.primary_directory.as_deref(), Some(expected_directory.as_str()));
    assert!(response.items.iter().any(|item| {
        let directory = std::fs::canonicalize(&item.directory)
            .expect("canonical worktree")
            .to_string_lossy()
            .to_string();
        directory == expected_directory && item.project_id.0 == info.id
    }));
    remove_project(&info.id);
}

#[tokio::test]
async fn project_store_rejects_project_without_directory() {
    let id = format!("handler-project-worktree-create-{}", Uuid::new_v4());
    let missing = std::env::temp_dir().join(format!("missing-project-{}", Uuid::new_v4()));
    let info = project_info(&id, missing.to_string_lossy().to_string(), Vec::new());
    store_project(&info);

    let err = project_worktree_create_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(id.clone()),
        Json(CreateWorktreeRequest {
            name: "feature".to_string(),
            branch: "feature".to_string(),
            from_ref: None,
            checkout: false,
        }),
    )
    .await
    .expect_err("missing project directory should fail");

    assert_eq!(err.status, axum::http::StatusCode::BAD_REQUEST);
    remove_project(&id);
}

#[tokio::test]
async fn project_worktree_create_rejects_non_git_project() {
    let temp = TempDir::new().expect("tempdir");
    let id = format!("handler-project-worktree-non-git-{}", Uuid::new_v4());
    let info = project_info(&id, temp.path().to_string_lossy().to_string(), Vec::new());
    store_project(&info);

    let err = project_worktree_create_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_project_path(id.clone()),
        Json(CreateWorktreeRequest {
            name: "feature".to_string(),
            branch: "feature".to_string(),
            from_ref: None,
            checkout: false,
        }),
    )
    .await
    .expect_err("non git project should fail");

    assert_eq!(err.status, axum::http::StatusCode::BAD_REQUEST);
    let tenant = project::default_tenant_scope();
    let (local, _) = project::from_directory(&tenant, temp.path()).await.expect("local project");
    remove_project(&id);
    remove_project(&local.id);
}

#[tokio::test]
async fn worktree_get_rejects_invalid_id_before_project_lookup() {
    let err = worktree_get_v1(default_tenant_scope(), local_worktree_path("missing", "invalid!"))
        .await
        .expect_err("invalid worktree id should fail");

    assert_eq!(err.status, axum::http::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn worktree_get_maps_stored_project_directory() {
    let temp = TempDir::new().expect("tempdir");
    let id = format!("handler-worktree-get-{}", Uuid::new_v4());
    let info = project_info(&id, temp.path().to_string_lossy().to_string(), Vec::new());
    store_project(&info);

    let Json(response) = worktree_get_v1(
        default_tenant_scope(),
        local_worktree_path(id.clone(), worktree_id_from_directory(&temp.path().to_string_lossy())),
    )
    .await
    .expect("worktree should get");

    assert_eq!(response.worktree.project_id.0, id);
    assert_eq!(
        normalize_path(&response.worktree.directory),
        normalize_path(&temp.path().to_string_lossy())
    );
    remove_project(&id);
}

#[tokio::test]
async fn worktree_handlers_reject_directory_outside_project() {
    let temp = TempDir::new().expect("tempdir");
    let owned = temp.path().join("owned");
    let unrelated = temp.path().join("unrelated");
    std::fs::create_dir_all(&owned).expect("owned dir");
    std::fs::create_dir_all(&unrelated).expect("unrelated dir");
    let id = format!("handler-worktree-unowned-{}", Uuid::new_v4());
    let info = project_info(&id, owned.to_string_lossy().to_string(), Vec::new());
    store_project(&info);
    let unrelated_id = worktree_id_from_directory(&unrelated.to_string_lossy());

    let get_error = worktree_get_v1(
        default_tenant_scope(),
        local_worktree_path(id.clone(), unrelated_id.clone()),
    )
    .await
    .expect_err("unowned worktree should not be returned");
    assert_eq!(get_error.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(get_error.message, "worktree not found");

    let delete_error = worktree_delete_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_worktree_path(id.clone(), unrelated_id.clone()),
        Json(DeleteWorktreeRequest { force: false }),
    )
    .await
    .expect_err("unowned worktree should not be deleted");
    assert_eq!(delete_error.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(delete_error.message, "worktree not found");

    let reset_error = worktree_reset_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_worktree_path(id.clone(), unrelated_id),
        Json(ResetWorktreeRequest {
            mode: ResetMode::Mixed,
            target_ref: Some("HEAD~1".to_string()),
        }),
    )
    .await
    .expect_err("unowned worktree should not be reset");
    assert_eq!(reset_error.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(reset_error.message, "worktree not found");

    remove_project(&id);
}

#[tokio::test]
async fn worktree_delete_and_reset_reject_invalid_ids_before_project_lookup() {
    let delete_err = worktree_delete_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_worktree_path("missing", "invalid!"),
        Json(DeleteWorktreeRequest { force: true }),
    )
    .await
    .expect_err("invalid delete id should fail");
    assert_eq!(delete_err.status, axum::http::StatusCode::NOT_FOUND);

    let reset_err = worktree_reset_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_worktree_path("missing", "invalid!"),
        Json(ResetWorktreeRequest { mode: ResetMode::Hard, target_ref: Some("HEAD".to_string()) }),
    )
    .await
    .expect_err("invalid reset id should fail");
    assert_eq!(reset_err.status, axum::http::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn worktree_delete_and_reset_reject_non_git_project_after_lookup() {
    let temp = TempDir::new().expect("tempdir");
    let id = format!("handler-worktree-non-git-{}", Uuid::new_v4());
    let info = project_info(&id, temp.path().to_string_lossy().to_string(), Vec::new());
    store_project(&info);
    let worktree_id = worktree_id_from_directory(&temp.path().to_string_lossy());

    let delete_err = worktree_delete_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_worktree_path(id.clone(), worktree_id.clone()),
        Json(DeleteWorktreeRequest { force: true }),
    )
    .await
    .expect_err("non git delete should fail");
    assert_eq!(delete_err.status, axum::http::StatusCode::BAD_REQUEST);

    let reset_err = worktree_reset_v1(
        Extension(project_host()),
        default_tenant_scope(),
        local_worktree_path(id.clone(), worktree_id),
        Json(ResetWorktreeRequest { mode: ResetMode::Soft, target_ref: Some("HEAD".to_string()) }),
    )
    .await
    .expect_err("non git reset should fail");
    assert_eq!(reset_err.status, axum::http::StatusCode::BAD_REQUEST);

    let tenant = project::default_tenant_scope();
    let (local, _) = project::from_directory(&tenant, temp.path()).await.expect("local project");
    remove_project(&id);
    remove_project(&local.id);
}

#[tokio::test]
async fn worktree_environment_ui_project_command_roundtrip_and_clear() {
    let temp = TempDir::new().unwrap();
    let id = format!("environment-project-{}", Uuid::new_v4());
    let other_id = format!("environment-other-{}", Uuid::new_v4());
    store_project(&project_info(
        &other_id,
        temp.path().join("other").to_string_lossy().into_owned(),
        vec![],
    ));
    store_project(&project_info(&id, temp.path().to_string_lossy().into_owned(), vec![]));
    for start in [Some("echo 中文\ncargo build".to_string()), None] {
        let Json(updated) = project_update_v1(
            Extension(project_host()),
            default_tenant_scope(),
            local_project_path(id.clone()),
            Json(UpdateProjectRequest {
                commands: Some(vw_api_project::CommandsUpdateDto { start: start.clone() }),
                ..Default::default()
            }),
        )
        .await
        .unwrap();
        assert_eq!(updated.commands.and_then(|c| c.start), start);
        let Json(loaded) = project_get_v1(
            Extension(project_host()),
            default_tenant_scope(),
            local_project_path(id.clone()),
        )
        .await
        .unwrap();
        assert_eq!(loaded.commands.and_then(|c| c.start), start);
        let Json(other) = project_get_v1(
            Extension(project_host()),
            default_tenant_scope(),
            local_project_path(other_id.clone()),
        )
        .await
        .unwrap();
        assert!(other.commands.is_none());
    }
    remove_project(&id);
    remove_project(&other_id);
}

#[tokio::test]
async fn project_list_populates_git_summary_and_deduplicates_shared_directories() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn count_sessions(_directory: &str) -> u32 {
        CALLS.fetch_add(1, Ordering::SeqCst);
        4
    }

    let temp = TempDir::new().expect("tempdir");
    let token = Uuid::new_v4().to_string();
    let repo_dir = temp.path().join("shared-repo");
    std::fs::create_dir_all(&repo_dir).expect("repo dir");
    let repo = git2::Repository::init(&repo_dir).expect("repo init");
    write_file(&repo_dir.join("README.md"), "clean\n");
    commit_all(&repo, "initial");
    write_file(&repo_dir.join("README.md"), "dirty\n");

    let first_id = format!("batch-first-{token}");
    let second_id = format!("batch-second-{token}");
    for id in [&first_id, &second_id] {
        let mut info = project_info(id, repo_dir.to_string_lossy().into_owned(), Vec::new());
        info.vcs = Some(project::Vcs::Git);
        info.name = Some(format!("Shared {token}"));
        store_project(&info);
    }

    CALLS.store(0, Ordering::SeqCst);
    let mut host = project_host();
    host.session_count = count_sessions;
    let Json(page) = project_list_v1(
        Extension(host),
        default_tenant_scope(),
        Query(ListProjectsRequest {
            cursor: None,
            limit: Some(10),
            query: Some(token),
            status: None,
        }),
    )
    .await
    .expect("projects should list");

    assert_eq!(page.items.len(), 2);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    for item in &page.items {
        assert_eq!(item.session_count, Some(4));
        assert!(item.git.is_repo);
        assert!(item.git.has_uncommitted_changes);
        assert!(item.current_branch.is_some());
    }

    remove_project(&first_id);
    remove_project(&second_id);
}
