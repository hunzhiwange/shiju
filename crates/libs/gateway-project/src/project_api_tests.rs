use serde_json::json;

use {
    vw_api_transport::id::COMPANY_ID_HEADER,
    vw_api_transport::id::PLATFORM_ID_HEADER,
    vw_api_transport::id::ProjectId,
    vw_api_transport::id::ProjectScope,
    vw_api_transport::id::TenantScope,
};
use vw_api_project::{
    ListProjectsRequest, ProjectStatus, ResolveProjectRequest, UpdateProjectRequest,
};
use vw_api_worktree::{
    CreateWorktreeRequest, DeleteWorktreeRequest, ResetMode, ResetWorktreeRequest,
};

use crate::test_support;

fn tenant_scope() -> TenantScope {
    TenantScope::default()
}

fn project_scope(project_id: &str) -> ProjectScope {
    ProjectScope::new(tenant_scope(), ProjectId::from(project_id)).expect("project scope")
}

#[test]
fn encode_path_segment_preserves_unreserved_and_encodes_utf8_bytes() {
    assert_eq!(super::encode_path_segment("AZaz09-._~"), "AZaz09-._~");
    assert_eq!(super::encode_path_segment("项目 /A?"), "%E9%A1%B9%E7%9B%AE%20%2FA%3F");
}

fn project_json() -> serde_json::Value {
    json!({
        "id": "proj_1",
        "name": "demo",
        "directory": "/work/demo",
        "display_path": "~/work/demo",
        "status": "ready",
        "created_at_ms": 1,
        "updated_at_ms": 2,
        "default_branch": null,
        "current_branch": null,
        "git": {
            "is_repo": true,
            "has_uncommitted_changes": false,
            "ahead": null,
            "behind": null
        },
        "active_worktree_id": null,
        "session_count": null
    })
}

fn worktree_json() -> serde_json::Value {
    json!({
        "id": "wt_1",
        "project_id": "proj_1",
        "name": "feature",
        "branch": "feature",
        "directory": "/work/demo-feature",
        "status": "ready",
        "created_at_ms": 1,
        "updated_at_ms": 2
    })
}

#[tokio::test]
async fn project_list_serializes_all_query_fields() {
    let server = test_support::server(vec![(
        200,
        json!({"items": [project_json()], "next_cursor": "next"}),
    )]);

    let request = ListProjectsRequest {
        cursor: Some("cur".to_string()),
        limit: Some(25),
        query: Some("demo".to_string()),
        status: Some(ProjectStatus::Indexing),
    };
    let response = server.client().project_list(&tenant_scope(), &request).await.expect("list");
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.next_cursor.as_deref(), Some("next"));

    let recorded = server.take_request();
    assert_eq!(recorded.method, "GET");
    assert!(recorded.path.starts_with("/v1/projects?"));
    assert!(recorded.path.contains("cursor=cur"));
    assert!(recorded.path.contains("limit=25"));
    assert!(recorded.path.contains("query=demo"));
    assert!(recorded.path.contains("status=indexing"));
    assert_eq!(recorded.header(PLATFORM_ID_HEADER), Some("10000"));
    assert_eq!(recorded.header(COMPANY_ID_HEADER), Some("100000000"));
    server.join();
}

#[tokio::test]
async fn project_list_omits_absent_query_fields() {
    let server = test_support::server(vec![(200, json!({"items": []}))]);

    let request = ListProjectsRequest { cursor: None, limit: None, query: None, status: None };
    let response = server.client().project_list(&tenant_scope(), &request).await.expect("list");
    assert!(response.items.is_empty());

    let recorded = server.take_request();
    assert_eq!(recorded.path, "/v1/projects");
    server.join();
}

#[tokio::test]
async fn git_resolve_returns_checkout_ids_without_loading_project_details() {
    let server = test_support::server(vec![
        (200, json!({"project_id":"proj_1"})),
        (200, json!({"project_id":"proj_1","worktree_id":"wt_1"})),
    ]);
    let client = server.client();
    let main = client.git_resolve(&tenant_scope(), "/repo").await.unwrap();
    assert_eq!(main.project_id.0, "proj_1");
    assert!(main.worktree_id.is_none());
    let request = server.take_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/git/resolve");
    assert_eq!(request.body, json!({"directory":"/repo","create_if_missing":true}));
    let linked = client.git_resolve(&tenant_scope(), "/linked").await.unwrap();
    assert_eq!(linked.worktree_id.unwrap().0, "wt_1");
    assert_eq!(server.take_request().path, "/v1/git/resolve");
    server.join();
}

