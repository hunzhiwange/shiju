use super::manual_key;
use provider_model_cache::{ModelsSnapshot, bundled_models};
use serde_json::json;

const PROVIDER: &str = "tencent-coding-plan";
const TOKEN: &str = "tencent-token-plan";
const BASE: &str = "https://api.lkeap.cloud.tencent.com/coding/v3";
const MODEL: &str = "tc-code-latest";
const KEY: &str = "sk-sp-fixture-manual";
const ENV_KEY: &str = "sk-sp-fixture-environment";
const TEST: &str = "model_connection_tencent_coding_gateway";
const CHILD: &str = "SHIJU_TENCENT_CODING_TEST_CHILD";

#[test]
fn model_connection_tencent_coding_pins_catalog_target() {
    let config = serde_json::from_value(json!({"providers": {
        (PROVIDER): {"api": "https://api.lkeap.cloud.tencent.com/plan/v3"}
    }}))
    .unwrap();
    let mut catalog =
        ModelsSnapshot { providers: bundled_models("tencent_coding"), fetched_at: None };
    assert!(catalog.providers[PROVIDER].models.contains_key(MODEL));
    assert_eq!(manual_key::target(&config, &catalog, PROVIDER).unwrap().url, BASE);
    catalog.providers.get_mut(PROVIDER).unwrap().api = Some("https://other.invalid/v1".into());
    assert!(manual_key::target(&config, &catalog, PROVIDER).is_err());
}

const STREAM: &str = concat!(
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"tc-code-latest\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"coding fixture\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"tc-code-latest\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"tc-code-latest\",\"choices\":[],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":3,\"total_tokens\":5}}\n\n",
    "data: [DONE]\n\n",
);

#[tokio::test]
async fn model_connection_tencent_coding_gateway() {
    use axum::{
        Extension, Json, Router,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::post,
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity, provider_transport::ProviderTransport,
    };
    use model_types::{Model, ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        let mut providers = bundled_models("tencent_coding");
        providers.retain(|id, _| matches!(id.as_str(), PROVIDER | TOKEN));
        providers.get_mut(PROVIDER).unwrap().models.retain(|id, _| id == MODEL);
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
                .env("TENCENT_CODING_PLAN_API_KEY", ENV_KEY)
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
    for method in ["api-key", "environment-key"] {
        assert!(
            methods.iter().any(|entry| entry.provider_id == PROVIDER && entry.method_id == method)
        );
    }
    let connect = |provider, method, input| {
        client.post(format!("{gateway}/provider/connections")).json(&json!({
            "provider_id": provider, "method_id": method, "input": input
        }))
    };
    for (provider, key) in [(PROVIDER, "sk-tp-fixture"), (PROVIDER, "sk-on-demand"), (TOKEN, KEY)] {
        assert_eq!(
            connect(provider, "api-key", json!({"key":key})).send().await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }

    let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route(
        "/coding/v3/chat/completions",
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let send = send.clone();
            async move {
                let max_tokens = body["max_tokens"].as_u64().unwrap();
                send.send((headers, body)).unwrap();
                match max_tokens {
                    10 => ([("content-type", "text/event-stream")], STREAM).into_response(),
                    11 => (StatusCode::FORBIDDEN, Json(json!({"error":{"code":20097}})))
                        .into_response(),
                    12 => (StatusCode::BAD_REQUEST, Json(json!({"error":{"code":"20033"}})))
                        .into_response(),
                    13 => (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({"error":{"message":"unauthorized"}})),
                    )
                        .into_response(),
                    14 => (StatusCode::BAD_REQUEST, Json(json!({"code":20059}))).into_response(),
                    15 => {
                        (StatusCode::TOO_MANY_REQUESTS, "tpm rate limit exceeded").into_response()
                    }
                    _ => unreachable!(),
                }
            }
        }),
    );
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = upstream.local_addr().unwrap();
    let _upstream = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(upstream, app).await.unwrap();
    }));

    let mut ids = Vec::new();
    for (method, input, key) in
        [("api-key", json!({"key":KEY}), KEY), ("environment-key", json!({}), ENV_KEY)]
    {
        let saved = connect(PROVIDER, method, input)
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
        let previous = ids.last().cloned();
        ids.push(id.clone());
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let scope = tenant.clone();
        crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;
                    let _ = provider::list().await.unwrap();
                    if let Some(previous) = previous {
                        assert!(
                            provider::get_model_for_connection(PROVIDER, MODEL, &previous)
                                .await
                                .is_err()
                        );
                    }
                    assert!(provider::get_model_for_connection(TOKEN, MODEL, &id).await.is_err());
                    assert!(
                        provider::get_model_for_connection(PROVIDER, "hy4-flash", &id)
                            .await
                            .is_err()
                    );
                    let model =
                        provider::get_model_for_connection(PROVIDER, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.url, BASE);
                    assert_eq!(model.api.adapter, "openai-compatible");
                    assert_eq!(model.api.id, MODEL);
                    let connection = model.connection().unwrap();
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_tencent:ordinary".into(),
                            provider: PROVIDER.into(),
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
                                "max_tokens": max_tokens, "stream": true
                            });
                            transport
                                .execute_bound(
                                    binding,
                                    &model,
                                    credential,
                                    "/v1/messages",
                                    &serde_json::to_vec(&body).unwrap(),
                                    CancellationToken::new(),
                                )
                                .await
                        }
                    };
                    model_transport::provider_transport::with_loopback_tencent_coding(
                        address,
                        async {
                            let response = execute(model.clone(), 10).await.unwrap();
                            let stream =
                                axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
                            let stream = std::str::from_utf8(&stream).unwrap();
                            assert!(stream.contains("content_block_delta"), "{stream}");
                            assert!(
                                stream.contains("coding fixture")
                                    && stream.contains("message_stop"),
                                "{stream}"
                            );
                            for (max_tokens, status) in [
                                (11, StatusCode::TOO_MANY_REQUESTS),
                                (12, StatusCode::FORBIDDEN),
                                (13, StatusCode::UNAUTHORIZED),
                                (14, StatusCode::PAYLOAD_TOO_LARGE),
                                (15, StatusCode::TOO_MANY_REQUESTS),
                            ] {
                                assert_eq!(
                                    execute(model.clone(), max_tokens).await.unwrap_err(),
                                    status
                                );
                            }
                            for wrong_base in [
                                "https://api.lkeap.cloud.tencent.com/plan/v3",
                                "https://other.invalid/coding/v3",
                            ] {
                                let mut wrong_model = model.clone();
                                wrong_model.api.url = wrong_base.into();
                                wrong_model.api.protocols = None;
                                assert_eq!(
                                    execute(wrong_model, 10).await.unwrap_err(),
                                    StatusCode::FORBIDDEN
                                );
                            }
                        },
                    )
                    .await;
                })
            }),
        )
        .await
        .unwrap();

        for max_tokens in 10..=15 {
            let (headers, body) = requests.try_recv().unwrap();
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
            assert!(!headers.contains_key("x-api-key"));
            assert_eq!(body["model"], MODEL);
            assert_eq!(body["max_tokens"], max_tokens);
            assert_eq!(body["stream"], true);
            assert_eq!(body["stream_options"]["include_usage"], true);
        }
        assert!(requests.try_recv().is_err());
    }
    assert_ne!(ids[0], ids[1]);
}
