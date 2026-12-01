use super::manual_key;
use provider_model_cache::{ModelsSnapshot, bundled_models};
use serde_json::json;

const CN: &str = "xiaomi-token-plan-cn";
const SGP: &str = "xiaomi-token-plan-sgp";
const AMS: &str = "xiaomi-token-plan-ams";
const REGIONS: [(&str, &str); 3] = [
    (CN, "https://token-plan-cn.xiaomimimo.com/v1"),
    (SGP, "https://token-plan-sgp.xiaomimimo.com/v1"),
    (AMS, "https://token-plan-ams.xiaomimimo.com/v1"),
];
const PRO: &str = "mimo-v2.6-pro";
const FLASH: &str = "mimo-v2.6-flash";

#[test]
fn model_connection_xiaomi_token_targets_follow_the_selected_region() {
    let config = serde_json::from_value(json!({"providers": {
        (CN): {"api": REGIONS[1].1},
        (SGP): {"api": REGIONS[2].1},
        (AMS): {"api": REGIONS[0].1},
    }}))
    .unwrap();
    let mut catalog =
        ModelsSnapshot { providers: bundled_models("xiaomi_token"), fetched_at: None };

    for (id, base) in REGIONS {
        assert!(catalog.providers[id].models.contains_key(PRO));
        assert!(catalog.providers[id].models.contains_key(FLASH));
        let target = manual_key::target(&config, &catalog, id).unwrap();
        assert_eq!(target.url, base);
        assert_eq!(target.adapter, "openai-compatible");
    }

    catalog.providers.get_mut(SGP).unwrap().api = Some(REGIONS[0].1.into());
    assert!(manual_key::target(&config, &catalog, SGP).is_err());
}

const TEST: &str = "model_connection_xiaomi_token_gateway";
const CHILD: &str = "SHIJU_XIAOMI_TOKEN_TEST_CHILD";
const KEY: &str = "tp-fixture-same-key";
const TEAM_KEY: &str = "ttp-fixture-team";
const STREAM: &str = concat!(
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"MiMo fixture\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
    "data: [DONE]\n\n",
);

