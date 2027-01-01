use super::*;
use acp_types::{AcpSessionOptions, DEFAULT_EVENT_MAX_SEGMENTS};
use message_types as message;
fn assistant_message_text(error: Error) -> String {
    match error {
        Error::Api(message::AssistantError::Unknown { message }) => message,
        other => panic!("expected unknown assistant error, got {other:?}"),
    }
}

#[test]
fn clone_non_empty_tools_trims_entries_and_drops_empty_values() {
    assert_eq!(
        clone_non_empty_tools(&[" shell ".to_string(), "".to_string(), " edit".to_string()]),
        Some(vec!["shell".to_string(), "edit".to_string()])
    );
    assert_eq!(clone_non_empty_tools(&[" ".to_string(), "\t".to_string()]), None);
}

#[test]
fn clone_non_empty_tools_preserves_order_and_duplicates() {
    assert_eq!(
        clone_non_empty_tools(&[" edit ".to_string(), "shell".to_string(), "edit".to_string(),]),
        Some(vec!["edit".to_string(), "shell".to_string(), "edit".to_string()])
    );
}

#[test]
fn normalize_session_name_rejects_blank_names() {
    assert_eq!(normalize_session_name(Some("  worktree  ")).as_deref(), Some("worktree"));
    assert_eq!(normalize_session_name(Some("   ")), None);
    assert_eq!(normalize_session_name(None), None);
}

#[test]
fn session_event_log_for_record_uses_bounded_defaults() {
    let log = session_event_log_for_record("session-1");

    assert_eq!(log.segment_count, DEFAULT_EVENT_MAX_SEGMENTS);
    assert_eq!(log.max_segments, DEFAULT_EVENT_MAX_SEGMENTS);
    assert!(log.max_segment_bytes > 0);
}

#[test]
fn session_state_options_omits_empty_state_and_filters_allowed_tools() {
    assert_eq!(session_state_options(None), None);
    assert_eq!(session_state_options(Some(&AcpSessionOptions::default())), None);

    let state = session_state_options(Some(&AcpSessionOptions {
        model: Some("gpt-5".to_string()),
        allowed_tools: Some(vec![" shell ".to_string(), " ".to_string(), "edit".to_string()]),
        max_turns: Some(4),
    }))
    .expect("non-empty options should produce state");

    assert_eq!(state.model.as_deref(), Some("gpt-5"));
    assert_eq!(state.allowed_tools, Some(vec!["shell".to_string(), "edit".to_string()]));
    assert_eq!(state.max_turns, Some(4));
}

#[test]
fn session_state_options_keeps_model_or_turns_without_tools() {
    let model_only = session_state_options(Some(&AcpSessionOptions {
        model: Some("gpt-5-mini".to_string()),
        allowed_tools: None,
        max_turns: None,
    }))
    .expect("model should be state");
    assert_eq!(model_only.model.as_deref(), Some("gpt-5-mini"));
    assert_eq!(model_only.allowed_tools, None);

    let turns_only = session_state_options(Some(&AcpSessionOptions {
        model: None,
        allowed_tools: Some(vec![" ".to_string()]),
        max_turns: Some(2),
    }))
    .expect("turns should be state even when tools are blank");
    assert_eq!(turns_only.allowed_tools, None);
    assert_eq!(turns_only.max_turns, Some(2));
}

#[test]
fn session_state_options_keeps_explicit_empty_tool_state() {
    let state = session_state_options(Some(&AcpSessionOptions {
        model: None,
        allowed_tools: Some(Vec::new()),
        max_turns: None,
    }))
    .expect("an explicitly supplied tool option creates session state");

    assert_eq!(state.model, None);
    assert_eq!(state.allowed_tools, None);
    assert_eq!(state.max_turns, None);
}

#[test]
fn missing_session_error_includes_search_boundary_and_create_command() {
    let named =
        assistant_message_text(missing_session_error("/repo", "claude-code", Some("session-a")));
    assert!(named.contains("searched up to /repo"));
    assert!(named.contains("vwacp claude-code sessions new --name session-a"));

    let unnamed = assistant_message_text(missing_session_error("/repo", "claude-code", None));
    assert!(unnamed.contains("vwacp claude-code sessions new"));
    assert!(!unnamed.contains("--name"));
}

#[test]
fn missing_session_error_treats_blank_name_as_unnamed() {
    let message =
        assistant_message_text(missing_session_error("/repo", "claude-code", Some(" \n\t ")));

    assert!(message.contains("vwacp claude-code sessions new"));
    assert!(!message.contains("--name"));
}

