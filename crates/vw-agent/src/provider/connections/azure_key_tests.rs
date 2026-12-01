use axum::{
    Json, Router,
    extract::OriginalUri,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use model_types::ProviderConnectResult;
use serde_json::{Value, json};
use std::time::Duration;
use vw_api_transport::TenantScope;

use crate::provider::provider;
use model_transport::{
    ConnectionRelayIdentity, RelayIdentity, credential::azure_key::with_loopback,
    provider_transport::ProviderTransport,
};
use tokio_util::sync::CancellationToken;

const PROVIDER: &str = "azure";
const CHILD: &str = "SHIJU_AZURE_KEY_TEST_CHILD";
const TEST: &str = "model_connection_azure_key_gateway";
const STREAM: &str = concat!(
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"Production-GPT\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"Production-GPT\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"choices\":[],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}\n\n",
    "data: [DONE]\n\n",
);

fn fixture_catalog() -> Value {
    json!({(PROVIDER): {
        "id": PROVIDER, "name": "Azure", "npm": "@opencode/ai/providers/azure/chat",
        "env": ["AZURE_OPENAI_API_KEY"], "models": {"gpt-fixture": {
            "id":"gpt-fixture", "name":"Fixture GPT", "adapter":"openai-compatible",
            "limit":{"context":12345,"output":2048}, "tool_call":true, "modalities":{"input":["text"],"output":["text"]}
        }}
    }})
}

#[cfg_attr(test, tokio::test)]
pub async fn model_connection_azure_key_gateway() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        std::fs::write(&catalog, serde_json::to_vec(&fixture_catalog()).unwrap()).unwrap();
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args([TEST, "--nocapture"])
                .env_clear()
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("VIBEWINDOW_MODELS_PATH", catalog)
                .env(CHILD, "1")
                .env("AZURE_OPENAI_API_KEY", "fixture-env-key")
                .env("PATH", "/nonexistent")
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

    let (sent, mut received) = tokio::sync::mpsc::unbounded_channel();
    let discover = sent.clone();
    let upstream = Router::new()
        .route(
            "/openai/deployments",
            get(move |OriginalUri(uri): OriginalUri, headers: HeaderMap| async move {
                discover.send((uri.to_string(), headers, Value::Null)).unwrap();
                if uri.query().is_some_and(|query| query.contains("cursor=next")) {
                    Json(json!({"data":[{"id":"Production-GPT","model":"gpt-fixture","status":"succeeded"}]}))
                } else {
                    Json(json!({"data":[
                        {"id":"pending","model":"gpt-fixture","status":"running"},
                        {"id":"unknown","model":"unknown","status":"succeeded"}
                    ],"nextLink":"/openai/deployments?api-version=2022-12-01&cursor=next"}))
                }
            }),
        )
        .route(
            "/openai/deployments/Production-GPT/chat/completions",
            post(
                move |OriginalUri(uri): OriginalUri,
                      headers: HeaderMap,
                      Json(body): Json<Value>| async move {
                    sent.send((uri.to_string(), headers, body)).unwrap();
                    ([("content-type", "text/event-stream")], STREAM)
                },
            ),
        );
    let (upstream, _upstream) = serve(upstream).await;
    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"default_model":"azure/production-gpt","providers":{(PROVIDER):{
            "options":{"resource_name":"fixture-resource","api_version":"2024-10-21"}
        }}}),
    )
    .await
    .unwrap();
    let _gateway = super::end_to_end_tests::Gateway::start(tenant.clone()).await;
    let (client, gateway) = _gateway.fixture_http();

    for (method, key, input) in [
        ("api-key", "fixture-manual-key", json!({"key":"fixture-manual-key"})),
        ("environment-key", "fixture-env-key", json!({})),
    ] {
        let response = client
            .post(format!("{gateway}/provider/connections"))
            .json(&json!({"provider_id":PROVIDER,"method_id":method,"input":input}))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let saved = response.text().await.unwrap();
        assert_eq!(status, StatusCode::OK, "{saved}");
        assert!(!saved.contains(key));
        let ProviderConnectResult::Connected { connection } = serde_json::from_str(&saved).unwrap()
        else {
            panic!("expected a saved Azure connection")
        };
        let id = connection.connection_id;
        client
            .post(format!("{gateway}/provider/connections/{id}/select"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();

        let address = upstream.strip_prefix("http://").unwrap().parse().unwrap();
        let scope = tenant.clone();
        with_loopback(address, in_project(tenant.clone(), async move {
            let providers = provider::list().await.unwrap();
            let models = &providers[PROVIDER].models;
            assert_eq!(models.len(), 1);
            let selected = provider::default_model().await.unwrap();
            assert_eq!((selected.provider_id.as_str(), selected.model_id.as_str()), (PROVIDER, "production-gpt"));
            let model = provider::get_model_for_connection(PROVIDER, "production-gpt", &id).await.unwrap();
            assert_eq!(model.api.id, "Production-GPT");
            assert_eq!(model.name, "Fixture GPT (Production-GPT)");
            assert_eq!(model.limit.context, 12345);
            assert!(model.capabilities.toolcall);
            assert_eq!(model.api.url, "https://fixture-resource.openai.azure.com/openai/deployments/Production-GPT/chat/completions?api-version=2024-10-21");

            let connection = model.connection().unwrap();
            let identity = ConnectionRelayIdentity {
                relay: RelayIdentity {
                    tenant: scope,
                    project: agent_project::instance::project().unwrap().id,
                    session: "azure-fixture:ordinary".into(),
                    provider: PROVIDER.into(),
                    model: model.id.clone(),
                    generation: 0,
                },
                connection_id: connection.id.clone(),
                revision: connection.revision.clone(),
            };
            let credential = super::relay::credential(&identity, agent_project::instance::directory())
                .await.unwrap();
            let body = json!({
                "model":"production-gpt", "messages":[{"role":"user","content":"hello"}], "stream":true
            });
            let reply = ProviderTransport::new().unwrap().execute_bound(
                &identity, &model, &credential, "/v1/chat/completions", &serde_json::to_vec(&body).unwrap(),
                CancellationToken::new(),
            ).await.unwrap();
            assert_eq!(reply.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(reply.into_body(), 65536).await.unwrap();
            assert!(std::str::from_utf8(&bytes).unwrap().contains("verified"));
        })).await;

        for path in [
            "/openai/deployments?api-version=2022-12-01",
            "/openai/deployments?api-version=2022-12-01&cursor=next",
            "/openai/deployments/Production-GPT/chat/completions?api-version=2024-10-21",
        ] {
            let (actual, headers, body) = received.try_recv().unwrap();
            assert_eq!(actual, path);
            assert_eq!(headers["api-key"], key);
            assert!(!headers.contains_key("authorization"));
            if !body.is_null() {
                assert_eq!(body["model"], "Production-GPT");
            }
        }
        assert!(received.try_recv().is_err());
    }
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
