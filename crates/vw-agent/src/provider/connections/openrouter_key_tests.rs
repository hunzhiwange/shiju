use axum::{
    Json, Router,
    extract::OriginalUri,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use model_types::ProviderConnectResult;
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use vw_api_transport::TenantScope;

use super::end_to_end_tests::base_stream_input as stream_input;
use crate::provider::provider;

const PROVIDER: &str = "openrouter";
const A: &str = "fixture-openrouter-key-a";
const B: &str = "fixture-openrouter-key-b";
const SHARED: &str = "fixture/shared";
const A_ONLY: &str = "fixture/a-only";
const B_ONLY: &str = "fixture/b-only";
const CHILD: &str = "SHIJU_OPENROUTER_TEST_CHILD";
const TEST: &str = "model_connection_openrouter_key_gateway";
const STREAM: &str = concat!(
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture/shared\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture/shared\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"choices\":[],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}\n\n",
    "data: [DONE]\n\n",
);

fn fixture_catalog() -> Value {
    let model = |id| {
        json!({
            "id": id, "name": "Catalog metadata", "limit": {"context": 12345, "output": 2048},
            "tool_call": true, "modalities":{"input":["text"],"output":["text"]}
        })
    };
    json!({(PROVIDER): {
        "id": PROVIDER, "name": "OpenRouter", "api": "https://openrouter.ai/api/v1",
        "npm": "@openrouter/ai-sdk-provider", "env": ["OPENROUTER_API_KEY"],
        "models": {(SHARED): model(SHARED), (A_ONLY): model(A_ONLY), (B_ONLY): model(B_ONLY)}
    }})
}

#[test]
fn model_connection_openrouter_key_keeps_chat_and_validates_overrides() {
    let catalog = provider_model_cache::ModelsSnapshot {
        providers: serde_json::from_value(fixture_catalog()).unwrap(),
        fetched_at: None,
    };
    let target = |override_config| {
        let config = serde_json::from_value(override_config).unwrap();
        super::manual_key::target(&config, &catalog, PROVIDER)
    };
    let official = target(json!({})).unwrap();
    assert_eq!(official.url, "https://openrouter.ai/api/v1");
    assert_eq!(official.adapter, "openai-compatible");
    for api in ["http://example.invalid/api/v1", "https://example.invalid/api/v1?route=other"] {
        assert!(target(json!({"providers":{(PROVIDER):{"api":api}}})).is_err());
    }
    assert!(target(json!({"providers":{(PROVIDER):{"adapter":"anthropic"}}})).is_err());
}

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_openrouter_key_gateway() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        std::fs::write(&catalog, serde_json::to_vec(&fixture_catalog()).unwrap()).unwrap();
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
                .env("VIBEWINDOW_MODELS_PATH", catalog)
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

    let fail = Arc::new(AtomicBool::new(false));
    let fail_upstream = fail.clone();
    let (sent, mut received) = tokio::sync::mpsc::unbounded_channel();
    let discover = sent.clone();
    let upstream = Router::new()
        .route(
            "/api/v1/models",
            get(|| async { Json(json!({"data": [{"id":SHARED}, {"id":A_ONLY}, {"id":B_ONLY}]})) }),
        )
        .route(
            "/api/v1/models/user",
            get(move |OriginalUri(uri): OriginalUri, headers: HeaderMap| async move {
                let auth = headers["authorization"].to_str().unwrap().to_owned();
                discover.send((uri.to_string(), headers, Value::Null)).unwrap();
                if fail_upstream.load(Ordering::Relaxed) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                let ids = if auth == format!("Bearer {A}") {
                    json!([{"id":SHARED}, {"id":A_ONLY}, {"id":1}])
                } else if auth == format!("Bearer {B}") {
                    json!([{"id":SHARED}, {"id":B_ONLY}])
                } else {
                    return StatusCode::FORBIDDEN.into_response();
                };
                Json(json!({"data": ids})).into_response()
            }),
        )
        .route(
            "/api/v1/chat/completions",
            post(move |headers: HeaderMap, Json(body): Json<Value>| async move {
                sent.send(("/api/v1/chat/completions".into(), headers, body)).unwrap();
                ([("content-type", "text/event-stream")], STREAM)
            }),
        );
    let (upstream, _upstream) = serve(upstream).await;
    let endpoint = format!("{upstream}/api/v1");
    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {(PROVIDER): {"api": endpoint}}}),
    )
    .await
    .unwrap();
    let _gateway = super::end_to_end_tests::Gateway::start(tenant.clone()).await;
    let (client, gateway) = _gateway.fixture_http();

    let mut current_id = None;
    let mut previous_revision: Option<String> = None;
    for (key, allowed, denied) in [(A, A_ONLY, B_ONLY), (B, B_ONLY, A_ONLY)] {
        let saved = client
            .post(format!("{gateway}/provider/connections"))
            .json(&json!({"provider_id":PROVIDER, "method_id":"api-key", "input":{"key":key}}))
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
            panic!("expected a saved OpenRouter connection");
        };
        let id = connection.connection_id;
        if let Some(current) = &current_id {
            assert_eq!(current, &id, "the manual key slot keeps its connection ID");
        }
        current_id = Some(id.clone());
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let revision = in_project(tenant.clone(), async move {
            let providers = provider::list().await.unwrap();
            let models = &providers[PROVIDER].models;
            assert!(models.contains_key(allowed));
            assert!(!models.contains_key(denied), "another account's model was visible");
            let model = provider::get_model_for_connection(PROVIDER, SHARED, &id).await.unwrap();
            assert_eq!(model.name, "Catalog metadata");
            assert_eq!(model.limit.context, 12345);
            assert_eq!(model.api.adapter, "openai-compatible");
            let binding = model.connection().unwrap().clone();
            if let Some(previous) = previous_revision {
                assert_ne!(binding.revision, previous);
                let stale = model_transport::ConnectionRelayIdentity {
                    relay: model_transport::RelayIdentity {
                        tenant: crate::session::ui_store::current_tenant_scope(),
                        project: agent_project::instance::project().unwrap().id,
                        session: "ses_fixture:ordinary".into(),
                        provider: PROVIDER.into(),
                        model: SHARED.into(),
                        generation: 0,
                    },
                    connection_id: binding.id,
                    revision: previous,
                };
                assert!(matches!(
                    super::relay::credential(&stale, agent_project::instance::directory()).await,
                    Err(StatusCode::CONFLICT)
                ));
            }
            let (tokens, mut seen) = tokio::sync::mpsc::unbounded_channel();
            crate::session::llm::stream(stream_input(model), move |event| {
                if let llm_runtime::StreamEvent::Delta(text) = event {
                    tokens.send(text).unwrap();
                }
            })
            .await
            .unwrap();
            assert_eq!(seen.try_recv().unwrap(), "verified");
            binding.revision
        })
        .await;
        previous_revision = Some(revision);

        for expected_path in
            ["/api/v1/models/user?output_modalities=all", "/api/v1/chat/completions"]
        {
            let (path, headers, body) = received.try_recv().unwrap();
            assert_eq!(path, expected_path);
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
            assert_eq!(headers["x-title"], "ShiJu");
            assert_eq!(headers["http-referer"], env!("CARGO_PKG_HOMEPAGE"));
            if !body.is_null() {
                assert_eq!(body["model"], SHARED);
            }
        }
        assert!(received.try_recv().is_err());
    }

    fail.store(true, Ordering::Relaxed);
    let connection = current_id.unwrap();
    in_project(tenant.clone(), async move {
        let (settings, _) = provider::settings_provider_list(true).await.unwrap();
        assert!(settings.get(PROVIDER).is_none_or(|provider| provider.models.is_empty()));
        assert!(provider::get_model_for_connection(PROVIDER, SHARED, &connection).await.is_err());
    })
    .await;
    let (path, headers, _) = received.try_recv().unwrap();
    assert_eq!(path, "/api/v1/models/user?output_modalities=all");
    assert_eq!(headers["authorization"], format!("Bearer {B}"));

    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {(PROVIDER): {"api": format!("{upstream}/changed/api/v1")}}}),
    )
    .await
    .unwrap();
    in_project(tenant, async {
        assert!(!provider::list().await.unwrap().contains_key(PROVIDER));
    })
    .await;
    assert!(received.try_recv().is_err(), "a saved key must not follow a changed base URL");
}

async fn in_project<T: Send + 'static>(
    tenant: TenantScope,
    test: impl Future<Output = T> + Send + 'static,
) -> T {
    crate::session::ui_store::with_tenant_scope(
        tenant,
        agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move { test.await })
        }),
    )
    .await
    .unwrap()
}

async fn serve(router: Router) -> (String, tokio_util::task::AbortOnDropHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (base, tokio_util::task::AbortOnDropHandle::new(task))
}
