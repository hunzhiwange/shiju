use serde_json::json;

const PROVIDER: &str = "opencode-go";
const BASE: &str = "https://opencode.ai/inference/go/openai/v1";

#[test]
fn model_connection_opencode_go_manual_key_ignores_console_base_override() {
    let config = serde_json::from_value(json!({"providers": {
        (PROVIDER): {"api": "https://opencode.ai/inference/openai/v1"}
    }}))
    .unwrap();
    let catalog = serde_json::from_value(json!({
        (PROVIDER): {
            "id": PROVIDER, "name": "OpenCode Go", "api": BASE,
            "npm": "@ai-sdk/openai-compatible", "env": ["OPENCODE_API_KEY"], "models": {}
        }
    }))
    .map(|providers| provider_model_cache::ModelsSnapshot { providers, fetched_at: None })
    .unwrap();
    let target = super::manual_key::target(&config, &catalog, PROVIDER).unwrap();
    assert_eq!(target.url, BASE);
}

#[tokio::test]
async fn model_connection_opencode_go_gateway_routing() {
    use axum::{
        Extension, Json, Router,
        extract::OriginalUri,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_opencode_go},
    };
    use model_types::{ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    const KEY: &str = "fixture-opencode-go-key";
    const ENV_KEY: &str = "fixture-opencode-go-environment-key";
    const CHILD: &str = "SHIJU_OPENCODE_GO_TEST_CHILD";
    const CHAT_PATH: &str = "/inference/go/openai/v1/chat/completions";
    const MESSAGES_PATH: &str = "/inference/go/anthropic/v1/messages";
    const CHAT_MODEL: &str = "deepseek-v4.1-flash";
    const MESSAGES_MODEL: &str = "minimax-m3";

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    &format!("{module}::model_connection_opencode_go_gateway_routing"),
                    "--nocapture",
                ])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("OPENCODE_API_KEY", ENV_KEY)
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let catalog_send = send.clone();
    let generation = move |OriginalUri(uri): OriginalUri,
                           headers: HeaderMap,
                           Json(body): Json<Value>| {
        let send = send.clone();
        async move {
            let limit = body["max_tokens"].as_u64();
            let path = uri.path().to_owned();
            send.send((path.clone(), headers, body)).unwrap();
            if path == CHAT_PATH && limit != Some(11) {
                (
                    [("content-type", "text/event-stream")],
                    concat!(
                        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,",
                        "\"model\":\"deepseek-v4.1-flash\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
                        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,",
                        "\"model\":\"deepseek-v4.1-flash\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                        "data: [DONE]\n\n"
                    ),
                ).into_response()
            } else {
                (StatusCode::TOO_MANY_REQUESTS, "fixture allowance exhausted").into_response()
            }
        }
    };
    let origin = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = origin.local_addr().unwrap();
    let app = Router::new()
        .route(
            "/inference/go/v1/models",
            get(move |headers: HeaderMap| async move {
                catalog_send
                    .send(("/inference/go/v1/models".into(), headers, Value::Null))
                    .unwrap();
                Json(
                    json!({"data":[{"id":CHAT_MODEL},{"id":MESSAGES_MODEL},{"id":"console-only"}]}),
                )
            }),
        )
        .route(CHAT_PATH, post(generation.clone()))
        .route(MESSAGES_PATH, post(generation));
    let _upstream = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(origin, app).await.unwrap()
    }));

    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {(PROVIDER): {
            "api": "https://opencode.ai/inference/openai/v1",
            "models": {"console-only": {"status":"active"}}
        }}}),
    )
    .await
    .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = format!("http://{}", listener.local_addr().unwrap());
    let router = crate::gateway::api::handlers::provider::router().layer(Extension(tenant.clone()));
    let _gateway = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap()
    }));
    let client =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(15)).build().unwrap();
    let methods: Vec<ProviderConnectionMethod> = client
        .get(format!("{gateway}/provider/connection-methods"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        methods
            .iter()
            .any(|method| method.provider_id == PROVIDER && method.method_id == "api-key")
    );
    assert!(
        methods
            .iter()
            .any(|method| method.provider_id == PROVIDER && method.method_id == "environment-key")
    );

    for (method, input, expected_key) in
        [("api-key", json!({"key": KEY}), KEY), ("environment-key", json!({}), ENV_KEY)]
    {
        let saved = client
            .post(format!("{gateway}/provider/connections"))
            .json(&json!({"provider_id": PROVIDER, "method_id": method, "input": input}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!saved.contains(KEY));
        assert!(!saved.contains(ENV_KEY));
        let ProviderConnectResult::Connected { connection } = serde_json::from_str(&saved).unwrap()
        else {
            panic!("expected a saved connection");
        };
        let connection_id = connection.connection_id;
        client
            .post(format!("{gateway}/provider/connections/{connection_id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let scope = tenant.clone();
        with_loopback_opencode_go(address, crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;
                    use model_types::Model;
                    let _ = provider::list().await.unwrap();
                    assert!(provider::get_model_for_connection(PROVIDER, "console-only", &connection_id).await.is_err());
                    let chat = provider::get_model_for_connection(PROVIDER, CHAT_MODEL, &connection_id).await.unwrap();
                    let messages = provider::get_model_for_connection(PROVIDER, MESSAGES_MODEL, &connection_id).await.unwrap();
                    assert_eq!(chat.api.url, BASE);
                    assert_eq!(messages.api.adapter, "anthropic");
                    assert!(chat.limit.output > 11);
                    let transport = ProviderTransport::new().unwrap();
                    let execute = |model: Model, session: &'static str, max_tokens: u64| {
                        let transport = &transport;
                        let tenant = scope.clone();
                        async move {
                            let connection = model.connection().unwrap();
                            let binding = ConnectionRelayIdentity {
                                relay: RelayIdentity {
                                    tenant,
                                    project: agent_project::instance::project().unwrap().id,
                                    session: session.into(),
                                    provider: PROVIDER.into(),
                                    model: model.id.clone(),
                                    generation: 0,
                                },
                                connection_id: connection.id.clone(),
                                revision: connection.revision.clone(),
                            };
                            let credential = super::relay::credential(
                                &binding, agent_project::instance::directory(),
                            ).await.unwrap();
                            let body = json!({"model":model.id,"messages":[{"role":"user","content":"hello"}],"max_tokens":max_tokens,"stream":true});
                            transport.execute_bound(
                                &binding, &model, &credential, "/v1/chat/completions",
                                &serde_json::to_vec(&body).unwrap(), CancellationToken::new(),
                            ).await
                        }
                    };
                    let response = execute(chat.clone(), "ses_go_1:ordinary", 10).await.unwrap();
                    let stream = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
                    assert!(String::from_utf8_lossy(&stream).contains("verified"));
                    for (model, session) in [(chat.clone(), "ses_go_1:ordinary"), (messages, "ses_go_2:ordinary")] {
                        assert_eq!(execute(model, session, 11).await.unwrap_err(), StatusCode::TOO_MANY_REQUESTS);
                    }
                    let above_limit = chat.limit.output + 1;
                    assert_eq!(execute(chat.clone(), "ses_go_1:ordinary", above_limit).await.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
                    let mut console = chat;
                    console.api.url = "https://opencode.ai/inference/openai/v1".into();
                    assert_eq!(execute(console.clone(), "ses_go_1:ordinary", 10).await.unwrap_err(), StatusCode::FORBIDDEN);
                    console.api.url = "https://example.invalid/inference/go/openai/v1".into();
                    assert_eq!(execute(console, "ses_go_1:ordinary", 10).await.unwrap_err(), StatusCode::FORBIDDEN);
                })
            }),
        )).await.unwrap();

        let (path, headers, _) = requests.try_recv().unwrap();
        assert_eq!(path, "/inference/go/v1/models");
        assert!(!headers.contains_key("authorization"));
        let (path, first, chat) = requests.try_recv().unwrap();
        assert_eq!(path, CHAT_PATH);
        assert_eq!(chat["model"], CHAT_MODEL);
        assert_eq!(first["authorization"], format!("Bearer {expected_key}"));
        let (path, second, _) = requests.try_recv().unwrap();
        assert_eq!(path, CHAT_PATH);
        assert!(first["x-opencode-session"].to_str().unwrap().starts_with("ses_"));
        assert_eq!(first["x-opencode-session"], second["x-opencode-session"]);
        let (path, third, messages) = requests.try_recv().unwrap();
        assert_eq!(path, MESSAGES_PATH);
        assert_eq!(third["authorization"], format!("Bearer {expected_key}"));
        assert!(third.contains_key("anthropic-version"));
        assert_eq!(messages["model"], MESSAGES_MODEL);
        assert_eq!(messages["max_tokens"], 11);
        assert_ne!(first["x-opencode-session"], third["x-opencode-session"]);
        assert!(requests.try_recv().is_err());
    }
}
