pub(super) use super::end_to_end_tests::base_stream_input as stream_input;
use axum::{
    Json, Router,
    extract::{OriginalUri, Request},
    http::{HeaderMap, Method, StatusCode},
    response::IntoResponse,
    routing::any,
};
use model_types::{
    Model, ProviderConnectResult, ProviderConnectionMethod, ProviderConnectionSummary,
};
use serde_json::{Value, json};
use std::time::Duration;
use vw_api_transport::TenantScope;

const OPENAI_STREAM: &str = concat!(
    "data: {\"id\":\"fixture-chat\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"fixture-chat\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
    "data: [DONE]\n\n"
);
const KEY: &str = "manual-fixture-secret";
const CHILD: &str = "SHIJU_MANUAL_KEY_TEST_CHILD";
const TEST: &str = "model_connection_manual_key_remote_gateway_lifecycle";

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_manual_key_remote_gateway_lifecycle() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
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

    let (send, mut capture) = tokio::sync::mpsc::unbounded_channel();
    let (upstream, _upstream) = serve(Router::new().fallback(any(
        move |OriginalUri(uri): OriginalUri, request: Request| {
            let send = send.clone();
            async move {
                let prefix = uri.path().split('/').nth(1).unwrap();
                let method = request.method().clone();
                send.send((uri.path().to_owned(), method.clone(), request.headers().clone()))
                    .unwrap();
                if method == Method::GET {
                    if prefix == "gemini" {
                        Json(json!({"models":[
                            {"name":"models/fixture-model", "supportedGenerationMethods":["generateContent"]},
                            {"name":"models/fixture-embedding", "supportedGenerationMethods":["embedContent"]}
                        ]})).into_response()
                    } else {
                        Json(json!({"data":[{"id":"fixture-model"}]})).into_response()
                    }
                } else {
                    match prefix {
                        "openai" => {
                            ([("content-type", "text/event-stream")], OPENAI_STREAM).into_response()
                        }
                        "anthropic" => (StatusCode::UNAUTHORIZED, "fixture auth").into_response(),
                        _ => (StatusCode::TOO_MANY_REQUESTS, "fixture quota").into_response(),
                    }
                }
            }
        },
    )))
    .await;
    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {
            "fixture-openai": {"api": format!("{upstream}/openai/v1"), "adapter": "openai-compatible"},
            "fixture-anthropic": {"api": format!("{upstream}/anthropic/v1"), "adapter": "anthropic"},
            "fixture-gemini": {"api": format!("{upstream}/gemini/v1beta"), "adapter": "google"},
            "fixture-invalid": {"api": format!("{upstream}/invalid/v1?token=forbidden"), "adapter": "openai-compatible"}
        }}),
    )
    .await
    .unwrap();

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
    let invalid_advertised =
        methods.iter().any(|m| m.method_id == "api-key" && m.provider_id == "fixture-invalid");

    for id in ["openai", "anthropic", "google", "xai", "poe"] {
        assert!(methods.iter().any(|m| m.method_id == "api-key" && m.provider_id == id), "{id}");
    }
    for (provider, base, operation, header, expected, upstream_status) in [
        (
            "fixture-openai",
            "/openai/v1",
            "chat/completions",
            "authorization",
            "Bearer manual-fixture-secret",
            None,
        ),
        ("fixture-anthropic", "/anthropic/v1", "messages", "x-api-key", KEY, Some(401)),
        (
            "fixture-gemini",
            "/gemini/v1beta",
            "models/fixture-model:streamGenerateContent",
            "x-goog-api-key",
            KEY,
            Some(429),
        ),
    ] {
        assert!(methods.iter().any(|m| m.method_id == "api-key" && m.provider_id == provider));
        let saved = client
            .post(format!("{gateway}/provider/connections"))
            .json(&json!({"provider_id": provider, "method_id": "api-key", "input": {"key": KEY}}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!saved.contains(KEY));
        let ProviderConnectResult::Connected { connection } = serde_json::from_str(&saved).unwrap()
        else {
            panic!("expected a saved connection")
        };
        assert!(!connection.selected);
        let url = format!("{gateway}/provider/connections/{}", connection.connection_id);
        let selected = client
            .post(format!("{url}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!selected.contains(KEY));
        assert!(serde_json::from_str::<ProviderConnectionSummary>(&selected).unwrap().selected);

        let connection_id = connection.connection_id.clone();
        let scope = tenant.clone();
        crate::session::ui_store::with_tenant_scope(
            scope,
            agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
                Box::pin(async move {
                    let _ = crate::provider::provider::list().await.unwrap();
                    let model = crate::provider::provider::get_model_for_connection(
                        provider,
                        "fixture-model",
                        &connection_id,
                    )
                    .await
                    .unwrap();
                    if provider == "fixture-gemini" {
                        assert!(crate::provider::provider::get_model_for_connection(
                            provider, "fixture-embedding", &connection_id,
                        ).await.is_err());
                    }
                    #[cfg(test)]
                    if provider == "fixture-openai" {
                        let connection = model.connection().unwrap();
                        crate::provider::model_catalog::expire_grant_for_test(&model).await;
                        assert!(crate::provider::provider::list_without_account_discovery()
                            .await.unwrap().get(provider).is_none());

                        let mut stale = connection.clone();
                        stale.revision.push_str(":stale");
                        assert!(crate::provider::provider::get_provider_for_bound_model(
                            provider, &model.id, &stale, &model.api,
                        ).await.is_err());
                    }
                    use llm_runtime::{Error, StreamEvent};
                    use message_types::AssistantError;
                    let (tokens, mut received) = tokio::sync::mpsc::unbounded_channel();
                    let result = crate::session::llm::stream(stream_input(model), move |event| {
                        if let StreamEvent::Delta(text) = event {
                            tokens.send(text).unwrap();
                        }
                    }).await;
                    match upstream_status {
                        None => {
                            result.unwrap();
                            assert_eq!(received.try_recv().unwrap(), "verified");
                        }
                        Some(status) => assert!(matches!(
                            result,
                            Err(Error::Api(AssistantError::APIError { status_code: Some(actual), .. }))
                                if actual == status
                        ), "{result:?}"),
                    }
                })
            }),
        )
        .await
        .unwrap();
        #[cfg(test)]
        if provider == "fixture-openai" {
            let (actual, method, headers) = capture.try_recv().unwrap();
            assert_eq!(actual, format!("{base}/models"));
            assert_eq!(method, Method::GET);
            assert_auth(&headers, header, expected);
        }
        for (method, operation) in [(Method::GET, "models"), (Method::POST, operation)] {
            let (actual, sent_method, headers) = capture.try_recv().unwrap();
            assert_eq!(actual, format!("{base}/{operation}"));
            assert_eq!(sent_method, method);
            assert_auth(&headers, header, expected);
            if provider == "fixture-anthropic" {
                assert!(headers.contains_key("anthropic-version"));
            }
        }

        if provider == "fixture-openai" {
            #[cfg(test)]
            {
                let barrier =
                    std::sync::Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
                let connection_id = connection.connection_id.clone();
                let renewed = crate::session::ui_store::with_tenant_scope(
                    tenant.clone(),
                    agent_project::instance::provide(std::env::current_dir().unwrap(), None, {
                        let barrier = barrier.clone();
                        move || {
                            Box::pin(async move {
                                use crate::provider::{model_catalog, provider};
                                let model = provider::get_model_for_connection(
                                    "fixture-openai",
                                    "fixture-model",
                                    &connection_id,
                                )
                                .await
                                .unwrap();
                                model_catalog::expire_grant_for_test(&model).await;
                                model_catalog::with_renewal_barrier_for_test(
                                    barrier,
                                    provider::get_provider_for_bound_model(
                                        &model.provider_id,
                                        &model.id,
                                        model.connection().unwrap(),
                                        &model.api,
                                    ),
                                )
                                .await
                            })
                        }
                    }),
                );
                let rotate = async {
                    barrier.0.notified().await;
                    let saved = client
                        .post(format!("{gateway}/provider/connections"))
                        .json(&json!({
                            "provider_id": "fixture-openai", "method_id": "api-key",
                            "input": {"key": "replacement-fixture-key"}
                        }))
                        .send()
                        .await
                        .unwrap()
                        .error_for_status()
                        .unwrap()
                        .json::<ProviderConnectResult>()
                        .await
                        .unwrap();
                    let ProviderConnectResult::Connected { connection: replacement } = saved else {
                        panic!("expected replacement connection")
                    };
                    assert_eq!(replacement.connection_id, connection.connection_id);
                    let providers = client
                        .get(format!("{gateway}/provider"))
                        .send()
                        .await
                        .unwrap()
                        .error_for_status()
                        .unwrap()
                        .json::<Value>()
                        .await
                        .unwrap();
                    assert!(
                        providers["all"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|provider| provider["id"] == "fixture-openai")
                    );
                    barrier.1.notify_one();
                };
                let (renewed, ()) = tokio::join!(renewed, rotate);
                assert!(renewed.unwrap().is_err());
                let (path, method, headers) = capture.try_recv().unwrap();
                assert_eq!(path, format!("{base}/models"));
                assert_eq!(method, Method::GET);
                assert_auth(&headers, header, "Bearer replacement-fixture-key");
                assert!(capture.try_recv().is_err(), "stale key started another request");
                let model = crate::session::ui_store::with_tenant_scope(
                    tenant.clone(),
                    agent_project::instance::provide(std::env::current_dir().unwrap(), None, {
                        let connection_id = connection.connection_id.clone();
                        move || {
                            Box::pin(async move {
                                crate::provider::provider::get_model_for_connection(
                                    "fixture-openai",
                                    "fixture-model",
                                    &connection_id,
                                )
                                .await
                            })
                        }
                    }),
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(model.id, "fixture-model");
                assert!(capture.try_recv().is_err(), "replacement grant was overwritten");
            }
            crate::config::update_global_for_tenant(
                &tenant,
                json!({"providers": {provider: {"api": format!("{upstream}/changed/v1")}}}),
            )
            .await
            .unwrap();
            let connection_id = connection.connection_id.clone();
            crate::session::ui_store::with_tenant_scope(
                tenant.clone(),
                agent_project::instance::provide(
                    std::env::current_dir().unwrap(),
                    None,
                    move || {
                        Box::pin(async move {
                            let _ = crate::provider::provider::list().await.unwrap();
                            assert!(
                                crate::provider::provider::get_model_for_connection(
                                    provider,
                                    "fixture-model",
                                    &connection_id,
                                )
                                .await
                                .is_err()
                            );
                        })
                    },
                ),
            )
            .await
            .unwrap();
            assert!(capture.try_recv().is_err(), "endpoint changes require saving the key again");
        }

        assert!(client.delete(&url).send().await.unwrap().json::<bool>().await.unwrap());
        let listed = client
            .get(format!("{gateway}/provider/connections"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(!listed.contains(KEY));
        assert!(!listed.contains(&connection.connection_id));
    }

    assert!(!invalid_advertised);
    let invalid = client
        .post(format!("{gateway}/provider/connections"))
        .json(&json!({"provider_id": "fixture-invalid", "method_id": "api-key", "input": {"key": KEY}}))
        .send().await.unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    let legacy = format!("{gateway}/auth/fixture-cli");
    let legacy_reply = client
        .put(&legacy)
        .json(&json!({"type":"api", "key":KEY}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert_eq!(legacy_reply.headers()["cache-control"], "no-store");
    assert!(legacy_reply.json::<bool>().await.unwrap());
    assert!(client.delete(legacy).send().await.unwrap().json::<bool>().await.unwrap());
    assert!(capture.try_recv().is_err());
}

fn assert_auth(headers: &HeaderMap, name: &str, value: &str) {
    assert_eq!(headers[name], value);
    for other in ["authorization", "x-api-key", "x-goog-api-key"] {
        if other != name {
            assert!(!headers.contains_key(other));
        }
    }
}

async fn serve(router: Router) -> (String, tokio_util::task::AbortOnDropHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (base, tokio_util::task::AbortOnDropHandle::new(task))
}
