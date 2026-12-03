use super::*;
use vw_api_transport::UserId;

fn owner(user: &str) -> Owner {
    Owner {
        tenant: TenantScope::new("platform", "company")
            .unwrap()
            .with_user_id(UserId::new(user).unwrap()),
        principal: user.into(),
        host: "local".into(),
    }
}

fn stored(sessions: &Sessions, owner: Owner) -> oneshot::Receiver<()> {
    let (cancel, cancelled) = oneshot::channel();
    let mut snapshot = Snapshot::running("test-id".into());
    snapshot.output = "https://auth.kimi.ai/device?code=private-challenge".into();
    sessions.0.lock().insert(
        "test-id".into(),
        Entry { owner, snapshot: Arc::new(Mutex::new(snapshot)), cancel: Some(cancel) },
    );
    cancelled
}

#[test]
fn windows_kimi_terminal_output_is_readable_only_by_the_initiating_user_tenant_and_host() {
    let sessions = Sessions::default();
    let _cancelled = stored(&sessions, owner("alice"));
    assert!(sessions.get(&owner("alice"), "test-id").unwrap().output.contains("private-challenge"));
    let mut other_company = owner("alice");
    other_company.tenant = TenantScope::new("platform", "other-company").unwrap();
    let mut other_host = owner("alice");
    other_host.host = "other-host".into();
    for foreign in [owner("bob"), other_company, other_host] {
        assert!(matches!(sessions.get(&foreign, "test-id"), Err(AuthErrorCode::NotFound)));
        assert_eq!(sessions.cancel(&foreign, "test-id"), Err(AuthErrorCode::NotFound));
    }
    assert!(sessions.get(&owner("alice"), "test-id").unwrap().output.contains("private-challenge"));
}

#[tokio::test]
async fn windows_kimi_terminal_cancel_clears_challenge_before_process_cleanup_acknowledgement() {
    let sessions = Sessions::default();
    let cancelled = stored(&sessions, owner("alice"));
    sessions.cancel(&owner("alice"), "test-id").unwrap();
    cancelled.await.unwrap();
    let snapshot = sessions.get(&owner("alice"), "test-id").unwrap();
    assert!(snapshot.output.is_empty());
    assert!(snapshot.hide_output);
    assert_eq!(snapshot.phase, Phase::Running); // Still waiting for the Job to be empty.
    sessions.cancel(&owner("alice"), "test-id").unwrap();
}

#[test]
fn windows_kimi_terminal_expired_metadata_is_removed() {
    let sessions = Sessions::default();
    let _cancelled = stored(&sessions, owner("alice"));
    let state = sessions.0.lock()["test-id"].snapshot.clone();
    {
        let mut state = state.lock();
        state.clear_challenge();
        state.phase = Phase::Completed;
        state.finished = Some(Instant::now() - RETENTION - Duration::from_secs(1));
    }
    assert!(matches!(sessions.get(&owner("alice"), "test-id"), Err(AuthErrorCode::NotFound)));
    assert!(sessions.0.lock().is_empty());
}

#[test]
fn windows_kimi_terminal_request_does_not_accept_supplier_commands_or_environment() {
    for input in [
        serde_json::json!({"region":"global","command":"evil.exe"}),
        serde_json::json!({"region":"global","args":["update"]}),
        serde_json::json!({"region":"global","env":{"VW_KIMI_RELAY_TOKEN":"private"}}),
        serde_json::json!({"region":"global","home":"C:/foreign"}),
    ] {
        assert!(serde_json::from_value::<Start>(input).is_err());
    }
    assert!(serde_json::from_value::<Start>(serde_json::json!({"region":"global"})).is_ok());
}

#[tokio::test]
async fn windows_kimi_terminal_rejects_wrong_service_before_host_resolution() {
    let result = authorize(
        PolicyFile(None),
        owner("alice").tenant,
        HeaderMap::new(),
        Target { host_id: "local".into(), service: Some(AuthService::CodexOauth) },
    )
    .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn windows_kimi_terminal_route_rejects_command_injection_without_starting_a_process() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let router =
        routes().layer(Extension(PolicyFile(None))).layer(Extension(owner("alice").tenant));
    let response = router
        .oneshot(
            Request::post(format!("{PREFIX}?host_id=local"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"region":"global","command":"evil.exe"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
