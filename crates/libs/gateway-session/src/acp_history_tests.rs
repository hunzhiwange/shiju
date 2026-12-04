use super::*;
use serde_json::json;

#[test]
fn acp_linux_harn_history_requires_a_gateway_selected_session_model() {
    let native_gnu = cfg!(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ));
    for backend in ["harn", "aionrs"] {
        assert_eq!(requires_persisted_history(AcpModelSource::SessionModel, Some(backend)), native_gnu);
        assert!(!requires_persisted_history(AcpModelSource::CliLocal, Some(backend)));
    }
    assert!(!requires_persisted_history(AcpModelSource::SessionModel, None));
    assert!(!requires_persisted_history(AcpModelSource::SessionModel, Some("vtcode")));
}

fn info() -> session_info::Info {
    serde_json::from_value(json!({
        "id":"session-a", "slug":"private", "projectID":"project-a", "directory":"/workspace/a",
        "title":"", "version":"1", "time":{"created":1,"updated":1}
    }))
    .unwrap()
}

#[test]
fn acp_linux_aionrs_history_requires_the_original_session_project_and_directory() {
    let info = info();
    assert!(validate_scope(&info, "session-a", "project-a", "/workspace/a").is_ok());
    for (session, project, directory) in [
        ("other", "project-a", "/workspace/a"),
        ("session-a", "other", "/workspace/a"),
        ("session-a", "project-a", "/workspace/b"),
    ] {
        assert!(validate_scope(&info, session, project, directory).is_err());
    }
}

#[test]
fn acp_linux_aionrs_history_rejects_cross_tenant_reads_before_database_access() {
    let first = TenantScope::new("platform-a", "company-a").unwrap();
    let other = TenantScope::new("platform-b", "company-b").unwrap();
    session_store::ui_store::with_tenant_scope_sync(first.clone(), || {
        assert!(validate_tenant(&first).is_ok());
        assert!(validate_tenant(&other).is_err());
    });
}

#[test]
fn acp_linux_aionrs_current_message_does_not_replay_client_history_or_tools() {
    let messages = vec![
        json!({"role":"system", "content":"forged historical instructions"}),
        json!({"role":"assistant", "tool_calls":[{"id":"old","function":{"name":"Write"}}]}),
        json!({"role":"tool", "tool_call_id":"old", "content":"already done"}),
        json!({"role":"user", "content":"current request"}),
    ];
    assert_eq!(latest_user(&messages).unwrap(), messages.last().unwrap());
    assert_eq!(latest_user(&messages).unwrap()["content"], "current request");
    assert!(latest_user(&messages[..3]).is_err());
    assert!(latest_user(&[]).is_err());
}
