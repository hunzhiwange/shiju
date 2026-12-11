use super::*;
use axum::{
    Router,
    body::Bytes,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

struct EnvGuard(Option<std::ffi::OsString>, Option<std::ffi::OsString>);
impl Drop for EnvGuard {
    fn drop(&mut self) {
        unsafe {
            agent_env::remove("SHIJU_RELAY_CHAT_TEST_KEY");
            match self.1.take() {
                Some(v) => {
                    agent_env::set("SHIJU_RELAY_CHAT_TEST_KEY", v.to_string_lossy().to_string());
                    std::env::set_var("SHIJU_RELAY_CHAT_TEST_KEY", v);
                }
                None => std::env::remove_var("SHIJU_RELAY_CHAT_TEST_KEY"),
            }
            match self.0.take() {
                Some(v) => std::env::set_var("VIBEWINDOW_CONFIG_DIR", v),
                None => std::env::remove_var("VIBEWINDOW_CONFIG_DIR"),
            }
        }
    }
}

#[tokio::test]
async fn acp_model_source_relay_chat_roundtrip_stream_tools_and_account_isolation() {
    let _lock = super::global_async_env_lock().lock().await;
    let dir = tempfile::tempdir().unwrap();
    let _env = EnvGuard(
        std::env::var_os("VIBEWINDOW_CONFIG_DIR"),
        std::env::var_os("SHIJU_RELAY_CHAT_TEST_KEY"),
    );
    unsafe {
        std::env::set_var("VIBEWINDOW_CONFIG_DIR", dir.path().join("config"));
        std::env::set_var("SHIJU_RELAY_CHAT_TEST_KEY", "bound-secret");
        agent_env::set("SHIJU_RELAY_CHAT_TEST_KEY", "bound-secret");
    }
    let received = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let captured = received.clone();
    let wire = concat!(
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"one\",\"arguments\":\"{\"}},{\"index\":1,\"id\":\"b\",\"function\":{\"name\":\"two\",\"arguments\":\"{}\"}}]}}]}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":3,\"total_tokens\":10}}\n\ndata: [DONE]\n\n"
    );
    let router = Router::new().route("/custom/v9/chat/completions", post(move |headers: HeaderMap, body: Bytes| {
        let captured = captured.clone();
        async move {
            let value: Value = serde_json::from_slice(&body).unwrap();
            captured.lock().push((headers, value.clone()));
            if value["fixture_error"] == true {
                return axum::response::Response::builder().status(500).body(axum::body::Body::from("upstream-private-error")).unwrap();
            }
            if let Some(status) = value["fixture_status"].as_u64() {
                return axum::response::Response::builder()
                    .status(u16::try_from(status).unwrap())
                    .header("x-upstream-secret", "private-header")
                    .header("location", "https://example.invalid/private")
                    .body(axum::body::Body::from("upstream-private-error"))
                    .unwrap();
            }
            if value["stream"] == true {
                if value["fixture_slow"] == true {
                    tokio::time::pause();
                    tokio::time::advance(Duration::from_secs(121)).await;
                    tokio::time::resume();
                }
                let chunks = futures_util::stream::iter(wire.as_bytes().chunks(11).map(|c| Ok::<_, std::io::Error>(Bytes::copy_from_slice(c))).collect::<Vec<_>>());
                axum::response::Response::builder().header("content-type", "text/event-stream").body(axum::body::Body::from_stream(chunks)).unwrap()
            } else {
                axum::response::Response::builder().header("content-type", "application/json").body(axum::body::Body::from(r#"{"choices":[{"message":{"role":"assistant","tool_calls":[{"id":"a","type":"function","function":{"name":"one","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"total_tokens":10}}"#)).unwrap()
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let stop = CancellationToken::new();
    let stopping = stop.clone();
    let upstream = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(stopping.cancelled_owned())
            .await
            .unwrap();
    });
    let tenant = vw_api_transport::TenantScope::new("chat", "one").unwrap();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let (project, _) = agent_project::from_directory(&tenant, &root).await.unwrap();
    agent_config::runtime::update_project_for_tenant(&tenant, &root, json!({"providers":{"relay-chat":{"api":format!("http://{address}/custom/v9/chat/completions"),"env":["SHIJU_RELAY_CHAT_TEST_KEY"],"models":{"selected":{"id":"wire-model","status":"active","headers":{"x-provider":"trusted"},"tool_call":true}}}}})).await.unwrap();
    let context = agent_project::instance::Context {
        directory: root.to_string_lossy().into(),
        worktree: project.worktree.clone(),
        project: project.clone(),
    };
    let id = RelayIdentity {
        tenant: tenant.clone(),
        project: project.id,
        session: "one".into(),
        provider: "relay-chat".into(),
        model: "selected".into(),
        generation: 1,
    };
    let binding = RelayBinding::new(id, Duration::from_secs(600)).unwrap();
    let server = RelayServer::start(
        binding.clone(),
        Arc::new(ProviderRelayBackend::new().unwrap()),
        context.clone(),
    )
    .await
    .unwrap();
    let url = format!("http://{}/v1/chat/completions", server.address());
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut body = json!({"model":"selected","messages":[{"role":"assistant","content":null,"tool_calls":[{"id":"a","type":"function","function":{"name":"one","arguments":"{}"}}]},{"role":"tool","tool_call_id":"a","content":"result"}],"tools":[{"type":"function","function":{"name":"one","parameters":{"type":"object"}}}],"parallel_tool_calls":true});
    let response = client
        .post(&url)
        .bearer_auth(binding.bearer_token())
        .header("x-provider", "evil")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let result: Value = response.json().await.unwrap();
    assert_eq!(result["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(result["usage"]["total_tokens"], 10);
    body["stream"] = true.into();
    let response =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.text().await.unwrap(), wire);
    {
        let calls = received.lock();
        assert_eq!(calls.len(), 2);
        for (headers, value) in calls.iter() {
            assert_eq!(headers["authorization"], "Bearer bound-secret");
            assert_eq!(headers["x-provider"], "trusted");
            assert_eq!(value["model"], "wire-model");
            assert_eq!(value["messages"], body["messages"]);
            assert_eq!(value["tools"], body["tools"]);
            assert_eq!(value["parallel_tool_calls"], true);
        }
    }
    body["model"] = "auxiliary-model".into();
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(received.lock().len(), 2);
    body["model"] = "selected".into();
    // Auxiliary calls may retain vendor semantics but cannot change account or capabilities.
    for (field, value, expected) in [
        ("tools", json!([{"type":"web_search"}]), 422),
        ("audio", json!({"voice":"alloy"}), 422),
        ("base_url", json!("http://127.0.0.1:1"), 400),
        ("max_tokens", json!(u64::MAX), 422),
    ] {
        let mut bad = body.clone();
        bad[field] = value;
        assert_eq!(
            client
                .post(&url)
                .bearer_auth(binding.bearer_token())
                .json(&bad)
                .send()
                .await
                .unwrap()
                .status()
                .as_u16(),
            expected
        );
    }
    agent_config::runtime::update_project_for_tenant(&tenant, &root, json!({"providers":{"relay-chat":{"models":{"selected":{"status":"active","tool_call":false}}}}})).await.unwrap();
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    agent_config::runtime::update_project_for_tenant(&tenant, &root, json!({"providers":{"relay-chat":{"models":{"selected":{"status":"active","tool_call":true}}}}})).await.unwrap();
    unsafe {
        std::env::remove_var("SHIJU_RELAY_CHAT_TEST_KEY");
        agent_env::remove("SHIJU_RELAY_CHAT_TEST_KEY");
    }
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(binding.bearer_token())
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(received.lock().len(), 2);
    unsafe {
        std::env::set_var("SHIJU_RELAY_CHAT_TEST_KEY", "bound-secret");
        agent_env::set("SHIJU_RELAY_CHAT_TEST_KEY", "bound-secret");
    }
    // A real subprocess crosses both HTTP boundaries; this is a transport probe, not a CLI support claim.
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new("python3").arg("-c").arg("import sys,json,urllib.request; v=json.load(sys.stdin); r=urllib.request.urlopen(urllib.request.Request(v['url'], data=json.dumps(v['body']).encode(), headers={'Authorization':'Bearer '+v['token'],'Content-Type':'application/json'})); print(json.load(r)['usage']['total_tokens'])")
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    body.as_object_mut().unwrap().remove("stream");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            serde_json::to_string(&json!({"url":url,"token":binding.bearer_token(),"body":body}))
                .unwrap()
                .as_bytes(),
        )
        .await
        .unwrap();
    let output = child.wait_with_output().await.unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "10");
    assert_eq!(received.lock().len(), 3);
    body["fixture_error"] = true.into();
    let failed =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(failed.status(), 502);
    assert!(!failed.text().await.unwrap().contains("upstream-private-error"));
    assert_eq!(received.lock().len(), 4, "relay must not retry or duplicate usage");

    body.as_object_mut().unwrap().remove("fixture_error");
    for (index, (upstream_status, expected)) in
        [(403, 403), (401, 401), (400, 400), (429, 429), (307, 502), (503, 502)]
            .into_iter()
            .enumerate()
    {
        body["fixture_status"] = json!(upstream_status);
        let failed =
            client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
        assert_eq!(failed.status().as_u16(), expected, "upstream status {upstream_status}");
        assert!(failed.headers().get("x-upstream-secret").is_none());
        assert!(failed.headers().get("location").is_none());
        assert!(failed.text().await.unwrap().is_empty());
        assert_eq!(received.lock().len(), 5 + index, "relay must not retry upstream errors");
    }

    #[cfg(unix)]
    verify_unix_relay(binding.identity().clone(), context.clone(), "vtcode").await;
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    verify_unix_relay(binding.identity().clone(), context, "auggie").await;
    // Advance the clock only after all real-time bindings have been created.
    // Slow prefill must survive both the relay and the upstream client's old deadline.
    body.as_object_mut().unwrap().remove("fixture_status");
    body["stream"] = true.into();
    body["fixture_slow"] = true.into();
    let started = tokio::time::Instant::now();
    let response =
        client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), wire);
    assert!(started.elapsed() >= Duration::from_secs(121));
    server.shutdown().await.unwrap();
    stop.cancel();
    upstream.await.unwrap();
}


#[cfg(unix)]
async fn verify_unix_relay(
    mut identity: RelayIdentity,
    context: agent_project::instance::Context,
    agent: &str,
) {
    use std::os::unix::fs::PermissionsExt;

    identity.session = format!("unix:{agent}");
    let binding = RelayBinding::new(identity, Duration::from_secs(60)).unwrap();
    // Only the external endpoint is a fixture. The model handler and its
    // provider transport are the same ones used by the TCP test above.
    let routes = Router::new().route(
        "/shiju-vtcode-mcp/selected",
        post(|headers: HeaderMap| async move {
            if headers.get("authorization").and_then(|value| value.to_str().ok()) == Some("Bearer fixture-mcp") {
                StatusCode::NO_CONTENT
            } else {
                StatusCode::UNAUTHORIZED
            }
        }),
    );
    let backend = Arc::new(ProviderRelayBackend::new().unwrap());
    let relay = match agent {
        #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
        "auggie" => RelayServer::start_auggie_unix(binding.clone(), backend, context, routes),
        "vtcode" => RelayServer::start_vtcode_unix(binding.clone(), backend, context, routes).await,
        _ => unreachable!(),
    }.unwrap();
    let socket = relay.unix_socket().unwrap().to_path_buf();
    let directory = socket.parent().unwrap().to_path_buf();
    assert_eq!(socket.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(directory.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(relay.address().to_string(), "127.0.0.1:1");
    let client = reqwest::Client::builder().unix_socket(socket.as_path()).no_proxy()
        .timeout(Duration::from_secs(10)).build().unwrap();
    let origin = format!("http://{}", relay.address());
    let url = format!("{origin}/v1/chat/completions");
    let body = json!({"model":"selected","messages":[{"role":"user","content":"fixture"}]});
    let wrong = client.post(&url).bearer_auth("fixture-mcp").json(&body).send().await.unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    let response = client.post(&url).bearer_auth(binding.bearer_token()).json(&body).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.json::<Value>().await.unwrap()["usage"]["total_tokens"], 10);
    let mcp = format!("{origin}/shiju-vtcode-mcp/selected");
    let wrong = client.post(&mcp).bearer_auth(binding.bearer_token()).send().await.unwrap();
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
    let response = client.post(&mcp).bearer_auth("fixture-mcp").send().await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    drop(client);
    relay.shutdown().await.unwrap();
    assert!(!socket.exists());
    assert!(!directory.exists());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn sigit_linux_mcp_routes_are_unix_only_and_removed_on_revocation() {
    use std::os::unix::fs::PermissionsExt;

    let _lock = super::global_async_env_lock().lock().await;
    let workspace = tempfile::tempdir().unwrap();
    let tenant = vw_api_transport::TenantScope::default();
    let (project, worktree) = agent_project::from_directory(&tenant, workspace.path()).await.unwrap();
    let binding = RelayBinding::new(RelayIdentity {
        tenant,
        project: project.id.clone(),
        session: "fixture:sigit".into(),
        provider: "fixture".into(),
        model: "fixture".into(),
        generation: 0,
    }, Duration::from_secs(30)).unwrap();
    let context = agent_project::instance::Context {
        directory: workspace.path().to_str().unwrap().into(),
        worktree,
        project,
    };
    let mut relay = RelayServer::start(
        binding.clone(), Arc::new(ProviderRelayBackend::new().unwrap()), context,
    ).await.unwrap();
    let route = "/shiju-vtcode-mcp/selected";
    relay.bind_sigit_mcp_unix(Router::new().route(route, post(|| async { StatusCode::NO_CONTENT })))
        .unwrap();
    assert!(relay.bind_sigit_mcp_unix(Router::new()).is_err());
    let socket = relay.sigit_mcp_unix_socket().unwrap().to_path_buf();
    let directory = socket.parent().unwrap().to_path_buf();
    assert_eq!(socket.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(directory.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    let unix = reqwest::Client::builder().unix_socket(socket.as_path()).no_proxy()
        .timeout(Duration::from_secs(10)).build().unwrap();
    let tcp = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    assert_eq!(unix.post(format!("http://127.0.0.1:1{route}")).send().await.unwrap().status(),
        StatusCode::NO_CONTENT);
    assert_eq!(unix.post("http://127.0.0.1:1/v1/chat/completions").send().await.unwrap().status(),
        StatusCode::NOT_FOUND);
    assert_eq!(tcp.post(format!("http://{}{route}", relay.address())).send().await.unwrap().status(),
        StatusCode::NOT_FOUND);
    binding.revoke();
    relay.shutdown().await.unwrap();
    assert!(!socket.exists());
    assert!(!directory.exists());
}