#[tokio::test]
async fn model_connection_xiaomi_token_gateway() {
    use axum::{
        Extension, Json, Router,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
    };
    use model_transport::{
        ConnectionRelayIdentity, RelayIdentity, provider_transport::ProviderTransport,
        xiaomi_token::with_loopback,
    };
    use model_types::{Model, ProviderConnectResult, ProviderConnectionMethod};
    use serde_json::Value;
    use std::time::Duration;
    use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};
    use vw_api_transport::TenantScope;

    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("models.json");
        let mut providers = bundled_models("xiaomi_token");
        providers.retain(|id, _| matches!(id.as_str(), CN | SGP | AMS | "xiaomi"));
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
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("XIAOMI_API_KEY", KEY)
                .env("XIAOMI_TOKEN_PLAN_AMS_API_KEY", TEAM_KEY)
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
    let _gateway = AbortOnDropHandle::new(tokio::spawn(async move {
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
    for (id, _) in REGIONS {
        assert!(methods.iter().any(|m| m.provider_id == id && m.method_id == "api-key"));
        assert_eq!(
            methods.iter().any(|m| m.provider_id == id && m.method_id == "environment-key"),
            id == AMS,
        );
    }
    assert!(!methods.iter().any(|m| m.provider_id == "xiaomi" && m.method_id == "environment-key"));

    let connect = |provider, method, input| {
        client.post(format!("{gateway}/provider/connections")).json(&json!({
            "provider_id": provider, "method_id": method, "input": input
        }))
    };
    for (id, key) in [(CN, "sk-pay-as-you-go"), (SGP, "tp-"), ("xiaomi", KEY)] {
        assert_eq!(
            connect(id, "api-key", json!({"key":key})).send().await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }

    let mut ids = Vec::new();
    for (index, (id, base)) in REGIONS.into_iter().enumerate() {
        let (selected_model, unavailable_model) =
            if id == SGP { (FLASH, PRO) } else { (PRO, FLASH) };
        let (method, input, key) = if id == AMS {
            ("environment-key", json!({}), TEAM_KEY)
        } else {
            ("api-key", json!({"key": KEY}), KEY)
        };
        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let catalog_send = send.clone();
        let app = Router::new()
            .route(
                "/v1/models",
                get(move |headers: HeaderMap| async move {
                    catalog_send.send((headers, Value::Null)).unwrap();
                    Json(json!({"data":[{"id":selected_model},{"id":"fixture-unlisted"}]}))
                }),
            )
            .route(
                "/v1/chat/completions",
                post(move |headers: HeaderMap, Json(body): Json<Value>| {
                    let send = send.clone();
                    async move {
                        let max_tokens = body["max_tokens"].as_u64().unwrap();
                        send.send((headers, body)).unwrap();
                        match max_tokens {
                            10 => ([("content-type", "text/event-stream")], STREAM).into_response(),
                            11 => (StatusCode::FORBIDDEN, "wrong region").into_response(),
                            12 => {
                                (StatusCode::TOO_MANY_REQUESTS, "quota exhausted").into_response()
                            }
                            _ => unreachable!(),
                        }
                    }
                }),
            );
        let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = upstream.local_addr().unwrap();
        let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
            axum::serve(upstream, app).await.unwrap();
        }));

        let saved = connect(id, method, input)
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
        let connection_id = connection.connection_id;
        assert!(!ids.contains(&connection_id));
        ids.push(connection_id.clone());
        client
            .post(format!("{gateway}/provider/connections/{connection_id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let (other_id, other_base) = REGIONS[(index + 1) % REGIONS.len()];
        let scope = tenant.clone();
        with_loopback(base, address, crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;
                    let _ = provider::list().await.unwrap();
                    for (provider, model) in [
                        (id, unavailable_model),
                        (id, "fixture-unlisted"),
                        (other_id, selected_model),
                        ("xiaomi", selected_model),
                    ] {
                        assert!(provider::get_model_for_connection(provider, model, &connection_id).await.is_err());
                    }
                    let model = provider::get_model_for_connection(id, selected_model, &connection_id)
                        .await.unwrap();
                    assert_eq!(model.api.url, base);
                    assert_eq!(model.api.id, selected_model);
                    let connection = model.connection().unwrap();
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_mimo:ordinary".into(),
                            provider: id.into(),
                            model: model.id.clone(),
                            generation: 0,
                        },
                        connection_id,
                        revision: connection.revision.clone(),
                    };
                    let credential = super::relay::credential(&binding, agent_project::instance::directory())
                        .await.unwrap();
                    let transport = ProviderTransport::new().unwrap();
                    let execute = |model: Model, max_tokens| {
                        let transport = &transport;
                        let binding = &binding;
                        let credential = &credential;
                        async move {
                            let body = json!({
                                "model": selected_model, "messages":[{"role":"user","content":"hello"}],
                                "max_tokens": max_tokens, "stream": true
                            });
                            transport.execute_bound(
                                binding, &model, credential, "/v1/messages",
                                &serde_json::to_vec(&body).unwrap(), CancellationToken::new(),
                            ).await
                        }
                    };
                    let response = execute(model.clone(), 10).await.unwrap();
                    let stream = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
                    let stream = std::str::from_utf8(&stream).unwrap();
                    assert!(stream.contains("MiMo fixture") && stream.contains("message_stop"), "{stream}");
                    for (max_tokens, status) in [
                        (11, StatusCode::FORBIDDEN),
                        (12, StatusCode::TOO_MANY_REQUESTS),
                    ] {
                        assert_eq!(execute(model.clone(), max_tokens).await.unwrap_err(), status);
                    }
                    for wrong_base in [other_base, "https://api.xiaomimimo.com/v1", "https://example.invalid/v1"] {
                        let mut wrong_model = model.clone();
                        wrong_model.api.url = wrong_base.into();
                        assert_eq!(execute(wrong_model, 10).await.unwrap_err(), StatusCode::FORBIDDEN);
                    }
                })
            }),
        )).await.unwrap();

        let (headers, catalog_request) = requests.try_recv().unwrap();
        assert!(catalog_request.is_null());
        assert_eq!(headers["api-key"], key);
        assert!(!headers.contains_key("authorization"));
        for max_tokens in [10, 11, 12] {
            let (headers, request) = requests.try_recv().unwrap();
            assert_eq!(headers["api-key"], key);
            assert!(!headers.contains_key("authorization"));
            assert_eq!(request["model"], selected_model);
            assert_eq!(request["max_tokens"], max_tokens);
        }
        assert!(requests.try_recv().is_err());
    }
}