#[test]
fn acp_native_11_draft_supersession_is_scoped_and_old_drop_cannot_remove_new_request() {
    use crate::acp::{cache::DraftRequest, host::DraftScope};
    let mut scope = DraftScope {
        gateway: "gateway",
        identity: "one",
        form: "window/form",
        project: "project",
        directory: Path::new("/one"),
        backend: "agent",
    };
    let start = |scope: &DraftScope<'_>| DraftRequest::begin(Default::default(), scope);
    let old = start(&scope);
    scope.identity = "two";
    let account = start(&scope);
    scope.identity = "one";
    scope.directory = Path::new("/two");
    let directory = start(&scope);
    scope.directory = Path::new("/one");
    let current = start(&scope);
    assert!(old.stop.is_cancelled());
    drop(old);
    let latest = start(&scope);
    assert!(current.stop.is_cancelled());
    for request in [latest, account, directory] {
        assert!(!request.stop.is_cancelled());
    }
}

#[test]
fn acp_native_11_draft_requires_existing_absolute_workspace() {
    use crate::acp::host_migration_20_tests::CacheHost;
    use vw_api_acp_model::native_options::AcpNativeError::MissingDirectory;
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(draft_workspace::<CacheHost>(Path::new(".")), Err(MissingDirectory));
    assert_eq!(draft_workspace::<CacheHost>(&dir.path().join("missing")), Err(MissingDirectory));
    assert_eq!(
        draft_workspace::<CacheHost>(dir.path()).unwrap(),
        dir.path().canonicalize().unwrap()
    );
}

#[test]
fn session_model_lease_key_is_stable_sensitive_to_inputs_and_never_leaks_secrets() {
    use crate::acp::host_migration_20_tests::CacheHost;
    use std::collections::HashMap;

    let base_cfg = config::schema::AcpAgentConfig {
        command: "codex-acp".to_string(),
        args: vec!["--stdio".to_string()],
        env: HashMap::from([("A".to_string(), "1".to_string())]),
    };
    let mut model = crate::prompt::acp_route_model(&json!({}));
    model.provider_id = "openai".to_string();
    model.id = "gpt-5".to_string();
    model.api.adapter = "openai".to_string();
    model.api.url = "https://api.openai.com/v1".to_string();

    let mut provider_info = crate::stream::acp_route_provider_info();
    provider_info.id = "openai".to_string();
    provider_info.key = Some("sk-super-secret-token-value".to_string());

    let auth_info =
        agent_auth::Info::Api(agent_auth::ApiInfo { key: "auth-secret-token-value".to_string() });
    let options = ParsedAcpOptions::default();
    let openclaw_mcp = serde_json::Map::new();
    let cwd = Path::new("/tmp/session-lease-workspace");

    let baseline = session_model_lease_key::<CacheHost>(&SessionModelLeaseInput {
        scoped_session: "session-lease-1",
        acp_agent_name: "codex",
        base_acp_cfg: &base_cfg,
        cwd,
        model: &model,
        provider_info: &provider_info,
        auth_info: Some(&auth_info),
        parsed_options: &options,
        openclaw_mcp: &openclaw_mcp,
        restricted_flags: 0,
        config_revision: 1,
    });
    assert_eq!(baseline.len(), 64);
    assert!(!baseline.contains("sk-super-secret-token-value"));
    assert!(!baseline.contains("auth-secret-token-value"));

    let identical = session_model_lease_key::<CacheHost>(&SessionModelLeaseInput {
        scoped_session: "session-lease-1",
        acp_agent_name: "codex",
        base_acp_cfg: &base_cfg,
        cwd,
        model: &model,
        provider_info: &provider_info,
        auth_info: Some(&auth_info),
        parsed_options: &options,
        openclaw_mcp: &openclaw_mcp,
        restricted_flags: 0,
        config_revision: 1,
    });
    assert_eq!(baseline, identical);

    let mut changed_provider = provider_info.clone();
    changed_provider.key = Some("sk-rotated-secret-token".to_string());
    let rotated = session_model_lease_key::<CacheHost>(&SessionModelLeaseInput {
        scoped_session: "session-lease-1",
        acp_agent_name: "codex",
        base_acp_cfg: &base_cfg,
        cwd,
        model: &model,
        provider_info: &changed_provider,
        auth_info: Some(&auth_info),
        parsed_options: &options,
        openclaw_mcp: &openclaw_mcp,
        restricted_flags: 0,
        config_revision: 1,
    });
    assert_ne!(baseline, rotated);

    let changed_revision = session_model_lease_key::<CacheHost>(&SessionModelLeaseInput {
        scoped_session: "session-lease-1",
        acp_agent_name: "codex",
        base_acp_cfg: &base_cfg,
        cwd,
        model: &model,
        provider_info: &provider_info,
        auth_info: Some(&auth_info),
        parsed_options: &options,
        openclaw_mcp: &openclaw_mcp,
        restricted_flags: 0,
        config_revision: 2,
    });
    assert_ne!(baseline, changed_revision);

    let mut changed_options = options.clone();
    changed_options.permission_mode = Some(PermissionMode::ApproveAll);
    let changed_perm = session_model_lease_key::<CacheHost>(&SessionModelLeaseInput {
        scoped_session: "session-lease-1",
        acp_agent_name: "codex",
        base_acp_cfg: &base_cfg,
        cwd,
        model: &model,
        provider_info: &provider_info,
        auth_info: Some(&auth_info),
        parsed_options: &changed_options,
        openclaw_mcp: &openclaw_mcp,
        restricted_flags: 0,
        config_revision: 1,
    });
    assert_ne!(baseline, changed_perm);
}

