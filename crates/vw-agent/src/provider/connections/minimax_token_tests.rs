use super::manual_key;
use provider_model_cache::{ModelsSnapshot, bundled_models};
use serde_json::json;

const GLOBAL: &str = "minimax-coding-plan";
const CHINA: &str = "minimax-cn-coding-plan";
const GLOBAL_BASE: &str = "https://api.minimax.io/anthropic/v1";
const CHINA_BASE: &str = "https://api.minimax.cn/anthropic/v1";
const MODEL: &str = "MiniMax-M3.1-Flash";

#[test]
fn model_connection_minimax_token_selected_region_pins_anthropic_target() {
    let config = serde_json::from_value(json!({"providers": {
        (GLOBAL): {"api": "https://api.minimax.cn/v1", "adapter": "openai-compatible"},
        (CHINA): {"api": "https://api.minimax.io/v1", "adapter": "openai-compatible"}
    }}))
    .unwrap();
    let catalog = ModelsSnapshot { providers: bundled_models("minimax_token"), fetched_at: None };
    assert!(catalog.providers["minimax"].models.contains_key(MODEL));
    for (provider, expected) in [(GLOBAL, GLOBAL_BASE), (CHINA, CHINA_BASE)] {
        assert!(catalog.providers[provider].models.contains_key(MODEL));
        let endpoint = manual_key::target(&config, &catalog, provider).unwrap();
        assert_eq!(endpoint.url, expected);
        assert_eq!(endpoint.adapter, "anthropic");
    }
}

const TEST: &str = "model_connection_minimax_token_gateway";
const CHILD: &str = "SHIJU_MINIMAX_TOKEN_TEST_CHILD";
const GLOBAL_KEY: &str = "sk-cp-fixture-global";
const CHINA_KEY: &str = "sk-cp-fixture-china";
const STREAM: &str = concat!(
    "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"fixture\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"MiniMax-M3.1-Flash\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":1,\"output_tokens\":0}}}\n\n",
    "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n",
    "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"verified thought\"}}\n\n",
    "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"fixture-signature\"}}\n\n",
    "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
    "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_test\",\"name\":\"lookup\",\"input\":{}}}\n\n",
    "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{}\"}}\n\n",
    "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
    "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":2}}\n\n",
    "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
);

