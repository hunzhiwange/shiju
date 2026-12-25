use super::{AgentAppsLifecycleError, test_support};
use serde_json::json;
use vw_api_app_operations::{
    AppActionPreviewId, AppActionPreviewRequest, AppActionSubmitRequest, AppOperationPhase,
};
use vw_api_transport::id::TaskId;

#[tokio::test]
async fn cc_apps_lifecycle_sdk_roundtrip_preserves_ids_and_recovers_by_reading() {
    let request = json!({"appId":"codex","action":"install","target":{"kind":"environment","environment":{"kind":"macos"}}});
    let request = serde_json::from_value::<AppActionPreviewRequest>(request).unwrap();
    let preview = json!({"previewId":"preview-1","request":request,"source":"native","confirmationRequired":true,"summary":"Review","displayCommand":null});
    let status = json!({"operationId":"op /?","status":"running","phase":"executing"});
    let server = test_support::server(vec![
        (200, preview),
        (202, json!({"operationId":"op /?","status":"queued"})),
        (503, json!({"code":"disconnected"})),
        (200, status.clone()),
        (200, status),
        (200, json!({"operationId":"op /?","status":"cancelled","phase":"terminal"})),
    ]);
    let client = test_support::client(
        server
            .client()
            .transport
            .endpoint()
            .clone()
            .with_auth(gateway_endpoint::GatewayAuth { skey: Some("lifecycle-token".into()) }),
    )
    .unwrap();
    let preview = client.agent_apps_action_preview("host /", &request).await.unwrap();
    let submit = AppActionSubmitRequest { preview_id: preview.preview_id, confirmed: true };
    let accepted = client.agent_apps_action_submit("host /", &submit).await.unwrap();
    let id = accepted.operation_id;
    assert_eq!(id, TaskId::from("op /?"));
    assert!(matches!(
        client.agent_apps_operation_events("host /", &id).await,
        Err(AgentAppsLifecycleError::Http { status: 503, .. })
    ));
    assert_eq!(client.agent_apps_operation("host /", &id).await.unwrap().operation_id, id);
    assert_eq!(client.agent_apps_operation_events("host /", &id).await.unwrap().operation_id, id);
    let cancelled = client.agent_apps_operation_cancel("host /", &id).await.unwrap();
    assert_eq!(cancelled.operation_id, id);
    assert_eq!(cancelled.phase, AppOperationPhase::Terminal);
    for (method, path) in [
        ("POST", "actions/preview"),
        ("POST", "actions"),
        ("GET", "operations/op%20%2F%3F/events"),
        ("GET", "operations/op%20%2F%3F"),
        ("GET", "operations/op%20%2F%3F/events"),
        ("DELETE", "operations/op%20%2F%3F"),
    ] {
        let recorded = server.take_request();
        assert_eq!(recorded.method, method);
        assert_eq!(recorded.path, format!("/v1/agent-apps/{path}?targetHostId=host+%2F"));
        if path == "actions" {
            assert_eq!(recorded.body, serde_json::to_value(&submit).unwrap());
        }
        if method != "POST" {
            assert_eq!(recorded.body, serde_json::Value::Null);
        }
        assert!(recorded.header("x-platform-id").is_some());
        assert!(recorded.header("x-company-id").is_some());
        assert_eq!(recorded.header("authorization"), Some("Bearer lifecycle-token"));
    }
    server.join();
}

#[tokio::test]
async fn cc_apps_lifecycle_sdk_roundtrip_business_errors_are_not_replayed() {
    for (status, code) in [
        (409, "conflict"),
        (409, "plan_expired"),
        (422, "node_insufficient"),
        (307, "redirect"),
        (503, "unavailable"),
    ] {
        let body = json!({"code":code,"details":{"required":"22"}});
        let server = test_support::server(vec![(status, body.clone())]);
        let request =
            AppActionSubmitRequest { preview_id: AppActionPreviewId("p".into()), confirmed: true };
        assert_eq!(
            server.client().agent_apps_action_submit("host", &request).await.unwrap_err(),
            AgentAppsLifecycleError::Http { status, body }
        );
        assert_eq!(server.take_request().method, "POST");
        server.join();
    }
}

