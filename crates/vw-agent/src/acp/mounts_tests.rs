#[tokio::test]
async fn acp_server_skill_overlay_accepts_native_directory() {
    agent_acp::host_migration_53_overlay_contracts::acp_server_skill_overlay_accepts_native_directory::<super::backend::NativeAcpHost>().await;
}

#[tokio::test]
async fn acp_server_skill_overlay_invokes_reads_attachment_and_rediscovers_without_full_access() {
    agent_acp::host_migration_53_overlay_contracts::acp_server_skill_overlay_invokes_reads_attachment_and_rediscovers_without_full_access::<super::backend::NativeAcpHost, crate::tools::context::AgentContextHost>(
        |id, root, sources| {
            let context = crate::tools::ToolUseContext::new(id, Some(root.to_str().unwrap().into()));
            std::sync::Arc::new(match sources {
                Some(sources) => context.with_session_skills(sources).with_explicitly_requested_skills(["overlay_probe"]),
                None => context,
            })
        },
        |id, root, context, bind| {
            let security = if bind { crate::security::SecurityPolicy { workspace_dir: root.into(), workspace_only: true, ..Default::default() } } else { Default::default() };
            let tool = crate::tools::skill::SkillTool::new_with_runtime_config(std::sync::Arc::new(security), id, false, root.into(), std::sync::Arc::new(crate::config::Config::default()));
            std::sync::Arc::new(if bind { tool.with_skill_directory_context(context) } else { tool })
        },
        |root| std::sync::Arc::new(crate::tools::file_read::FileReadTool::new(std::sync::Arc::new(crate::security::SecurityPolicy { workspace_dir: root.into(), workspace_only: true, ..Default::default() }))),
        |root, sources| crate::skills::load_session_skills(root, &crate::config::Config::default(), sources, false).map_err(|error| error.to_string()),
    ).await;
}

#[tokio::test]
async fn acp_server_skill_overlay_rejects_conflicts_and_failed_mcp_without_publishing() {
    agent_acp::host_migration_53_overlay_contracts::acp_server_skill_overlay_rejects_conflicts_and_failed_mcp_without_publishing::<super::backend::NativeAcpHost>().await;
}

#[tokio::test]
async fn acp_server_skill_overlay_and_real_mcp_execute_in_one_prepared_session() {
    agent_acp::host_migration_53_overlay_contracts::acp_server_skill_overlay_and_real_mcp_execute_in_one_prepared_session::<super::backend::NativeAcpHost, crate::tools::context::AgentContextHost>(native_overlay_context, native_overlay_skill).await;
}

#[cfg(unix)]
#[tokio::test]
async fn acp_server_skill_overlay_permission_change_revokes_read_and_invocation() {
    agent_acp::host_migration_53_overlay_contracts::acp_server_skill_overlay_permission_change_revokes_read_and_invocation::<super::backend::NativeAcpHost>(|root, sources| crate::skills::load_session_skills(root, &crate::config::Config::default(), sources, true).map_err(|error| error.to_string())).await;
}

#[tokio::test]
async fn acp_server_skill_overlay_retains_native_skill_permission_denial() {
    agent_acp::host_migration_53_overlay_contracts::acp_server_skill_overlay_retains_native_skill_permission_denial::<super::backend::NativeAcpHost, crate::tools::context::AgentContextHost>(native_overlay_context, native_overlay_skill).await;
}

#[tokio::test]
async fn acp_server_skill_overlay_same_name_sources_are_isolated_and_explicit_empty_clears() {
    agent_acp::host_migration_53_overlay_contracts::acp_server_skill_overlay_same_name_sources_are_isolated_and_explicit_empty_clears::<super::backend::NativeAcpHost>(|root, sources| crate::skills::load_session_skills(root, &crate::config::Config::default(), sources, true).map_err(|error| error.to_string())).await;
}

fn native_overlay_context(
    id: &str,
    root: &std::path::Path,
    sources: super::mounts::SessionSkillSources,
    deny: bool,
) -> std::sync::Arc<crate::tools::ToolUseContext> {
    let context = crate::tools::ToolUseContext::new(id, Some(root.to_str().unwrap().into()))
        .with_session_skills(sources);
    std::sync::Arc::new(if deny {
        context.with_delegated_skill_rules(vec![permission_types::Rule {
            permission: "skill".into(),
            pattern: "overlay_probe".into(),
            action: permission_types::Action::Deny,
        }])
    } else {
        context.with_explicitly_requested_skills(["overlay_probe"])
    })
}
fn native_overlay_skill(
    id: String,
    root: &std::path::Path,
) -> std::sync::Arc<dyn crate::tools::Tool> {
    std::sync::Arc::new(crate::tools::skill::SkillTool::new_with_runtime_config(
        std::sync::Arc::new(crate::security::SecurityPolicy::default()),
        id,
        false,
        root.into(),
        std::sync::Arc::new(crate::config::Config::default()),
    ))
}

