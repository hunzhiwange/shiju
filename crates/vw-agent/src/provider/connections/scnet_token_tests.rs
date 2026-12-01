use super::manual_key;
use provider_model_cache::{ModelsSnapshot, bundled_models};
use serde_json::json;

const PROVIDER: &str = "scnet-token-plan";
const PLAN_BASE: &str = "https://api.scnet.cn/api/llm/v1";
const OVERRIDE_BASE: &str = "https://example.invalid/scnet";
const MODEL: &str = "DeepSeek-V4-Flash-0731";

#[test]
fn model_connection_scnet_token_pins_catalog_deployment() {
    let config = serde_json::from_value(json!({"providers": {
        (PROVIDER): {"api": OVERRIDE_BASE, "adapter": "openai-responses"}
    }}))
    .unwrap();
    let mut catalog = ModelsSnapshot { providers: bundled_models("scnet_token"), fetched_at: None };
    assert_eq!(catalog.providers[PROVIDER].env, ["SCNET_API_KEY"]);
    assert!(catalog.providers[PROVIDER].models.contains_key(MODEL));
    let plan = manual_key::target(&config, &catalog, PROVIDER).unwrap();
    assert_eq!(plan.url, PLAN_BASE);
    assert_eq!(plan.adapter, "openai-compatible");
    let tenant = vw_api_transport::TenantScope::default();
    let shared = vw_api_transport::TenantScope::new("fixture", "company").unwrap();
    assert!(super::scnet_token::available(PROVIDER, &tenant));
    assert!(!super::scnet_token::available(PROVIDER, &shared));

    catalog.providers.get_mut(PROVIDER).unwrap().api = Some(OVERRIDE_BASE.into());
    assert!(manual_key::target(&config, &catalog, PROVIDER).is_err());
}

const TEST: &str = "model_connection_scnet_token_gateway";
const CHILD: &str = "SHIJU_SCNET_TOKEN_TEST_CHILD";
const MANUAL_KEY: &str = "sk-tp-fixture-scnet-manual";
const ENV_KEY: &str = "sk-tp-fixture-scnet-environment";
const STREAM: &str = concat!(
    "data: {\"id\":\"chatcmpl-fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"DeepSeek-V4-Flash-0731\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"tool_calls\":[{\"index\":0,\"id\":\"call_fixture\",\"type\":\"function\",\"function\":{\"name\":\"lookup\",\"arguments\":\"{}\"}}]},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"chatcmpl-fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"DeepSeek-V4-Flash-0731\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
    "data: [DONE]\n\n",
);

#[tokio::test]
async fn model_connection_scnet_token_gateway() {
    use axum::{
        Extension, Json, Router,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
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
        let mut providers = bundled_models("scnet_token");
        providers.retain(|id, _| id == PROVIDER);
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
                .env("SCNET_API_KEY", ENV_KEY)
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
        json!({"providers": {(PROVIDER): {"api": OVERRIDE_BASE}}}),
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

    let connect = |provider, method, input| {
        client.post(format!("{gateway}/provider/connections")).json(&json!({
            "provider_id": provider, "method_id": method, "input": input
        }))
    };
    assert_eq!(
        connect(PROVIDER, "api-key", json!({"key": "sk-general-fixture"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    let mut ids = Vec::new();
    for (method, input, key) in [
        ("api-key", json!({"key":MANUAL_KEY}), MANUAL_KEY),
        ("environment-key", json!({}), ENV_KEY),
    ] {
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
        ids.push(id.clone());
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let (list_send, mut list_requests) = tokio::sync::mpsc::unbounded_channel();
        let app = Router::new()
            .route(
                "/api/llm/v1/models",
                get(move |headers: HeaderMap| {
                    let list_send = list_send.clone();
                    async move {
                        list_send.send(headers).unwrap();
                        Json(json!({"data":[{"id":MODEL},{"id":"not-in-catalog"}]}))
                    }
                }),
            )
            .route(
                "/api/llm/v1/chat/completions",
                post(move |headers: HeaderMap, Json(body): Json<Value>| {
                    let send = send.clone();
                    async move {
                        let limited = body["max_tokens"] == 11
                            && headers["authorization"] == format!("Bearer {MANUAL_KEY}");
                        send.send((headers, body)).unwrap();
                        if limited {
                            (
                                StatusCode::TOO_MANY_REQUESTS,
                                Json(json!({"error":{"code":"AccountQuotaExceeded"}})),
                            )
                                .into_response()
                        } else {
                            ([("content-type", "text/event-stream")], STREAM).into_response()
                        }
                    }
                }),
            );
        let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = upstream.local_addr().unwrap();
        let _upstream = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
            axum::serve(upstream, app).await.unwrap();
        }));

        let scope = tenant.clone();
        crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    use crate::provider::provider;
                    model_transport::provider_transport::with_loopback_scnet_token(
                        address,
                        provider::list(),
                    )
                    .await
                    .unwrap();
                    let model =
                        provider::get_model_for_connection(PROVIDER, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.url, PLAN_BASE);
                    assert!(
                        provider::get_model_for_connection(PROVIDER, "not-in-catalog", &id)
                            .await
                            .is_err()
                    );
                    assert_eq!(model.api.adapter, "openai-compatible");
                    let connection = model.connection().unwrap();
                    let binding = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "ses_scnet:ordinary".into(),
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
                    // Send any unexpected external request to the local harness as well.
                    let client = reqwest::Client::builder()
                        .redirect(reqwest::redirect::Policy::none())
                        .proxy(reqwest::Proxy::custom(move |url| {
                            (url.host_str() != Some("127.0.0.1"))
                                .then(|| format!("http://{address}"))
                        }))
                        .build()
                        .unwrap();
                    let transport = ProviderTransport::with_test_client(client);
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
                    model_transport::provider_transport::with_loopback_scnet_token(
                        address,
                        async {
                            let response = execute(model.clone(), 10).await.unwrap();
                            let stream =
                                axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
                            let stream = std::str::from_utf8(&stream).unwrap();
                            assert!(
                                stream.contains("tool_use") && stream.contains("lookup"),
                                "{stream}"
                            );
                            let quota = execute(model.clone(), 11).await;
                            if key == MANUAL_KEY {
                                assert_eq!(quota.unwrap_err(), StatusCode::TOO_MANY_REQUESTS);
                            } else {
                                assert!(quota.is_ok());
                            }
                            for wrong_base in
                                [OVERRIDE_BASE, "https://api.scnet.cn/api/llm/anthropic"]
                            {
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

        let catalog_request = list_requests.try_recv().unwrap();
        assert_eq!(catalog_request["authorization"], format!("Bearer {key}"));
        assert!(list_requests.try_recv().is_err());
        for max_tokens in [10, 11] {
            let (headers, body) = requests.try_recv().unwrap();
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
            assert!(!headers.contains_key("x-api-key"));
            assert_eq!(body["model"], MODEL);
            assert_eq!(body["max_tokens"], max_tokens);
            assert_eq!(body.pointer("/tools/0/function/name"), Some(&json!("lookup")));
        }
        assert!(requests.try_recv().is_err());
    }
    assert_ne!(ids[0], ids[1]);
}