#[tokio::test]
async fn existing_checkout_lookup_is_scoped_and_never_creates_a_project() {
    let server = test_support::server(vec![
        (200, json!({"project_id": "proj_1", "worktree_id": "wt_1"})),
        (200, json!({"project_id": "another_project"})),
        (200, json!({"project_id": "proj_1"})),
    ]);
    let id = ProjectId::from("proj_1");
    let client = server.client();
    let checkout =
        client.git_resolve_existing(&tenant_scope(), "/linked", Some(&id)).await.unwrap();
    assert_eq!(checkout.worktree_id.unwrap().0, "wt_1");
    let request = server.take_request();
    assert_eq!(request.path, "/v1/git/resolve?project_id=proj_1");
    assert_eq!(request.body, json!({"directory": "/linked", "create_if_missing": false}));
    assert!(client.git_resolve_existing(&tenant_scope(), "/other", Some(&id)).await.is_err());
    assert_eq!(server.take_request().path, "/v1/git/resolve?project_id=proj_1");
    let root = client.git_resolve_existing(&tenant_scope(), "/repo", None).await.unwrap();
    assert_eq!(root.project_id, id);
    let request = server.take_request();
    assert_eq!(request.path, "/v1/git/resolve");
    assert_eq!(request.body["create_if_missing"], false);
    server.join();
}

#[tokio::test]
async fn metadata_requests_accept_projects_without_a_git_status_scan() {
    let mut project = project_json();
    project["git"] = json!({"is_repo": true});
    project["current_branch"] = json!("main");
    let server = test_support::server(vec![
        (200, json!({"project": project})),
        (200, json!({"project": project_json()})),
    ]);
    let request = ResolveProjectRequest { directory: "/work/demo".into(), create_if_missing: true };
    let metadata =
        server.client().resolve_project_metadata(&tenant_scope(), &request).await.unwrap();
    assert_eq!(metadata.current_branch.as_deref(), Some("main"));
    assert_eq!(server.take_request().path, "/v1/projects/resolve?view=metadata");
    let metadata = server.client().project_metadata(&project_scope("proj_1")).await.unwrap();
    assert_eq!(metadata.directory, "/work/demo");
    assert_eq!(server.take_request().path, "/v1/projects/proj_1?view=metadata");
    server.join();
}

#[tokio::test]
async fn project_resolve_posts_request_body() {
    let server = test_support::server(vec![(200, json!({"project": project_json()}))]);

    let request =
        ResolveProjectRequest { directory: "/work/demo".to_string(), create_if_missing: true };
    let response =
        server.client().project_resolve(&tenant_scope(), &request).await.expect("resolve");
    assert_eq!(response.project.id.0, "proj_1");

    let recorded = server.take_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/projects/resolve");
    assert_eq!(recorded.body["directory"], "/work/demo");
    assert_eq!(recorded.body["create_if_missing"], true);
    server.join();
}

#[tokio::test]
async fn project_get_reads_single_project() {
    let server = test_support::server(vec![(200, json!({"project": project_json()}))]);

    let response = server.client().project_get(&project_scope("proj_1")).await.expect("get");
    assert_eq!(response.project.name, "demo");

    let recorded = server.take_request();
    assert_eq!(recorded.method, "GET");
    assert_eq!(recorded.path, "/v1/projects/proj_1");
    server.join();
}

#[tokio::test]
async fn project_change_records_passes_directory_query() {
    let server =
        test_support::server(vec![(200, json!({"items": [{"path": "a.txt", "patch": "@@"}]}))]);

    let response = server
        .client()
        .project_change_records(&project_scope("proj_1"), "/work/demo")
        .await
        .expect("records");
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.items[0].path, "a.txt");

    let recorded = server.take_request();
    assert_eq!(recorded.method, "GET");
    assert!(recorded.path.starts_with("/v1/projects/proj_1/change-records?"));
    assert!(
        recorded.path.contains("directory=%2Fwork%2Fdemo")
            || recorded.path.contains("directory=/work/demo")
    );
    server.join();
}

#[tokio::test]
async fn project_update_uses_patch_semantics() {
    let server = test_support::server(vec![(200, json!({"project": project_json()}))]);

    let request = UpdateProjectRequest {
        name: Some("renamed".to_string()),
        task_prefix: None,
        active_worktree_id: None,
        icon: None,
        commands: None,
    };
    let response =
        server.client().project_update(&project_scope("proj_1"), &request).await.expect("update");
    assert_eq!(response.project.id.0, "proj_1");

    let recorded = server.take_request();
    assert_eq!(recorded.method, "PATCH");
    assert_eq!(recorded.path, "/v1/projects/proj_1");
    assert_eq!(recorded.body["name"], "renamed");
    server.join();
}