#[cfg(unix)]
#[tokio::test]
async fn acp_mounted_skill_file_read_uses_only_the_current_scoped_lease() {
    use acp_server::server::BackendMountRequest;
    use acp_types::{SessionMountRevision, SessionMountSelection, SessionSkillMount};
    use serde_json::json;
    use std::sync::Arc;
    use tool_context::{decision::security_decision, executor::execute_tool_from_registry};
    use vw_api_transport::{TenantScope, id::UserId};

    let workspace = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let selected = external.path().join("selected");
    std::fs::create_dir(&selected).unwrap();
    std::fs::write(
        selected.join("SKILL.md"),
        "---\nname: mounted_read\ndescription: exercise scoped read\n---\nRead value.txt.\n",
    )
    .unwrap();
    let attachment = selected.join("value.txt");
    std::fs::write(&attachment, "mounted read receipt").unwrap();
    let unselected = external.path().join("unselected.txt");
    std::fs::write(&unselected, "unselected").unwrap();
    let alias = external.path().join("alias.txt");
    std::os::unix::fs::symlink(&attachment, &alias).unwrap();

    let tenant = TenantScope::default();
    let scope = session_port::SessionScope::new(tenant.clone(), workspace.path()).unwrap();
    let session = "mounted-file-read";
    let (sources, _) = agent_acp::mounts::prepare_skills(
        &scope,
        session,
        &BackendMountRequest {
            skills: Some(SessionMountSelection {
                version: 1,
                skills: vec![SessionSkillMount {
                    name: "mounted_read".into(),
                    path: selected.to_str().unwrap().into(),
                }],
            }),
            mcp_servers: vec![],
        },
        &[],
        SessionMountRevision(1),
        &Default::default(),
        Vec::new,
    )
    .unwrap();
    let security = Arc::new(crate::security::SecurityPolicy {
        workspace_dir: scope.directory().into(),
        workspace_only: true,
        ..Default::default()
    });
    let tools: Vec<Box<dyn crate::tools::Tool>> =
        vec![Box::new(crate::tools::file_read::FileReadTool::new(security.clone()))];
    let context = |id: &str| {
        Arc::new(
            crate::tools::ToolUseContext::new(
                id,
                Some(scope.directory().to_string_lossy().into_owned()),
            )
            .with_security(security.clone())
            .with_session_skills(sources.clone()),
        )
    };
    let read = |path: &std::path::Path, ctx| {
        execute_tool_from_registry(&tools, "file_read", json!({"path": path}), ctx)
    };
    assert!(!security.is_path_allowed(attachment.to_str().unwrap()));
    let receipt = read(&attachment, context(session)).await.unwrap();
    assert!(receipt.result.is_success());
    assert!(receipt.result.model_result.to_string().contains("mounted read receipt"));
    for path in [&unselected, &alias] {
        assert!(read(path, context(session)).await.is_err(), "{path:?}");
    }
    assert!(read(&attachment, context("another-session")).await.is_err());
    let foreign_project = Arc::new(
        crate::tools::ToolUseContext::new(
            session,
            Some(external.path().to_string_lossy().into_owned()),
        )
        .with_security(security.clone())
        .with_session_skills(sources.clone()),
    );
    assert!(read(&attachment, foreign_project).await.is_err());

    let foreign_tenant = TenantScope::new("other-platform", "other-company").unwrap();
    let foreign_user = tenant.with_user_id(UserId::new("other-user").unwrap());
    for foreign in [foreign_tenant, foreign_user] {
        crate::session::ui_store::with_tenant_scope(foreign, async {
            assert!(read(&attachment, context(session)).await.is_err());
        })
        .await;
    }

    let input = json!({"path": attachment});
    let mut write_spec = tools[0].spec();
    write_spec.id = "file_write".into();
    write_spec.read_only = false;
    assert!(matches!(
        security_decision(&write_spec, input.clone(), context(session).as_ref(), false),
        tool_context::PermissionDecision::Deny { .. }
    ));
    let mut restricted = security.as_ref().clone();
    restricted.forbidden_paths.push(attachment.to_string_lossy().into_owned());
    let restricted_context = context(session).as_ref().clone().with_security(Arc::new(restricted));
    assert!(matches!(
        security_decision(&tools[0].spec(), input, &restricted_context, false),
        tool_context::PermissionDecision::Deny { .. }
    ));
    sources.revoke();
    assert!(read(&attachment, context(session)).await.is_err());
}
