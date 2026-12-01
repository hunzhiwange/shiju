use axum::{
    Extension, Json, Router,
    extract::OriginalUri,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
};
use model_transport::{
    ConnectionRelayIdentity, RelayIdentity, provider_transport::ProviderTransport,
};
use model_types::{ProviderConnectResult, ProviderConnectionMethod};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use vw_api_transport::TenantScope;

const PROVIDER: &str = "google-vertex";
const MODEL: &str = "gemini-2.5-flash";
const UNSUPPORTED_MODEL: &str = "gemini-live-2.5-flash-native-audio";
const CHILD: &str = "SHIJU_VERTEX_EXPRESS_TEST_CHILD";
const TEST: &str = "model_connection_vertex_express_key_gateway";

#[tokio::test]
async fn model_connection_vertex_express_key_gateway() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let catalog = root.path().join("models.json");
        std::fs::write(
            &catalog,
            serde_json::to_vec(&json!({(PROVIDER): {
                "id": PROVIDER, "name": "Vertex", "npm": "@ai-sdk/google-vertex",
                "env": ["GOOGLE_CLOUD_PROJECT", "GOOGLE_APPLICATION_CREDENTIALS"],
                "models": {
                    (MODEL): {"id":MODEL, "name":"Flash", "limit":{"context":12345,"output":2048},
                        "modalities":{"input":["text"],"output":["text"]}},
                    (UNSUPPORTED_MODEL): {"id":UNSUPPORTED_MODEL, "name":"Live",
                        "limit":{"context":12345,"output":2048},
                        "modalities":{"input":["text"],"output":["text"]}}
                }
            }}))
            .unwrap(),
        )
        .unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("VIBEWINDOW_MODELS_PATH", catalog)
                .env("GOOGLE_CLOUD_PROJECT", "fixture-project")
                .env("GOOGLE_CLOUD_LOCATION", "us-central1")
                .env("GOOGLE_APPLICATION_CREDENTIALS", "/missing-fixture-adc.json")
                .env("GOOGLE_API_KEY", "fixture-gemini-key")
                .env("GOOGLE_VERTEX_API_KEY", "fixture-express-key")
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
    let (gateway_address, _gateway) =
        serve(crate::gateway::api::handlers::provider::router().layer(Extension(tenant.clone())))
            .await;
    let gateway = format!("http://{gateway_address}");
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
        assert!(methods.iter().any(|m| m.provider_id == PROVIDER && m.method_id == method));
        assert!(
            !methods
                .iter()
                .any(|m| m.provider_id == "google-vertex-anthropic" && m.method_id == method)
        );
    }

    let (sent, mut received) = tokio::sync::mpsc::unbounded_channel();
    let (upstream, _upstream) = serve(Router::new().fallback(post(
        move |OriginalUri(uri): OriginalUri, headers: HeaderMap, Json(body): Json<Value>| {
            let sent = sent.clone();
            async move {
                let denied =
                    headers.get("x-goog-api-key").is_some_and(|key| key == "fixture-revoked-key");
                sent.send((uri.to_string(), headers, body)).unwrap();
                if denied {
                    return StatusCode::FORBIDDEN.into_response();
                }
                let candidate = json!({"candidates":[{"index":0,"content":{"role":"model",
                    "parts":[{"text":"verified"}]},"finishReason":"STOP"}]});
                if uri.query() == Some("alt=sse") {
                    ([("content-type", "text/event-stream")], format!("data: {candidate}\n\n"))
                        .into_response()
                } else {
                    Json(candidate).into_response()
                }
            }
        },
    )))
    .await;

    let connections = format!("{gateway}/provider/connections");
    for (provider, input) in [
        (PROVIDER, json!({"key":"fixture-express-key", "project":"fixture-project"})),
        ("google-vertex-anthropic", json!({"key":"fixture-express-key"})),
    ] {
        let reply = client
            .post(&connections)
            .json(&json!({"provider_id":provider,"method_id":"api-key","input":input}))
            .send()
            .await
            .unwrap();
        assert!(reply.status().is_client_error());
    }
    for (method, key, input, expected) in [
        ("environment-key", "fixture-express-key", json!({}), StatusCode::OK),
        (
            "api-key",
            "fixture-revoked-key",
            json!({"key":"fixture-revoked-key"}),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let saved = client
            .post(&connections)
            .json(&json!({"provider_id":PROVIDER,"method_id":method,"input":input}))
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
            panic!("expected saved Vertex connection");
        };
        let id = connection.connection_id;
        client
            .post(format!("{connections}/{id}/select"))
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
                    let providers = provider::list().await.unwrap();
                    assert!(!providers[PROVIDER].models.contains_key(UNSUPPORTED_MODEL));
                    assert!(matches!(
                        provider::get_model_for_connection(PROVIDER, UNSUPPORTED_MODEL, &id).await,
                        Err(provider::CatalogError::ConnectionModelUnavailable { .. })
                    ));
                    let model =
                        provider::get_model_for_connection(PROVIDER, MODEL, &id).await.unwrap();
                    assert_eq!(model.api.adapter, "google");
                    assert_eq!(
                        model.api.url,
                        "https://aiplatform.googleapis.com/v1/publishers/google"
                    );
                    let connection = model.connection().unwrap();
                    let identity = ConnectionRelayIdentity {
                        relay: RelayIdentity {
                            tenant: scope,
                            project: agent_project::instance::project().unwrap().id,
                            session: "vertex-express-fixture:ordinary".into(),
                            provider: PROVIDER.into(),
                            model: model.id.clone(),
                            generation: 0,
                        },
                        connection_id: connection.id.clone(),
                        revision: connection.revision.clone(),
                    };
                    let credential =
                        super::relay::credential(&identity, agent_project::instance::directory())
                            .await
                            .unwrap();
                    let body = serde_json::to_vec(&json!({"contents":[{"role":"user",
                        "parts":[{"text":"hello"}]}]}))
                    .unwrap();
                    for path in ["/v1beta/generateContent", "/v1beta/streamGenerateContent"] {
                        let reply =
                            model_transport::provider_transport::with_loopback_vertex_express(
                                upstream,
                                ProviderTransport::new().unwrap().execute_bound(
                                    &identity,
                                    &model,
                                    &credential,
                                    path,
                                    &body,
                                    CancellationToken::new(),
                                ),
                            )
                            .await;
                        if expected == StatusCode::OK {
                            let reply = reply.unwrap();
                            assert_eq!(reply.status(), expected);
                            let bytes =
                                axum::body::to_bytes(reply.into_body(), 65536).await.unwrap();
                            assert!(std::str::from_utf8(&bytes).unwrap().contains("verified"));
                        } else {
                            assert_eq!(reply.unwrap_err(), expected);
                        }
                    }
                })
            }),
        )
        .await
        .unwrap();
        for operation in ["generateContent", "streamGenerateContent?alt=sse"] {
            let (path, headers, body) = received.try_recv().unwrap();
            assert_eq!(path, format!("/v1/publishers/google/models/{MODEL}:{operation}"));
            assert_eq!(headers["x-goog-api-key"], key);
            assert!(!headers.contains_key("authorization"));
            assert_eq!(body["contents"][0]["parts"][0]["text"], "hello");
        }
        assert!(received.try_recv().is_err());
    }

    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers":{(PROVIDER):{"api":"https://generativelanguage.googleapis.com/v1beta"}}}),
    )
    .await
    .unwrap();
    for (method, input) in
        [("environment-key", json!({})), ("api-key", json!({"key":"fixture-express-key"}))]
    {
        let reply = client
            .post(&connections)
            .json(&json!({"provider_id":PROVIDER,"method_id":method,"input":input}))
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status(), StatusCode::BAD_REQUEST);
    }
}

async fn serve(router: Router) -> (std::net::SocketAddr, tokio_util::task::AbortOnDropHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (addr, tokio_util::task::AbortOnDropHandle::new(task))
}