#[tokio::test]
async fn project_worktrees_lists_under_project() {
    let server = test_support::server(vec![(200, json!({"items": [worktree_json()]}))]);

    let response =
        server.client().project_worktrees(&project_scope("proj_1")).await.expect("worktrees");
    assert_eq!(response.items.len(), 1);
    assert_eq!(response.items[0].id.0, "wt_1");

    let recorded = server.take_request();
    assert_eq!(recorded.method, "GET");
    assert_eq!(recorded.path, "/v1/projects/proj_1/worktrees");
    server.join();
}

#[tokio::test]
async fn git_worktrees_use_checkout_and_list_without_project_details() {
    let mut primary = worktree_json();
    primary["id"] = json!("wt_main");
    primary["directory"] = json!("/work/demo");
    primary["branch"] = json!("main");
    let server = test_support::server(vec![
        (200, json!({"project_id": "proj_1", "worktree_id": "wt_1"})),
        (200, json!({"primary_directory": "/work/demo", "items": [worktree_json(), primary]})),
    ]);
    let (directory, items) = server
        .client()
        .git_worktrees_for_directory(&tenant_scope(), "/work/demo-feature")
        .await
        .unwrap();
    assert_eq!(directory, "/work/demo");
    assert_eq!(items[1].branch, "main");
    let resolve = server.take_request();
    assert_eq!(resolve.path, "/v1/git/resolve");
    assert_eq!(resolve.body["directory"], "/work/demo-feature");
    assert_eq!(server.take_request().path, "/v1/projects/proj_1/worktrees");
    server.join();
}

#[tokio::test]
async fn legacy_worktree_list_only_needs_project_details_for_linked_checkouts() {
    let server = test_support::server(vec![
        (200, json!({"project_id": "proj_1"})),
        (200, json!({"items": []})),
        (200, json!({"project_id": "proj_1", "worktree_id": "wt_1"})),
        (200, json!({"items": [worktree_json()]})),
        (200, json!({"project": project_json()})),
    ]);
    let client = server.client();
    let (primary, items) =
        client.git_worktrees_for_directory(&tenant_scope(), "/work/demo").await.unwrap();
    assert_eq!(primary, "/work/demo");
    assert!(items.is_empty());
    let (linked_root, _) =
        client.git_worktrees_for_directory(&tenant_scope(), "/work/demo-feature").await.unwrap();
    assert_eq!(linked_root, primary);
    for _ in 0..2 {
        assert_eq!(server.take_request().path, "/v1/git/resolve");
        assert_eq!(server.take_request().path, "/v1/projects/proj_1/worktrees");
    }
    assert_eq!(server.take_request().path, "/v1/projects/proj_1?view=metadata");
    server.join();
}

#[tokio::test]
async fn project_worktree_create_posts_request_body() {
    let server = test_support::server(vec![(201, json!({"worktree": worktree_json()}))]);

    let request = CreateWorktreeRequest {
        name: "feature".to_string(),
        branch: "feature".to_string(),
        from_ref: Some("main".to_string()),
        checkout: true,
    };
    let response = server
        .client()
        .project_worktree_create(&project_scope("proj_1"), &request)
        .await
        .expect("create");
    assert_eq!(response.worktree.id.0, "wt_1");

    let recorded = server.take_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/projects/proj_1/worktrees");
    assert_eq!(recorded.body["name"], "feature");
    assert_eq!(recorded.body["from_ref"], "main");
    server.join();
}

#[tokio::test]
async fn worktree_get_reads_single_worktree() {
    let server = test_support::server(vec![(200, json!({"worktree": worktree_json()}))]);

    let response =
        server.client().worktree_get(&project_scope("proj_1"), "wt_1").await.expect("get");
    assert_eq!(response.worktree.branch, "feature");

    let recorded = server.take_request();
    assert_eq!(recorded.method, "GET");
    assert_eq!(recorded.path, "/v1/projects/proj_1/worktrees/wt_1");
    server.join();
}

#[tokio::test]
async fn worktree_delete_sends_force_flag() {
    let server = test_support::server(vec![(200, json!({"ok": true}))]);

    let request = DeleteWorktreeRequest { force: true };
    let ack = server
        .client()
        .worktree_delete(&project_scope("proj_1"), "wt_1", &request)
        .await
        .expect("delete");
    assert!(ack.ok);

    let recorded = server.take_request();
    assert_eq!(recorded.method, "DELETE");
    assert_eq!(recorded.path, "/v1/projects/proj_1/worktrees/wt_1");
    assert_eq!(recorded.body["force"], true);
    server.join();
}

