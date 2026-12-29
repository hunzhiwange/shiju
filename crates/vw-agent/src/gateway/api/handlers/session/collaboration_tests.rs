use super::*;

#[test]
fn collab_08_bound_project_rejects_redirect_and_conflicting_header() {
    let mut query = CatalogQuery { directory: Some("/project/b".into()), ..Default::default() };
    assert!(directory(&query, &HeaderMap::new(), Some("/project/a")).is_err());
    assert_eq!(directory(&query, &HeaderMap::new(), None).unwrap(), "/project/b");
    let mut headers = HeaderMap::new();
    headers.insert("x-directory", "/project/a".parse().unwrap());
    assert!(directory(&query, &headers, None).is_err());
    query.directory = None;
    assert_eq!(directory(&query, &headers, Some("/project/a")).unwrap(), "/project/a");
    assert!(directory(&query, &HeaderMap::new(), None).is_err());
}

#[test]
fn collab_08_no_dispatch_without_registered_handler() {
    let (_, registered) = routes([]);
    assert_eq!(registered.require(Mode::Direct), Err(Error::InsufficientCapability));
    assert_eq!(registered.require(Mode::Plan), Err(Error::InsufficientCapability));
    assert!(registered.actions.is_empty());
    let (_, registered) = routes([Endpoint {
        path: "/example",
        handler: get(|| async {}),
        modes: &[Mode::Direct],
        actions: &[Action::ViewDetails],
    }]);
    assert_eq!(registered.require(Mode::Direct), Ok(()));
    assert_eq!(registered.require(Mode::Plan), Err(Error::InsufficientCapability));
    assert_eq!(registered.actions, [Action::ViewDetails]);
}

#[test]
fn collab_08_closed_tools_and_permission_deny() {
    use crate::tools::{AgentTool, Tool};
    let spec = AgentTool::new(Default::default(), None, "/project/a".into()).spec();
    assert!(tool_visible(&spec, Some(vec!["AgentTool".into()]), false));
    assert!(!tool_visible(&spec, Some(vec![]), false));
    assert!(!tool_visible(&spec, None, true));
    let rules = permission_runtime::next::from_config(&serde_json::json!({"AgentTool":"deny"}));
    assert!(denied(&rules, "east"));
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_08_project_catalog_and_live_dispatch_recheck() {
    use crate::session::session::{CreateInput, create_next};
    let _lock = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "http://127.0.0.1:1/v1",
        Some("synthetic-key"),
    )
    .await;
    let tenant = TenantScope::default();
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let path =
        |d: &tempfile::TempDir| d.path().canonicalize().unwrap().to_string_lossy().into_owned();
    let config = |key: &str, enabled: bool| serde_json::json!({"agents":{(key):{"enabled":enabled,"provider":"","model":"","label":"Twin","allow_as_subagent":true}}});
    for (dir, key) in [(&a, "east"), (&b, "west")] {
        crate::project::from_directory(&tenant, path(dir)).await.unwrap();
        crate::config::update_project(std::path::Path::new(&path(dir)), config(key, true))
            .await
            .unwrap();
    }
    let draft = |dir: &tempfile::TempDir| CatalogQuery {
        directory: Some(path(dir)),
        model: Some("model-recovery/original".into()),
        ..Default::default()
    };
    for (dir, yes, no) in [(&a, "east", "west"), (&b, "west", "east")] {
        let rows = resolve(tenant.clone(), &HeaderMap::new(), draft(dir), None).await.unwrap();
        assert!(rows.iter().any(|row| row.key == yes && row.unavailable_reason.is_none()));
        assert!(!rows.iter().any(|row| row.key == no));
    }
    let directory = path(&a);
    let parent =
        super::super::shared::with_tenant_instance(tenant.clone(), directory.clone(), move || {
            Box::pin(async move {
                Ok(create_next(CreateInput {
                    directory,
                    parent_id: None,
                    permission: None,
                    title: None,
                })
                .await
                .unwrap())
            })
        })
        .await
        .unwrap();
    let bound = |dir: &tempfile::TempDir| CatalogQuery {
        session_id: Some(parent.id.clone()),
        ..draft(dir)
    };
    assert!(recheck(tenant.clone(), bound(&a), "east", None).await.is_ok());
    assert!(recheck(tenant.clone(), bound(&b), "west", None).await.is_err());
    assert!(
        recheck(TenantScope::new("other", "other").unwrap(), bound(&a), "east", None)
            .await
            .is_err()
    );
    assert!(
        recheck(tenant.clone(), CatalogQuery { disable_tools: true, ..bound(&a) }, "east", None)
            .await
            .is_err()
    );
    crate::config::update_project(std::path::Path::new(&path(&a)), config("east", false))
        .await
        .unwrap();
    assert!(recheck(tenant, bound(&a), "east", None).await.is_err());
}
