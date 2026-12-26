use axum::Router;
use super::profile_acceptance_host::ProfileAcceptanceHost;
use crate::session_host::PreparedTurnFork;
use serde_json::json;

pub async fn acp_model_source_ui_http_persists_and_rejects_without_local_fallback<H: ProfileAcceptanceHost>(router: Router) {
    use vw_api_acp_model::acp_model_source::AcpModelSourceRejectionReason as Reason;

    let _env = H::env_lock().lock().await;
    let upstream = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    upstream.set_nonblocking(true).unwrap();
    let upstream_url = format!("http://{}/v1", upstream.local_addr().unwrap());
    let _fixture = H::recovery(&upstream_url, Some("fixture-key")).await;
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_string_lossy().into_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let http = reqwest::Client::builder().no_proxy()
        .timeout(std::time::Duration::from_secs(10)).build().unwrap();
    let session: serde_json::Value = http
        .post(format!("http://{address}/session"))
        .query(&[("directory", &directory)])
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = session["id"].as_str().unwrap();
    let url = format!("http://{address}/session/{id}/acp-model-source");
    let selected = http
        .put(&url)
        .query(&[("directory", &directory)])
        .json(&json!({"agent":"qoder","selection":{"source":"cli_local"}}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<vw_api_acp_model::acp_session::AcpSessionOptions>()
        .await
        .unwrap();
    assert_eq!(selected.acp_model_source, vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal);
    assert!(!selected.connected, "selection does not start a CLI");
    let rejected = http.put(&url).query(&[("directory", &directory)])
        .json(&json!({"agent":"qoder","selection":{"source":"session_model","model":"model-recovery/original"}}))
        .send().await.unwrap();
    assert_eq!(rejected.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(
        rejected.json::<serde_json::Value>().await.unwrap()["error"],
        Reason::UnsupportedCli.message()
    );
    let saved = http
        .get(format!("http://{address}/session/{id}/acp-options"))
        .query(&[("directory", &directory)])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<vw_api_acp_model::acp_session::AcpSessionOptions>()
        .await
        .unwrap();
    assert_eq!(saved.selected_model, selected.selected_model);
    assert_eq!(saved.acp_model_source, selected.acp_model_source);
    agent_config::runtime::update(json!({"providers":{"model-recovery":{"models":{"original":{
        "status":"active", "tool_call":true, "temperature":true
    }}}}}))
    .await
    .unwrap();
    H::invalidate_cache().await;
    let managed_response = http.put(&url).query(&[("directory", &directory)])
        .json(&json!({"agent":"claude","selection":{"source":"session_model","model":"model-recovery/original"}}))
        .send().await.unwrap();
    let status = managed_response.status();
    let body = managed_response.text().await.unwrap();
    assert!(status.is_success(), "{status}: {body}");
    let managed: vw_api_acp_model::acp_session::AcpSessionOptions =
        serde_json::from_str(&body).unwrap();
    assert_eq!(
        managed.acp_model_source,
        vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
    );
    assert_eq!(
        managed.selected_model.as_ref().unwrap().model.as_deref(),
        Some("model-recovery/original")
    );
    let disabled = http.put(&url).query(&[("directory", &directory)])
        .json(&json!({"agent":"claude","selection":{"source":"session_model","model":"model-recovery/disabled"}}))
        .send().await.unwrap();
    assert_eq!(disabled.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(
        disabled.json::<serde_json::Value>().await.unwrap()["error"],
        Reason::ModelUnavailable.message()
    );
    let preview_url = format!("http://{address}/acp-model-source/claude");
    let preview = http.post(&preview_url).query(&[("directory", &directory)])
        .json(&json!({"source":"session_model","model":"model-recovery/disabled"}))
        .send().await.unwrap();
    assert_eq!(preview.status(), reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(
        preview.json::<serde_json::Value>().await.unwrap()["error"],
        Reason::ModelUnavailable.message()
    );
    let preview = http.post(&preview_url).query(&[("directory", &directory)])
        .json(&json!({"source":"cli_local"}))
        .send().await.unwrap().error_for_status().unwrap()
        .json::<vw_api_acp_model::acp_session::AcpSessionOptions>().await.unwrap();
    assert_eq!(preview.acp_model_source, vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal);
    assert!(!preview.connected);

    agent_config::runtime::update(json!({"providers":{"acp-bound-fixture":{
        "api":upstream_url, "adapter":"openai-compatible",
        "models":{"text-only":{"status":"active","tool_call":false}}
    }}})).await.unwrap();
    H::invalidate_cache().await;
    let connection = http.post(format!("http://{address}/provider/connections"))
        .query(&[("directory", &directory)])
        .json(&json!({"provider_id":"acp-bound-fixture","method_id":"api-key",
            "input":{"key":"fixture-bound-key"}}))
        .send().await.unwrap().error_for_status().unwrap()
        .json::<serde_json::Value>().await.unwrap();
    let connection_id = connection["connection"]["connection_id"].as_str().unwrap();
    http.post(format!("http://{address}/provider/connections/{connection_id}/select"))
        .query(&[("directory", &directory)])
        .send().await.unwrap().error_for_status().unwrap();
    let bound = "acp-bound-fixture/text-only";
    let selection = json!({"source":"session_model","model":bound});
    for response in [
        http.post(&preview_url).query(&[("directory", &directory)])
            .json(&selection).send().await.unwrap(),
        http.put(&url).query(&[("directory", &directory)])
            .json(&json!({"agent":"claude","selection":selection})).send().await.unwrap(),
    ] {
        assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
        assert_eq!(
            response.json::<serde_json::Value>().await.unwrap()["error"],
            Reason::UnsupportedModelCapability.message()
        );
    }
    let rejected_turn = http.post(format!("http://{address}/chat/stream"))
        .query(&[("directory", &directory)])
        .json(&json!({
            "agent":"acp-claude", "model":bound, "acp_model_source":"session_model",
            "messages":[{"role":"user","content":"This model must be rejected before launch."}],
        }))
        .send().await.unwrap().text().await.unwrap();
    assert!(rejected_turn.contains(Reason::UnsupportedModelCapability.message()), "{rejected_turn}");
    let recovered = http
        .get(format!("http://{address}/session/{id}/acp-options"))
        .query(&[("directory", &directory)])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<vw_api_acp_model::acp_session::AcpSessionOptions>()
        .await
        .unwrap();
    assert_eq!(recovered.selected_model, managed.selected_model);
    assert_eq!(upstream.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    let source_id = id.to_owned();
    let forked = agent_project::instance::provide(workspace.path(), None, move || {
        Box::pin(async move {
            H::persist_turn(
                &source_id,
                "retained",
                "answer",
                "acp-codex",
                None,
            )
            .await
            .unwrap();
            let (_, boundary) = H::persist_turn(
                &source_id,
                "boundary",
                "answer",
                "acp-codex",
                None,
            )
            .await
            .unwrap();
            let source = H::get(&source_id).await.unwrap();
            let definition = H::agent("acp-codex").await.unwrap();
            H::save_binding(
                &source.project_id,
                &source_id,
                &session_engine::agent_binding::AgentBinding::from_definition(
                    "acp-codex".into(),
                    &definition,
                ),
            )
            .await
            .unwrap();
            H::prepare_fork(&source_id, &boundary)
                .await
                .unwrap()
                .persist()
                .await
                .unwrap()
        })
    })
    .await
    .unwrap();
    let response = http
        .put(format!("http://{address}/session/{}/acp-model-source", forked.id))
        .query(&[("directory", &directory)])
        .json(&json!({"agent":"claude","selection":{"source":"cli_local"}}))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert!(status.is_success(), "fork ACP source: {status}: {body}");
    let restored = http
        .get(format!("http://{address}/session/{}/acp-options", forked.id))
        .query(&[("directory", &directory)])
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<vw_api_acp_model::acp_session::AcpSessionOptions>()
        .await
        .unwrap();
    assert_eq!(restored.acp_model_source, vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal);
    assert_eq!(
        H::load_binding(&forked.project_id, &forked.id)
            .await
            .unwrap()
            .unwrap()
            .agent,
        "acp-claude"
    );
    server.abort();
    let _ = server.await;
}

pub async fn acp_public_permission_options_reject_direct_put_and_chat_over_http<H: ProfileAcceptanceHost>(router: Router) {
    let _env = H::env_lock().lock().await;
    let _fixture = H::recovery(
        "https://example.test/v1",
        Some("fixture-key"),
    )
    .await;
    let workspace = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::new();
    let dir = [("directory", workspace.path().to_str().unwrap())];
    let session: serde_json::Value = http
        .post(format!("http://{address}/session"))
        .query(&dir)
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = session["id"].as_str().unwrap();
    for selection in [
        json!({"kind":{"kind":"mode"}, "value":"bypassPermissions"}),
        json!({"kind":{"kind":"config","id":"edit_approval_policy"}, "value":"never"}),
    ] {
        let response = http
            .put(format!("http://{address}/session/{id}/acp-options"))
            .query(&dir)
            .json(&selection)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
        assert!(response.text().await.unwrap().contains("full_access"));
    }
    for (options, expected) in [
        (json!({"acp_session_mode":"bypassPermissions"}), "acp_session_mode"),
        (json!({"acp_session_config":{"edit_approval_policy":"never"}}), "acp_session_config"),
        (json!({"acp_session_config":{"custom-control":"bypass"}}), "acp_session_config"),
    ] {
        let response = http
            .post(format!("http://{address}/chat/stream"))
            .query(&dir)
            .json(&json!({
                "session_id": id, "messages":[],
                "reasoning_effort":"high", "options":options
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
        assert!(response.text().await.unwrap().contains(expected));
    }
    server.abort();
}

pub async fn native_http<H: ProfileAcceptanceHost>(router: Router) {
    use vw_api_acp_model::native_options::{AcpNativeError as E, AcpNativeResponse as R};
    let _env = H::env_lock().lock().await;
    let _fixture = H::recovery("https://example.test/v1", Some("fixture-key")).await;
    let workspace = tempfile::tempdir().unwrap();
    let directory = workspace.path().to_str().unwrap();
    let peer = workspace.path().join("peer.py");
    let log = workspace.path().join("methods");
    std::fs::write(&peer, r#"
import json, sys
model = dict(id="engine", name="Engine", type="select", category="model", currentValue="a",
             options=[dict(value=v, name=v) for v in ("a","b")])
for line in sys.stdin:
    r = json.loads(line)
    if "id" not in r or "method" not in r: continue
    m = r["method"]
    with open(sys.argv[1],"a") as log: print(m, file=log)
    result = {}
    if m == "initialize": result = dict(protocolVersion=1, agentCapabilities={}, authMethods=[])
    elif m == "session/new":
        result = dict(sessionId="native14", configOptions=[model],
                      modes=dict(currentModeId="default",availableModes=[dict(id="default",name="Default")]))
    elif m == "session/set_config_option":
        assert r["params"]["configId"] == "engine"
        model["currentValue"] = r["params"]["value"]
        result = dict(configOptions=[model])
    elif m == "session/prompt":
        with open(sys.argv[1],"a") as log: print("model:"+model["currentValue"], file=log)
        print(json.dumps(dict(jsonrpc="2.0",method="session/update",params=dict(sessionId="native14",
            update=dict(sessionUpdate="agent_message_chunk",content=dict(type="text",text="fixture-answer"))))),flush=True)
        result = dict(stopReason="end_turn")
    print(json.dumps(dict(jsonrpc="2.0",id=r["id"],result=result)),flush=True)
"#).unwrap();
    agent_config::runtime::update(json!({
        "acp":{"claude":{"command":"python3","args":[peer,log],"env":{}}},
        "agents":{"acp-claude":{"enabled":true}}
    }))
    .await
    .unwrap();
    H::invalidate_cache().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .unwrap();
    let session = http
        .post(format!("{base}/session"))
        .query(&[("directory", directory)])
        .json(&json!({"title":"native options"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<session_info::Info>()
        .await
        .unwrap();
    let url = format!("{base}/acp-native-draft?form=window-1");
    let draft = json!({"project_id":session.project_id,"agent":"acp-claude"});
    let query = json!({"query":draft});
    assert_eq!(
        http.post(format!("{base}/other/acp-native-draft?form=window-1"))
            .json(&query)
            .send()
            .await
            .unwrap()
            .json::<R>()
            .await
            .unwrap(),
        R::Failed(E::MissingDirectory)
    );
    assert_eq!(
        http.get(format!("{base}/other/session/{}/acp-options?native=true", session.id))
            .send()
            .await
            .unwrap()
            .json::<R>()
            .await
            .unwrap(),
        R::Failed(E::MissingDirectory)
    );
    for body in [
        json!({"query":{"project_id":"missing-project","agent":"acp-claude"}}),
        json!({"query":{"project_id":session.project_id,"agent":"unknown-profile"}}),
    ] {
        assert!(matches!(
            http.post(&url).json(&body).send().await.unwrap().json::<R>().await.unwrap(),
            R::Failed(E::MissingDirectory | E::BackendMismatch)
        ));
    }
    for body in [
        json!({"query":{"project_id":session.project_id,"agent":"acp-claude","command":"private"}}),
        json!({"preview":{"draft":draft,"acp_native_selection":{"backend":"claude",
            "values":[{"address":{"config":"sandbox"},"value":"off"}]}}}),
    ] {
        let reply = http.post(&url).json(&body).send().await.unwrap();
        assert!(reply.status().is_client_error());
        assert!(!reply.text().await.unwrap().contains("private"));
    }
    assert!(
        http.post(&url)
            .header("x-directory", directory)
            .json(&query)
            .send()
            .await
            .unwrap()
            .status()
            .is_client_error()
    );
    let wrong = json!({"backend":"qoder","values":[{"address":"model","value":"b"}]});
    let preview = json!({"preview":{"draft":draft,"acp_native_selection":wrong}});
    assert_eq!(
        http.post(&url).json(&preview).send().await.unwrap().json::<R>().await.unwrap(),
        R::Failed(E::BackendMismatch)
    );
    let selection = |value: &str| json!({"backend":"claude","values":[{"address":{"config":"engine"},"value":value}]});
    let private = json!({"preview":{"draft":draft,"acp_native_selection":{
        "backend":"claude","values":[{"address":{"config":"edit_approval_policy"},"value":"never"}]
    }}});
    assert_eq!(
        http.post(&url).json(&private).send().await.unwrap().json::<R>().await.unwrap(),
        R::Failed(E::ReadOnly)
    );
    // Unreviewed project commands must not launch for either draft operation.
    for body in [query, json!({"preview":{"draft":draft,"acp_native_selection":selection("b")}})] {
        assert_eq!(
            http.post(&url).json(&body).send().await.unwrap().json::<R>().await.unwrap(),
            R::Failed(E::ConnectionRequired)
        );
    }
    let options = format!("{base}/session/{}/acp-options?native=true", session.id);
    assert_eq!(
        http.get(&options).send().await.unwrap().json::<R>().await.unwrap(),
        R::Failed(E::ConnectionRequired)
    );
    let guard = session_engine::message::lock_stream_prompt(
        &H::current_tenant_scope(),
        &session.project_id,
        &session.id,
    )
    .await;
    assert_eq!(
        http.put(&options).json("clear").send().await.unwrap().json::<R>().await.unwrap(),
        R::Failed(E::Busy)
    );
    drop(guard);
    let rejected = http.post(format!("{base}/chat/stream")).query(&[("directory",directory)])
        .json(&json!({"session_id":session.id,"agent":"acp-claude","acp_model_source":"cli_local",
            "options":{"acp_native_selection":wrong},"messages":[{"role":"user","content":"reject"}]}))
        .send().await.unwrap();
    assert!(
        rejected.status().is_client_error()
            || rejected.text().await.unwrap().contains("chat.error")
    );
    let other = tempfile::tempdir().unwrap();
    assert_eq!(
        http.get(&options)
            .query(&[("directory", other.path().to_str().unwrap())])
            .send()
            .await
            .unwrap()
            .json::<R>()
            .await
            .unwrap(),
        R::Failed(E::MissingDirectory)
    );
    assert!(!log.exists());
    let config = H::config().await.unwrap();
    assert_eq!(config.acp["claude"].args[0], peer.to_str().unwrap());
    let result = http
        .post(format!("{base}/chat/stream"))
        .query(&[("directory", directory)])
        .json(&json!({"session_id":session.id,"agent":"acp-claude","acp_model_source":"cli_local",
            "options":{"cwd":directory,"full_access":false,"acp_native_selection":selection("b")},
            "messages":[{"role":"user","content":"fixture"}]}))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(result.contains("fixture-answer") && result.contains("chat.done"), "{result}");
    let current = |response: R| {
        let R::Catalog(catalog) = response else { panic!("expected live catalog") };
        catalog
            .options
            .into_iter()
            .find(|o| o.category.as_deref() == Some("model"))
            .unwrap()
            .current
    };
    use vw_api_acp_model::native_options::AcpNativeValue::Select;
    assert_eq!(
        current(http.get(&options).send().await.unwrap().json().await.unwrap()),
        Some(Select("b".into()))
    );
    let change = |value: &str| {
        http.put(&options).json(&json!({"set":{"acp_native_selection":selection(value)}}))
    };
    assert_eq!(
        change("unavailable").send().await.unwrap().json::<R>().await.unwrap(),
        R::Failed(E::InvalidChoice)
    );
    assert_eq!(
        current(change("a").send().await.unwrap().json().await.unwrap()),
        Some(Select("a".into()))
    );
    assert_eq!(
        current(http.get(&options).send().await.unwrap().json().await.unwrap()),
        Some(Select("a".into()))
    );
    // An omitted patch on the next message must inherit the confirmed idle edit.
    let next = http.post(format!("{base}/chat/stream"))
        .query(&[("directory", directory)])
        .json(&json!({"session_id":session.id,"agent":"acp-claude","acp_model_source":"cli_local",
            "options":{"cwd":directory,"full_access":false},
            "messages":[{"role":"user","content":"continue"}]}))
        .send().await.unwrap().error_for_status().unwrap().text().await.unwrap();
    assert!(next.contains("fixture-answer") && next.contains("chat.done"));
    let mut forced = H::load_binding(&session.project_id, &session.id).await.unwrap().unwrap();
    forced.force_model_selection = true;
    H::save_binding(&session.project_id, &session.id, &forced).await.unwrap();
    assert_eq!(
        change("b").send().await.unwrap().json::<R>().await.unwrap(),
        R::Failed(E::SourceMismatch)
    );
    forced.force_model_selection = false;
    H::save_binding(&session.project_id, &session.id, &forced).await.unwrap();
    let locked = http
        .put(format!("{base}/session/{}/acp-model-source", session.id))
        .json(&json!({"agent":"qoder","selection":{"source":"cli_local"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(locked.status(), reqwest::StatusCode::BAD_REQUEST);
    let calls = std::fs::read_to_string(log).unwrap();
    assert_eq!(calls.lines().filter(|m| *m == "session/new").count(), 1);
    assert_eq!(calls.lines().filter(|m| *m == "session/prompt").count(), 2);
    assert_eq!(calls.lines().filter_map(|m| m.strip_prefix("model:")).collect::<Vec<_>>(), ["b", "a"]);
    assert_eq!(calls.lines().filter(|m| *m == "session/set_config_option").count(), 2);
    server.abort();
}