#[tokio::test]
async fn worktree_reset_posts_mode_and_target() {
    let server = test_support::server(vec![(200, json!({"ok": true, "message": "done"}))]);

    let request =
        ResetWorktreeRequest { mode: ResetMode::Hard, target_ref: Some("origin/main".to_string()) };
    let ack = server
        .client()
        .worktree_reset(&project_scope("proj_1"), "wt_1", &request)
        .await
        .expect("reset");
    assert!(ack.ok);
    assert_eq!(ack.message.as_deref(), Some("done"));

    let recorded = server.take_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/projects/proj_1/worktrees/wt_1/reset");
    assert_eq!(recorded.body["mode"], "hard");
    assert_eq!(recorded.body["target_ref"], "origin/main");
    server.join();
}

#[tokio::test]
async fn project_get_propagates_error_status() {
    let server = test_support::server(vec![(404, json!({"error": "missing"}))]);

    let error = server.client().project_get(&project_scope("missing")).await.expect_err("error");
    assert!(error.contains("404"));

    let recorded = server.take_request();
    assert_eq!(recorded.path, "/v1/projects/missing");
    server.join();
}

#[tokio::test]
async fn project_api_rejects_scope_that_conflicts_with_gateway_endpoint() {
    let endpoint_tenant = TenantScope::new("platform-a", "company-a").expect("endpoint tenant");
    let request_tenant = TenantScope::new("platform-b", "company-b").expect("request tenant");
    let server = test_support::server_with_tenant_scope(Vec::new(), endpoint_tenant);

    let error = server
        .client()
        .project_list(
            &request_tenant,
            &ListProjectsRequest { cursor: None, limit: None, query: None, status: None },
        )
        .await
        .expect_err("conflicting tenant scope should be rejected before sending");

    assert!(error.contains("does not match gateway endpoint tenant scope"));
    server.join();
}

#[tokio::test]
async fn project_api_uses_project_worktree_routes() {
    let server = test_support::server(vec![
        (200, json!({"items":[]})),
        (200, json!({"project":project_json()})),
        (200, json!({"project":project_json()})),
        (200, json!({"project":project_json()})),
        (200, json!({"items":[]})),
        (200, json!({"items":[]})),
        (201, json!({"worktree":worktree_json()})),
        (200, json!({"worktree":worktree_json()})),
        (200, json!({"ok":true})),
        (200, json!({"ok":true})),
    ]);
    let scope = project_scope("project /one");
    server
        .client()
        .project_list(&tenant_scope(), &ListProjectsRequest::default())
        .await
        .expect("list");
    server
        .client()
        .project_resolve(
            &tenant_scope(),
            &ResolveProjectRequest {
                directory: "/work/demo".to_string(),
                create_if_missing: false,
            },
        )
        .await
        .expect("resolve");
    server.client().project_get(&scope).await.expect("detail");
    server
        .client()
        .project_update(
            &scope,
            &UpdateProjectRequest { name: Some("renamed".to_string()), ..Default::default() },
        )
        .await
        .expect("update");
    server.client().project_change_records(&scope, "/work/demo").await.expect("records");
    server.client().project_worktrees(&scope).await.expect("worktrees");
    server
        .client()
        .project_worktree_create(
            &scope,
            &CreateWorktreeRequest {
                name: "feature".to_string(),
                branch: "feature".to_string(),
                from_ref: None,
                checkout: false,
            },
        )
        .await
        .expect("create worktree");
    server.client().worktree_get(&scope, "worktree /one").await.expect("worktree detail");
    server
        .client()
        .worktree_delete(&scope, "worktree /one", &DeleteWorktreeRequest { force: true })
        .await
        .expect("delete worktree");
    server
        .client()
        .worktree_reset(
            &scope,
            "worktree /one",
            &ResetWorktreeRequest { mode: ResetMode::Hard, target_ref: None },
        )
        .await
        .expect("reset worktree");

    let paths = (0..10).map(|_| server.take_request().path).collect::<Vec<_>>();
    assert_eq!(paths[0], "/v1/projects");
    assert_eq!(paths[1], "/v1/projects/resolve");
    assert_eq!(paths[2], "/v1/projects/project%20%2Fone");
    assert_eq!(paths[3], "/v1/projects/project%20%2Fone");
    assert_eq!(paths[4], "/v1/projects/project%20%2Fone/change-records?directory=%2Fwork%2Fdemo");
    assert_eq!(paths[5], "/v1/projects/project%20%2Fone/worktrees");
    assert_eq!(paths[6], "/v1/projects/project%20%2Fone/worktrees");
    assert_eq!(paths[7], "/v1/projects/project%20%2Fone/worktrees/worktree%20%2Fone");
    assert_eq!(paths[8], "/v1/projects/project%20%2Fone/worktrees/worktree%20%2Fone");
    assert_eq!(paths[9], "/v1/projects/project%20%2Fone/worktrees/worktree%20%2Fone/reset");
    let error = server
        .client()
        .worktree_get(&scope, "   ")
        .await
        .expect_err("blank worktree id must fail before a request");
    assert!(error.contains("must not be empty"));
    server.join();
}