#[tokio::test]
async fn model_connection_minimax_token_gateway() {
    use axum::{
        Extension, Json, Router,
        extract::OriginalUri,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_minimax_token},
    };
    use model_types::{Model, ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        let mut providers = bundled_models("minimax_token");
        providers.retain(|id, _| matches!(id.as_str(), GLOBAL | CHINA | "minimax"));
        for provider in providers.values_mut() {
            provider.models.retain(|id, _| id == MODEL);
        }
        providers.get_mut("minimax").unwrap().env.clear();
        std::fs::write(&catalog, serde_json::to_vec(&providers).unwrap()).unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("VIBEWINDOW_MODELS_PATH", catalog)
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("MINIMAX_API_KEY", "sk-cp-unscoped-fixture")
                .env("MINIMAX_TOKEN_PLAN_CN_API_KEY", CHINA_KEY)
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

    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {
            (GLOBAL): {"api": "https://api.minimax.cn/v1", "adapter": "openai-compatible"},
            (CHINA): {"api": "https://api.minimax.io/v1", "adapter": "openai-compatible"}
        }}),
    )
    .await
    .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = format!("http://{}", listener.local_addr().unwrap());
    let router = crate::gateway::api::handlers::provider::router().layer(Extension(tenant.clone()));
    let _gateway = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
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
    assert!(methods.iter().any(|m| m.provider_id == GLOBAL && m.method_id == "api-key"));
    assert!(methods.iter().any(|m| m.provider_id == CHINA && m.method_id == "environment-key"));
    assert!(!methods.iter().any(|m| m.provider_id == GLOBAL && m.method_id == "environment-key"));

    let connect = |provider, method, input| {
        client.post(format!("{gateway}/provider/connections")).json(&json!({
            "provider_id": provider, "method_id": method, "input": input
        }))
    };
    assert_eq!(
        connect(GLOBAL, "api-key", json!({"key":"on-demand-fixture"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    let catalog = provider_model_cache::snapshot().await;
    let mut ids = Vec::new();
    for (provider, base, wrong_base, method, input, key) in [
        (GLOBAL, GLOBAL_BASE, CHINA_BASE, "api-key", json!({"key":GLOBAL_KEY}), GLOBAL_KEY),
        (CHINA, CHINA_BASE, GLOBAL_BASE, "environment-key", json!({}), CHINA_KEY),
    ] {
        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let catalog_send = send.clone();
        let app = Router::new()
            .route(
                "/anthropic/v1/models",
                get(move |headers: HeaderMap| async move {
                    catalog_send.send(("models".into(), headers, Value::Null)).unwrap();
                    Json(json!({"data":[{"id":MODEL},{"id":"fixture-unlisted"}]}))
                }),
            )
            .route(
                "/anthropic/v1/messages",
                post(
                    move |OriginalUri(uri): OriginalUri,
                          headers: HeaderMap,
                          Json(body): Json<Value>| {
                        let send = send.clone();
                        async move {
                            let limited = body["max_tokens"] == 11;
                            send.send((uri.path().to_owned(), headers, body)).unwrap();
                            if limited {
                                (StatusCode::TOO_MANY_REQUESTS, "fixture quota").into_response()
                            } else {
                                ([("content-type", "text/event-stream")], STREAM).into_response()
                            }
                        }
                    },
                ),
            );
        let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = upstream.local_addr().unwrap();
        let _upstream = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
            axum::serve(upstream, app).await.unwrap();
        }));

        let saved = connect(provider, method, input)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!saved.contains(key));
        let ProviderConnectResult::Connected { connection } = serde_json::from_str(&saved).unwrap()
        else {
            panic!("expected a saved connection");
        };
        let id = connection.connection_id;
        ids.push(id.clone());
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let scope = tenant.clone();
        let provider_catalog = crate::provider::provider::from_models_dev_provider(
            catalog.providers[provider].clone(),
        );
        let expected = provider_catalog.models[MODEL].limit.clone();
        with_loopback_minimax_token(base, address, crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;
                    let _ = provider::list().await.unwrap();
                    assert!(provider::get_model_for_connection("minimax", MODEL, &id).await.is_err());
                    assert!(provider::get_model_for_connection(provider, "fixture-unlisted", &id).await.is_err());
                    let model = provider::get_model_for_connection(provider, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.url, base);
                    assert_eq!(model.api.adapter, "anthropic");
                    assert_eq!(model.limit.output, expected.output);
                    assert_eq!(model.limit.context, expected.context);
                    let connection = model.connection().unwrap();
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_minimax:ordinary".into(),
                            provider: provider.into(),
                            model: model.id.clone(),
                            generation: 0,
                        },
                        connection_id: connection.id.clone(),
                        revision: connection.revision.clone(),
                    };
                    let credential =
                        super::relay::credential(&binding, agent_project::instance::directory())
                            .await
                            .unwrap();
                    let transport = ProviderTransport::new().unwrap();
                    let execute = |model: Model, max_tokens| {
                        let transport = &transport;
                        let binding = &binding;
                        let credential = &credential;
                        async move {
                            let body = json!({
                                "model": MODEL, "messages":[{"role":"user","content":"hello"}],
                                "max_tokens": max_tokens, "stream": true,
                                "tools":[{"name":"lookup","input_schema":{"type":"object"}}]
                            });
                            transport.execute_bound(
                                binding, &model, credential, "/v1/messages",
                                &serde_json::to_vec(&body).unwrap(), CancellationToken::new(),
                            ).await
                        }
                    };
                    let response = execute(model.clone(), 10).await.unwrap();
                    let stream = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
                    let stream = std::str::from_utf8(&stream).unwrap();
                    assert!(stream.contains("verified thought") && stream.contains("fixture-signature"));
                        assert!(stream.contains("toolu_test") && stream.contains("input_json_delta"));
                    assert_eq!(execute(model.clone(), 11).await.unwrap_err(), StatusCode::TOO_MANY_REQUESTS);
                    let above_limit = model.limit.output + 1;
                    assert_eq!(execute(model.clone(), above_limit).await.unwrap_err(), StatusCode::UNPROCESSABLE_ENTITY);
                    let mut wrong_region = model;
                    wrong_region.api.url = wrong_base.to_owned();
                    assert_eq!(execute(wrong_region, 10).await.unwrap_err(), StatusCode::FORBIDDEN);
                })
            }),
        )).await.unwrap();

        for (expected_path, expected_limit) in [
            ("models", Value::Null),
            ("/anthropic/v1/messages", json!(10)),
            ("/anthropic/v1/messages", json!(11)),
        ] {
            let (route, headers, body) = requests.try_recv().unwrap();
            assert_eq!(route, expected_path);
            assert_eq!(headers["x-api-key"], key);
            assert!(!headers.contains_key("authorization"));
            assert_eq!(body["max_tokens"], expected_limit);
        }
        assert!(requests.try_recv().is_err());
    }
    assert_ne!(ids[0], ids[1]);
}
