use super::manual_key;
use provider_model_cache::{ModelsSnapshot, bundled_models};
use serde_json::json;

const CHINA: &str = "tencent-token-plan";
const INTERNATIONAL: &str = "tencent-token-plan-intl";
const CODING: &str = "tencent-coding-plan";
const ON_DEMAND: &str = "tencent-tokenhub";
const CHINA_BASE: &str = "https://tokenhub.tencentmaas.com/plan/v3";
const INTERNATIONAL_BASE: &str = "https://tokenhub-intl.tencentcloudmaas.com/plan/v3";
const MODEL: &str = "hy4-flash";
const KEY: &str = "sk-tp-fixture-manual";
const ENV_KEY: &str = "sk-tp-fixture-environment";

#[test]
fn model_connection_tencent_token_pins_the_selected_region() {
    let config = serde_json::from_value(json!({"providers": {
        (CHINA): {"api": "https://tokenhub.tencentmaas.com/v1"},
        (INTERNATIONAL): {"api": CHINA_BASE}
    }}))
    .unwrap();
    let mut catalog =
        ModelsSnapshot { providers: bundled_models("tencent_token"), fetched_at: None };
    for (id, base) in [(CHINA, CHINA_BASE), (INTERNATIONAL, INTERNATIONAL_BASE)] {
        let target = manual_key::target(&config, &catalog, id).unwrap();
        assert_eq!(target.url, base);
        assert_eq!(target.adapter, "openai-compatible");
    }
    catalog.providers.get_mut(CHINA).unwrap().api = Some(INTERNATIONAL_BASE.into());
    assert!(manual_key::target(&config, &catalog, CHINA).is_err());
}

#[tokio::test]
async fn model_connection_tencent_token_gateway() {
    use axum::{
        Extension, Json, Router,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::post,
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity,
        provider_transport::{ProviderTransport, with_loopback_tencent_token},
    };
    use model_types::{ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;
    use vw_api_transport::TenantScope;

    const TEST: &str = "model_connection_tencent_token_gateway";
    const CHILD: &str = "SHIJU_TENCENT_TOKEN_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("models.json");
        let mut providers = bundled_models("tencent_token");
        providers.retain(|id, _| matches!(id.as_str(), CHINA | INTERNATIONAL | CODING | ON_DEMAND));
        for id in [CHINA, INTERNATIONAL] {
            providers.get_mut(id).unwrap().models.retain(|id, _| id == MODEL);
        }
        std::fs::write(&path, serde_json::to_vec(&providers).unwrap()).unwrap();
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
                .env("VIBEWINDOW_MODELS_PATH", path)
                .env("TENCENT_TOKEN_PLAN_API_KEY", ENV_KEY)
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
    for id in [CHINA, INTERNATIONAL] {
        for method in ["api-key", "environment-key"] {
            assert!(
                methods.iter().any(|entry| entry.provider_id == id && entry.method_id == method)
            );
        }
    }

    let connect = |provider, method, input| {
        client.post(format!("{gateway}/provider/connections")).json(&json!({
            "provider_id": provider, "method_id": method, "input": input
        }))
    };
    let select = |id: String| client.post(format!("{gateway}/provider/connections/{id}/select"));
    for (provider, key) in [
        (CHINA, "sk-pay-as-you-go"),
        (INTERNATIONAL, "sk-sp-coding"),
        (CODING, KEY),
        (ON_DEMAND, KEY),
    ] {
        assert_eq!(
            connect(provider, "api-key", json!({"key":key})).send().await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }

    const STREAM: &str = concat!(
        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"hy4-flash\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"token fixture\"},\"finish_reason\":null}]}\n\n",
        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"hy4-flash\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"model\":\"hy4-flash\",\"choices\":[],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
        "data: [DONE]\n\n",
    );

    let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route(
        "/plan/v3/chat/completions",
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let send = send.clone();
            async move {
                let max_tokens = body["max_tokens"].as_u64().unwrap();
                send.send((headers, body)).unwrap();
                if max_tokens == 10 {
                    ([("content-type", "text/event-stream")], STREAM).into_response()
                } else {
                    (StatusCode::FORBIDDEN, Json(json!({"error":{"code":"20097"}}))).into_response()
                }
            }
        }),
    );
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = upstream.local_addr().unwrap();
    let _upstream = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(upstream, app).await.unwrap();
    }));

    for (provider, base, method, input, key) in [
        (CHINA, CHINA_BASE, "api-key", json!({"key":KEY}), KEY),
        (INTERNATIONAL, INTERNATIONAL_BASE, "environment-key", json!({}), ENV_KEY),
    ] {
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
        select(id.clone()).send().await.unwrap().error_for_status().unwrap();
        let scope = tenant.clone();
        crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;
                    let _ = provider::list().await.unwrap();
                    assert!(
                        provider::get_model_for_connection(provider, "tc-code-latest", &id)
                            .await
                            .is_err()
                    );
                    assert!(
                        provider::get_model_for_connection(ON_DEMAND, MODEL, &id).await.is_err()
                    );
                    let model =
                        provider::get_model_for_connection(provider, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.url, base);
                    assert_eq!(model.api.adapter, "openai-compatible");
                    let connection = model.connection().unwrap();
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_tencent_token:ordinary".into(),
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
                    let execute = |model: model_types::Model, max_tokens| {
                        let (transport, binding, credential) = (&transport, &binding, &credential);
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

                    with_loopback_tencent_token(base, address, async {
                        let response = execute(model.clone(), 10).await.unwrap();
                        let stream =
                            axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
                        let stream = std::str::from_utf8(&stream).unwrap();
                        for event in ["content_block_delta", "token fixture", "message_stop"] {
                            assert!(stream.contains(event), "{stream}");
                        }
                        assert_eq!(
                            execute(model.clone(), 11).await.unwrap_err(),
                            StatusCode::TOO_MANY_REQUESTS
                        );
                        for wrong_base in [
                            CHINA_BASE,
                            INTERNATIONAL_BASE,
                            "https://tokenhub.tencentmaas.com/v1",
                            "https://api.lkeap.cloud.tencent.com/coding/v3",
                        ]
                        .into_iter()
                        .filter(|other| *other != base)
                        {
                            let mut wrong = model.clone();
                            wrong.api.url = wrong_base.into();
                            wrong.api.protocols = None;
                            assert_eq!(
                                execute(wrong, 10).await.unwrap_err(),
                                StatusCode::FORBIDDEN
                            );
                        }
                    })
                    .await;
                })
            }),
        )
        .await
        .unwrap();

        for max_tokens in 10..=11 {
            let (headers, body) = requests.try_recv().unwrap();
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
            assert!(!headers.contains_key("x-api-key"));
            assert_eq!(body["model"], MODEL);
            assert_eq!(body["max_tokens"], max_tokens);
            assert_eq!(body["stream_options"]["include_usage"], true);
            assert_eq!(body["stream"], true);
        }
        assert!(requests.try_recv().is_err());
    }

    for (provider, key) in [(CODING, "sk-sp-fixture"), (ON_DEMAND, "sk-pay-as-you-go")] {
        let ProviderConnectResult::Connected { connection } =
            connect(provider, "api-key", json!({"key":key}))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap()
        else {
            panic!("expected a separate Tencent connection");
        };
        assert_eq!(connection.provider_id, provider);
        select(connection.connection_id).send().await.unwrap().error_for_status().unwrap();
    }
}
