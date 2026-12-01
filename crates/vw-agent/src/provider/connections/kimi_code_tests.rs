use axum::{
    Json, Router,
    extract::OriginalUri,
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use model_transport::{
    ConnectionRelayIdentity, RelayIdentity,
    provider_transport::{ProviderTransport, with_loopback_kimi_code},
};
use model_types::{Model, ProviderConnectResult, ProviderConnectionKind, ProviderConnectionMethod};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};
use vw_api_transport::TenantScope;

const METHOD: &str = "kimi-code-key";
const MODEL: &str = "k3.1-pro";
const CN: &str = "kimi-code-plan-cn";
const GLOBAL: &str = "kimi-code-plan-global";
const CN_BASE: &str = "https://api.kimi.com/coding/v1";
const GLOBAL_BASE: &str = "https://api.kimi.ai/coding/v1";
const CN_KEY: &str = "fixture-cn-kimi-key";
const GLOBAL_KEY: &str = "fixture-global-kimi-key";
const TEST: &str = "model_connection_kimi_code_gateway_routes_selected_account";
const CHILD: &str = "SHIJU_KIMI_CODE_TEST_CHILD";

#[test]
fn model_connection_kimi_code_has_a_dedicated_gateway_method() {
    let method = super::Method::resolve(METHOD).expect("Kimi Code gateway method");
    assert_eq!(method.kind, ProviderConnectionKind::ApiKey);
    assert_eq!(method.fields, &[("key", "API key", true)]);
}

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_kimi_code_gateway_routes_selected_account() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        let provider = |id, api| {
            json!({
                "id": id, "name": "Kimi For Coding", "api": api,
                "npm": "@ai-sdk/openai-compatible", "env": ["KIMI_API_KEY"],
                "models": {
                    (MODEL): {
                        "id": MODEL, "name": "Kimi K3.1 Pro", "tool_call": true, "reasoning": true,
                        "reasoning_options": [{"type":"effort","values":["low","high","max"]}],
                        "modalities": {"input":["text","image"],"output":["text"]},
                        "limit": {"context":1048576,"output":131072}
                    },
                    "k3-256k": {"id":"k3-256k","name":"Kimi K3","limit":{"context":262144}}
                }
            })
        };
        std::fs::write(
            &catalog,
            json!({
                (CN): provider(CN, CN_BASE),
                (GLOBAL): provider(GLOBAL, GLOBAL_BASE),
            })
            .to_string(),
        )
        .unwrap();

        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([TEST, "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_MODELS_PATH", &catalog)
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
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

    let (capture, mut captured) = tokio::sync::mpsc::unbounded_channel();
    let catalog_capture = capture.clone();
    let generation = move |OriginalUri(uri): OriginalUri,
                           headers: HeaderMap,
                           Json(body): Json<Value>| {
        let capture = capture.clone();
        async move {
            let path = uri.path().to_owned();
            capture.send((path.clone(), headers, body)).unwrap();
            if path.ends_with("/messages") {
                return (StatusCode::FORBIDDEN, "account context denied").into_response();
            }
            const STREAM: &str = concat!(
                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"k3.1-pro\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"k3.1-pro\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n",
            );
            ([(header::CONTENT_TYPE, "text/event-stream")], STREAM).into_response()
        }
    };
    let (address, _upstream) = serve(
        Router::new()
            .route("/coding/v1/models", get(move |headers: HeaderMap| {
                let capture = catalog_capture.clone();
                async move {
                    let cn = headers[header::AUTHORIZATION] == format!("Bearer {CN_KEY}");
                    capture.send(("/coding/v1/models".into(), headers, Value::Null)).unwrap();
                    Json(json!({"data":[{
                        "id":MODEL, "limit":{"context":if cn { 262144 } else { 1048576 }},
                        "protocol":if cn { Some("anthropic") } else { None },
                        "reasoning":{"type":"only","effort":{"valid":["low","high","max"],"default":"high"}}
                    }]}))
                }
            }))
            .route("/coding/v1/chat/completions", post(generation.clone()))
            .route("/coding/v1/messages", post(generation)),
    )
    .await;
    let tenant = TenantScope::default();
    let _gateway = super::end_to_end_tests::Gateway::start(tenant.clone()).await;
    let (client, gateway) = _gateway.fixture_http();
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
    assert!(!methods.iter().any(|method| method.method_id == "kimi-native-device"));
    let removed_authorization = client
        .post(format!("{gateway}/provider/connections"))
        .json(&json!({
            "provider_id": "kimi-for-coding",
            "method_id": "kimi-native-device",
            "input": {"region": "global"},
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(removed_authorization.status(), StatusCode::NOT_IMPLEMENTED);
    let removed_runtime = client
        .post(format!("{gateway}/provider/connections/retired-connection/kimi-native"))
        .json(&json!({"action": "authorize"}))
        .send()
        .await
        .unwrap();
    assert_eq!(removed_runtime.status(), StatusCode::NOT_FOUND);

    for (region, base, key, adapter, operation, limit) in [
        (GLOBAL, GLOBAL_BASE, GLOBAL_KEY, "openai-compatible", "/v1/chat/completions", 1048576),
        (CN, CN_BASE, CN_KEY, "anthropic", "/v1/messages", 262144),
    ] {
        assert!(methods.iter().any(|m| m.method_id == METHOD && m.provider_id == region));
        let saved = client
            .post(format!("{gateway}/provider/connections"))
            .json(&json!({"provider_id":region,"method_id":METHOD,"input":{"key":key}}))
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
            panic!("expected a saved connection")
        };
        let id = connection.connection_id;
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let origin = format!("http://{address}").parse().unwrap();
        let scope = tenant.clone();
        crate::session::ui_store::with_tenant_scope(
            tenant.clone(),
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(super::kimi_code::FIXTURE_ORIGIN.scope(origin, async move {
                    use crate::provider::provider;
                    let _ = provider::list().await.unwrap();
                    assert!(
                        provider::get_model_for_connection(region, "k3-256k", &id).await.is_err()
                    );
                    let model =
                        provider::get_model_for_connection(region, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.url, base);
                    assert_eq!(model.api.adapter, adapter);
                    assert_eq!(model.limit.context, limit);

                    let binding = binding(&model, scope);
                    let credential =
                        super::relay::credential(&binding, agent_project::instance::directory())
                            .await
                            .unwrap();
                    let transport = ProviderTransport::new().unwrap();
                    let request = |level| {
                        json!({"model":MODEL,"messages":[{"role":"user","content":"hello"}],
                        "reasoning_effort":level,"stream":true,"max_tokens":256})
                        .to_string()
                    };
                    let execute = |body: String| {
                        let (transport, binding, model, credential) =
                            (&transport, &binding, &model, &credential);
                        with_loopback_kimi_code(address, async move {
                            transport
                                .execute_bound(
                                    binding,
                                    model,
                                    credential,
                                    operation,
                                    body.as_bytes(),
                                    CancellationToken::new(),
                                )
                                .await
                        })
                    };
                    assert_eq!(
                        execute(request("none")).await.unwrap_err(),
                        StatusCode::BAD_REQUEST
                    );
                    assert_eq!(
                        execute(request("invalid")).await.unwrap_err(),
                        StatusCode::BAD_REQUEST
                    );

                    let mut wrong_region = model.clone();
                    wrong_region.api.url = if region == CN { GLOBAL_BASE } else { CN_BASE }.into();
                    assert_eq!(
                        transport
                            .execute_bound(
                                &binding,
                                &wrong_region,
                                &credential,
                                operation,
                                request("high").as_bytes(),
                                CancellationToken::new()
                            )
                            .await
                            .unwrap_err(),
                        StatusCode::FORBIDDEN
                    );

                    match execute(request("xhigh")).await {
                        Ok(response) if region == GLOBAL => {
                            let bytes =
                                axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
                            assert!(std::str::from_utf8(&bytes).unwrap().contains("verified"));
                        }
                        Err(StatusCode::FORBIDDEN) if region == CN => {}
                        other => panic!("unexpected Kimi upstream result {other:?}"),
                    }
                }))
            }),
        )
        .await
        .unwrap();
        let (path, headers, _) = captured.try_recv().unwrap();
        assert_eq!(path, "/coding/v1/models");
        assert_eq!(headers[header::AUTHORIZATION], format!("Bearer {key}"));
        let (path, headers, body) = captured.try_recv().unwrap();
        assert_eq!(path, format!("/coding{operation}"));
        assert_eq!(headers[header::USER_AGENT], crate::installation::user_agent());
        assert_eq!(body["thinking"]["type"], "enabled");
        if region == CN {
            assert_eq!(headers["x-api-key"], key);
            assert_eq!(body["output_config"]["effort"], "max");
        } else {
            assert_eq!(headers[header::AUTHORIZATION], format!("Bearer {key}"));
            assert_eq!(body["thinking"]["effort"], "max");
        }
        assert!(captured.try_recv().is_err());
    }
}

fn binding(model: &Model, tenant: TenantScope) -> ConnectionRelayIdentity {
    let connection = model.connection().unwrap();
    ConnectionRelayIdentity {
        relay: RelayIdentity {
            tenant,
            project: agent_project::instance::project().unwrap().id,
            session: "kimi-test:ordinary".into(),
            provider: model.provider_id.clone(),
            model: model.id.clone(),
            generation: 0,
        },
        connection_id: connection.id.clone(),
        revision: connection.revision.clone(),
    }
}

async fn serve(router: Router) -> (std::net::SocketAddr, AbortOnDropHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    }));
    (address, task)
}
