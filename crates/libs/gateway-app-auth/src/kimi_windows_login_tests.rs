use super::*;
use crate::test_support;
use serde_json::json;
use vw_api_app_auth::{AuthRegion, KimiWindowsLoginPhase};

const CREDENTIALS: AgentAppsAuthCredentials<'_> =
    AgentAppsAuthCredentials { username: "unused", password: "unused", principal_token: "unused" };

#[tokio::test]
async fn kimi_windows_login_client_uses_explicit_management_start_read_and_cancel() {
    let terminal = json!({"id":"test-id", "title":"Kimi Code", "phase":"running",
        "output":"private-device-challenge", "truncated":false, "exit_code":null});
    let server =
        test_support::server(vec![(201, terminal.clone()), (200, terminal), (202, json!(null))]);
    let client = server.client();
    let started = client
        .kimi_windows_login_start(
            "local",
            &CREDENTIALS,
            &KimiWindowsLoginRequest { region: AuthRegion::Global },
        )
        .await
        .unwrap();
    assert_eq!(started.phase, KimiWindowsLoginPhase::Running);
    assert!(!format!("{started:?}").contains("private-device-challenge"));
    let read = client.kimi_windows_login_read("local", &CREDENTIALS, &started.id).await.unwrap();
    assert_eq!(read.output, "private-device-challenge");
    client.kimi_windows_login_cancel("local", &CREDENTIALS, &started.id).await.unwrap();
    for (method, body) in
        [("POST", json!({"region":"global"})), ("GET", json!(null)), ("DELETE", json!(null))]
    {
        let request = server.take_request();
        assert_eq!(request.method, method);
        assert!(request.path.starts_with("/v1/agent-apps/auth/kimi/windows-terminal"));
        assert!(request.path.contains("host_id=local"));
        assert!(request.path.contains("service=kimi_oauth"));
        assert_eq!(request.body, body);
        assert!(request.header("cache-control").unwrap().contains("no-store"));
    }
    server.join();
}

#[tokio::test]
async fn kimi_windows_login_client_rejects_arbitrary_paths_without_sending_a_request() {
    let server = test_support::server(vec![]);
    for id in ["", "../other", "id?command=evil", "id/other"] {
        assert!(matches!(
            server.client().kimi_windows_login_read("local", &CREDENTIALS, id).await,
            Err(AgentAppsAuthError::Request(AuthErrorCode::InvalidInput))
        ));
    }
    server.join();
}