#[tokio::test]
async fn cc_apps_lifecycle_sdk_roundtrip_dropped_reply_and_redirect_never_repeat_write() {
    use std::io::{BufRead, Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};
    for redirect in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut count = 0;
            let mut first_seen = None;
            while Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                        let mut reader = std::io::BufReader::new(&mut stream);
                        let mut length = 0;
                        loop {
                            let mut line = String::new();
                            reader.read_line(&mut line).unwrap();
                            if line == "\r\n" {
                                break;
                            }
                            if let Some(value) =
                                line.to_ascii_lowercase().strip_prefix("content-length:")
                            {
                                length = value.trim().parse::<usize>().unwrap();
                            }
                        }
                        let mut body = vec![0; length];
                        reader.read_exact(&mut body).unwrap();
                        assert_eq!(
                            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["previewId"],
                            "p"
                        );
                        count += 1;
                        first_seen.get_or_insert(Instant::now());
                        if redirect {
                            write!(stream,"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:{port}/replayed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if first_seen
                            .is_some_and(|at: Instant| at.elapsed() > Duration::from_millis(300))
                        {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            count
        });
        let client =
            test_support::client(gateway_endpoint::GatewayEndpoint::new("127.0.0.1", port))
                .unwrap();
        let result = client
            .agent_apps_action_submit(
                "h",
                &AppActionSubmitRequest {
                    preview_id: AppActionPreviewId("p".into()),
                    confirmed: true,
                },
            )
            .await;
        if redirect {
            assert_eq!(
                result.unwrap_err(),
                AgentAppsLifecycleError::Http { status: 307, body: json!("") }
            );
        } else {
            assert!(matches!(result, Err(AgentAppsLifecycleError::Transport(_))));
        }
        assert_eq!(handle.join().unwrap(), 1, "write must reach the server exactly once");
    }
}

#[tokio::test]
async fn cc_apps_lifecycle_sdk_roundtrip_invalid_and_empty_responses() {
    let server = test_support::server(vec![(200, json!({"unexpected":true}))]);
    assert!(matches!(
        server.client().agent_apps_operation("h", &TaskId::from("id")).await,
        Err(AgentAppsLifecycleError::Decode(_))
    ));
    server.join();
    let server = test_support::server_raw(vec![(409, String::new())]);
    assert_eq!(
        server.client().agent_apps_operation_cancel("h", &TaskId::from("id")).await.unwrap_err(),
        AgentAppsLifecycleError::Http { status: 409, body: json!("") }
    );
    server.join();
}

#[tokio::test]
async fn cc_apps_lifecycle_sdk_roundtrip_native_cli() {
    use vw_api_app_operations::NativeCliVersionMode;
    use vw_api_types::agent_apps::AppId;

    let server = test_support::server(vec![
        (
            200,
            json!({
                "entry": {"id":"grokbuild","name":"Grok Build","cliCommand":"grok","runtimeKinds":["native_cli","acp_adapter"]},
                "installations":[], "managedInstallation":null, "environment":{"kind":"macos"},
                "versionMode":"selectable", "canInstall":true, "canUpdate":false, "manualGuidance":[]
            }),
        ),
        (200, json!(["1.2.3"])),
        (422, json!({"code":"unsupported"})),
        (200, json!({"unexpected":true})),
        (200, json!({"installations":[],"managedInstallation":null,"canInstall":true})),
        (200, json!(["2.3.4"])),
    ]);
    let host = "host /";
    let token = "fixture-native-cli-grant";
    let client = server.client();
    let status = client.native_cli_status(host, AppId::GrokBuild).await.unwrap();
    assert_eq!(status.entry.id, AppId::GrokBuild);
    assert_eq!(status.version_mode, NativeCliVersionMode::Selectable);
    assert!(status.can_install);
    assert_eq!(
        client.native_cli_releases_authorized(host, AppId::MiMoCode, token).await.unwrap(),
        ["1.2.3"]
    );
    assert_eq!(
        client.native_cli_releases(host, AppId::Aionrs).await.unwrap_err(),
        AgentAppsLifecycleError::Http { status: 422, body: json!({"code":"unsupported"}) }
    );
    assert!(matches!(
        client.native_cli_status_authorized(host, AppId::GlmAgent, token).await,
        Err(AgentAppsLifecycleError::Decode(_))
    ));
    assert!(client.open_code_cli_status(host).await.unwrap().can_install);
    assert_eq!(client.open_code_cli_releases(host).await.unwrap(), ["2.3.4"]);
    for (path, expected_token) in [
        ("native-cli/grokbuild", None),
        ("native-cli/mimo-code/releases", Some(token)),
        ("native-cli/aionrs/releases", None),
        ("native-cli/glm-agent", Some(token)),
        ("opencode-cli", None),
        ("opencode-cli/releases", None),
    ] {
        let request = server.take_request();
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, format!("/v1/agent-apps/{path}?targetHostId=host+%2F"));
        assert_eq!(request.header("x-agent-apps-token"), expected_token);
    }
    let client = client.clone();
    server.join();
    assert!(matches!(
        client.native_cli_status(host, AppId::GrokBuild).await,
        Err(AgentAppsLifecycleError::Transport(_))
    ));
}