#[cfg(unix)]
#[tokio::test]
async fn session_model_lease_reuses_client_across_turns_and_evicts_on_revocation_or_expiry() {
    use crate::acp::host_migration_20_tests::CacheHost;
    use model_transport::RelayIdentity;
    use std::time::Duration;

    let unique = format!(
        "lease-reuse-{}-{}",
        std::process::id(),
        web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let tenant = CacheHost::tenant();
    let cwd = Path::new("/tmp/session-lease-reuse");
    let cfg = config::schema::AcpAgentConfig {
        command: "unit-agent".to_string(),
        args: vec!["--stdio".to_string()],
        env: Default::default(),
    };
    let identity = RelayIdentity {
        tenant: tenant.clone(),
        project: "project".to_string(),
        session: unique.clone(),
        provider: "openai".to_string(),
        model: "gpt-5".to_string(),
        generation: 1,
    };
    let profile = Arc::new(AcpLaunchProfile::new(&cfg, identity).expect("launch profile"));
    let mut parsed_options = ParsedAcpOptions::default();
    parsed_options.runtime_identity = Some(unique.clone());
    let lease_key = format!("lease-key-{unique}");

    let entry = register_leased_session_model_client::<CacheHost>(
        "codex",
        &cfg,
        cwd,
        &parsed_options,
        None,
        None,
        None,
        None,
        None,
        None,
        Arc::clone(&profile),
        lease_key.clone(),
        Duration::from_secs(60),
    );
    assert!(!entry.request_owned);

    let (reused_entry, reused_profile, reused_cfg) =
        find_reusable_session_model_client(&tenant, &unique, &lease_key)
            .await
            .expect("second turn should reuse leased ACP client");
    assert!(Arc::ptr_eq(&reused_entry.client, &entry.client));
    assert!(Arc::ptr_eq(&reused_profile, &profile));
    assert_eq!(reused_cfg.command, cfg.command);

    profile.binding.revoke();
    assert!(
        find_reusable_session_model_client(&tenant, &unique, &lease_key).await.is_none(),
        "revoked binding must invalidate and evict leased client"
    );

    let expired_session = format!("{unique}-expired");
    let expired_identity = RelayIdentity {
        tenant: tenant.clone(),
        project: "project".to_string(),
        session: expired_session.clone(),
        provider: "openai".to_string(),
        model: "gpt-5".to_string(),
        generation: 2,
    };
    let expired_profile =
        Arc::new(AcpLaunchProfile::new(&cfg, expired_identity).expect("expired launch profile"));
    let mut expired_options = ParsedAcpOptions::default();
    expired_options.runtime_identity = Some(expired_session.clone());
    let expired_key = format!("lease-key-{expired_session}");
    let expired_entry = register_leased_session_model_client::<CacheHost>(
        "codex",
        &cfg,
        cwd,
        &expired_options,
        None,
        None,
        None,
        None,
        None,
        None,
        expired_profile,
        expired_key.clone(),
        Duration::ZERO,
    );

    sweep_expired_leased_clients().await;
    assert!(!ACP_CLIENT_CACHE.lock().contains_key(&expired_entry.key));
    assert!(
        find_reusable_session_model_client(&tenant, &expired_session, &expired_key).await.is_none()
    );
}