#[tokio::test]
async fn register_native_cli_sends_put_and_decodes_status() {
    use vw_api_app_operations::{NativeCliRegistrationRequest, NativeCliVersionMode};
    use vw_api_types::agent_apps::{AppId, AppInstallationId};

    let server = test_support::server(vec![
        (
            200,
            json!({
                "entry": {"id":"agy","name":"Antigravity","cliCommand":"agy","runtimeKinds":["native_cli"]},
                "installations":[],
                "managedInstallation":"inst-agy-1",
                "registeredPath":"/Users/demo/.local/bin/agy",
                "registeredInstallation":"inst-agy-1",
                "environment":{"kind":"macos"},
                "versionMode":"in_place",
                "canInstall":false,
                "canUpdate":true,
                "manualGuidance":[]
            }),
        ),
        (
            200,
            json!({
                "entry": {"id":"mimo-code","name":"MiMo Code","cliCommand":"mimo","runtimeKinds":["native_cli"]},
                "installations":[],
                "managedInstallation":null,
                "environment":{"kind":"macos"},
                "versionMode":"in_place",
                "canInstall":true,
                "canUpdate":false,
                "manualGuidance":[]
            }),
        ),
        (422, json!({"code":"invalid_path"})),
    ]);
    let host = "host /";
    let token = "fixture-native-cli-grant";
    let client = server.client();

    let set_request =
        NativeCliRegistrationRequest { path: Some("/Users/demo/.local/bin/agy".into()) };
    let status = client.register_native_cli(host, AppId::Agy, &set_request).await.unwrap();
    assert_eq!(status.entry.id, AppId::Agy);
    assert_eq!(status.version_mode, NativeCliVersionMode::InPlace);
    assert_eq!(status.registered_path.as_deref(), Some("/Users/demo/.local/bin/agy"));
    assert_eq!(status.registered_installation, Some(AppInstallationId("inst-agy-1".into())));

    let reset_request = NativeCliRegistrationRequest { path: None };
    let reset_status = client
        .register_native_cli_authorized(host, AppId::MiMoCode, &reset_request, token)
        .await
        .unwrap();
    assert_eq!(reset_status.entry.id, AppId::MiMoCode);
    assert_eq!(reset_status.registered_path, None);
    assert_eq!(reset_status.registered_installation, None);

    let invalid = NativeCliRegistrationRequest { path: Some("/bin/sh".into()) };
    assert_eq!(
        client.register_native_cli(host, AppId::Agy, &invalid).await.unwrap_err(),
        AgentAppsLifecycleError::Http { status: 422, body: json!({"code":"invalid_path"}) }
    );

    for (path, expected_body, expected_token) in [
        ("native-cli/agy/registration", json!({"path":"/Users/demo/.local/bin/agy"}), None),
        ("native-cli/mimo-code/registration", json!({"path":null}), Some(token)),
        ("native-cli/agy/registration", json!({"path":"/bin/sh"}), None),
    ] {
        let recorded = server.take_request();
        assert_eq!(recorded.method, "PUT");
        assert_eq!(recorded.path, format!("/v1/agent-apps/{path}?targetHostId=host+%2F"));
        assert_eq!(recorded.body, expected_body);
        assert_eq!(recorded.header("x-agent-apps-token"), expected_token);
    }
    server.join();
}
