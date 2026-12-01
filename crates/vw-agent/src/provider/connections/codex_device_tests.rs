use axum::{
    Extension, Json, Router,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use model_types::{ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionMethod};
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use vw_api_transport::TenantScope;

const CHILD: &str = "SHIJU_CODEX_DEVICE_TEST_CHILD";
pub(super) const OAUTH_FIXTURE: &str = "SHIJU_CODEX_DEVICE_TEST_OAUTH";
const TEST: &str = "model_connection_codex_device_gateway_lifecycle";
const METHOD: &str = "codex-device-code";

#[tokio::test]
async fn model_connection_codex_device_gateway_lifecycle() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let (upstream, _server) = serve(upstream()).await;
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(60),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_MODELS_URL", format!("http://{upstream}"))
                .env(OAUTH_FIXTURE, upstream.to_string())
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated Codex device test timed out")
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
    let router = crate::gateway::api::handlers::provider::router::<()>();
    let (gateway, _server) = serve(router.clone().layer(Extension(tenant.clone()))).await;
    let other = TenantScope::new("codex-fixture", "other").unwrap();
    let (other, _other_server) = serve(router.layer(Extension(other))).await;
    let client =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
    let gateway = format!("http://{gateway}/provider");
    let methods: Vec<ProviderConnectionMethod> =
        checked(client.get(format!("{gateway}/connection-methods"))).await.json().await.unwrap();
    let method = methods
        .iter()
        .find(|m| m.method_id == METHOD && m.provider_id == "openai")
        .expect("OpenAI device authorization must appear on the ordinary connection page");

    let start = || async {
        let response = checked(
            client
                .post(format!("{gateway}/connections"))
                .json(&json!({"method_id": METHOD, "provider_id": "openai", "input": {}})),
        )
        .await;
        assert_eq!(response.headers()["cache-control"], "no-store");
        let body = response.text().await.unwrap();
        assert!(!body.contains("private-grant"));
        let ProviderConnectResult::Pending {
            flow: ProviderConnectionFlow::Pending { flow_id, retry_after_seconds: 4, .. },
            challenge: Some(challenge),
        } = serde_json::from_str(&body).unwrap()
        else {
            panic!("expected a usable device challenge");
        };
        assert!(method.trusted_login_url(&challenge.verification_url).is_some());
        assert!(challenge.user_code.unwrap().starts_with("FIXTURE-"));
        flow_id
    };
    let flow_url = |id: &str| format!("{gateway}/connections/flows/{METHOD}/{id}");
    let successful = start().await;
    let denied = start().await;
    let expired = start().await;
    let cancelled = start().await;

    let url = flow_url(&successful);
    let foreign = client
        .get(format!("http://{other}/provider/connections/flows/{METHOD}/{successful}"))
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), StatusCode::NOT_FOUND);
    let foreign_cancel = client
        .delete(format!("http://{other}/provider/connections/flows/{METHOD}/{successful}"))
        .send()
        .await
        .unwrap();
    assert_eq!(foreign_cancel.status(), StatusCode::NOT_FOUND);
    let cancelled_url = flow_url(&cancelled);
    let cancellation = checked(client.delete(&cancelled_url))
        .await
        .json::<ProviderConnectionFlow>()
        .await
        .unwrap();
    assert_eq!(cancellation, ProviderConnectionFlow::Cancelled);
    assert_eq!(status(&client, &cancelled_url).await, ProviderConnectionFlow::Cancelled);
    assert!(matches!(
        status(&client, &url).await,
        ProviderConnectionFlow::Pending { retry_after_seconds: 4, .. }
    ));
    assert_eq!(
        checked(client.get(format!("{gateway}/connections"))).await.json::<Value>().await.unwrap(),
        json!([])
    );

    tokio::time::sleep(Duration::from_millis(4200)).await;
    assert!(matches!(
        status(&client, &url).await,
        ProviderConnectionFlow::Pending { retry_after_seconds: 4, .. }
    ));
    assert_eq!(status(&client, &flow_url(&denied)).await, ProviderConnectionFlow::Denied);
    assert_eq!(status(&client, &flow_url(&expired)).await, ProviderConnectionFlow::Expired);
    tokio::time::sleep(Duration::from_millis(4100)).await;
    assert!(matches!(
        status(&client, &url).await,
        ProviderConnectionFlow::Pending { retry_after_seconds: 9, .. }
    ));
    assert!(matches!(
        status(&client, &url).await,
        ProviderConnectionFlow::Pending { retry_after_seconds: 9, .. }
    ));
    tokio::time::sleep(Duration::from_millis(9100)).await;
    let ProviderConnectionFlow::Connected { connection } = status(&client, &url).await else {
        panic!("expected the authorized account to be published");
    };
    assert_eq!(connection.provider_id, "openai");
    assert_eq!(connection.method_id, METHOD);
    assert_eq!(
        status(&client, &url).await,
        ProviderConnectionFlow::Connected { connection: connection.clone() }
    );
    assert!(!connection.selected);
    let selection =
        checked(client.post(format!("{gateway}/connections/{}/select", connection.connection_id)))
            .await;
    assert!(selection.json::<model_types::ProviderConnectionSummary>().await.unwrap().selected);

    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move {
                let _ = crate::provider::provider::list().await.unwrap();
                let model = crate::provider::provider::get_model_for_connection(
                    "openai",
                    "fixture-codex",
                    &connection.connection_id,
                )
                .await
                .unwrap();
                assert_eq!(model.api.url, "https://chatgpt.com/backend-api/codex");
                assert_eq!(model.api.adapter, "openai-responses");
                let binding = model_transport::ConnectionRelayIdentity {
                    relay: crate::model_relay::RelayIdentity {
                        tenant,
                        project: agent_project::instance::project().unwrap().id.clone(),
                        session: "fixture:ordinary".into(),
                        provider: "openai".into(),
                        model: model.id.clone(),
                        generation: 0,
                    },
                    connection_id: connection.connection_id,
                    revision: model.connection().unwrap().revision.clone(),
                };
                let credential =
                    super::relay::credential(&binding, agent_project::instance::directory())
                        .await
                        .unwrap();
                let fixture = std::env::var(OAUTH_FIXTURE).unwrap().parse().unwrap();
                use model_transport::provider_transport::{ProviderTransport, with_loopback_codex};
                let transport = ProviderTransport::new().unwrap();
                let response = with_loopback_codex(
                    fixture,
                    transport.execute_bound(
                        &binding,
                        &model,
                        &credential,
                        "/v1/responses",
                        br#"{"model":"fixture-codex","input":"fixture prompt","stream":true}"#,
                        tokio_util::sync::CancellationToken::new(),
                    ),
                )
                .await
                .unwrap();
                let body = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
                let body = String::from_utf8_lossy(&body);
                assert!(body.contains("fixture reply") && body.contains("response.completed"));
            })
        }),
    )
    .await
    .unwrap();
}

async fn checked(request: reqwest::RequestBuilder) -> reqwest::Response {
    request.send().await.unwrap().error_for_status().unwrap()
}

async fn status(client: &reqwest::Client, url: &str) -> ProviderConnectionFlow {
    let response = checked(client.get(url)).await;
    assert_eq!(response.headers()["cache-control"], "no-store");
    let body = response.text().await.unwrap();
    assert!(!body.contains("private-grant") && !body.contains("FIXTURE-"));
    serde_json::from_str(&body).unwrap()
}

async fn serve(router: Router) -> (SocketAddr, tokio_util::task::AbortOnDropHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (address, tokio_util::task::AbortOnDropHandle::new(task))
}

fn upstream() -> Router {
    let issued = AtomicUsize::new(0);
    let polls = Arc::new(AtomicUsize::new(0));
    Router::new()
        .route("/api/accounts/deviceauth/usercode", post(move || {
            let number = issued.fetch_add(1, Ordering::SeqCst);
            async move {
                Json(json!({
                    "device_auth_id": format!("private-grant-{number}"),
                    "user_code": format!("FIXTURE-{number}"),
                    "interval": "1",
                    "expires_in": if number == 2 { 2 } else { 30 },
                }))
            }
        }))
        .route("/api/accounts/deviceauth/token", post(move |Json(body): Json<Value>| {
            let polls = polls.clone();
            async move {
                match body["device_auth_id"].as_str().unwrap() {
                    "private-grant-0" => match polls.fetch_add(1, Ordering::SeqCst) {
                        0 => StatusCode::NOT_FOUND.into_response(),
                        1 => (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error":"slow_down"}))).into_response(),
                        _ => Json(json!({"authorization_code":"fixture-code", "code_verifier":"fixture-verifier"})).into_response(),
                    },
                    "private-grant-1" => (StatusCode::FORBIDDEN, Json(json!({"error":{"code":"access_denied"}}))).into_response(),
                    _ => panic!("polling a cancelled or expired grant"),
                }
            }
        }))
        .route("/oauth/token", post(|| async {
            Json(json!({
                "access_token": access_token(),
                "refresh_token": "fixture-refresh",
                "id_token": jwt(json!({"sub":"fixture-user"})),
            }))
        }))
        .route(
            "/backend-api/codex/responses",
            post(|headers: HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers["authorization"], format!("Bearer {}", access_token()));
                assert_eq!(headers["chatgpt-account-id"], "fixture-workspace");
                assert!(!headers.contains_key("x-api-key"));
                assert_eq!(body["model"], "fixture-codex");
                assert_eq!(body["stream"], true);
                assert_eq!(body["store"], false);
                ([("content-type", "text/event-stream")], concat!(
                    "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_fixture\",\"object\":\"response\",\"status\":\"in_progress\"}}\n\n",
                    "data: {\"type\":\"response.output_text.delta\",\"delta\":\"fixture reply\"}\n\n",
                    "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_fixture\",\"object\":\"response\",\"status\":\"completed\",\"output\":[]}}\n\n",
                ))
            }),
        )
        .route("/api.json", get(|| async { Json(json!({})) }))
        .route("/experimental/v2.0/providers/openai-codex.json", get(|| async {
            Json(json!({"id":"openai-codex","models":{"fixture-codex":{
                "id":"fixture-codex","type":"chat","name":"Fixture Codex",
                "limit":{"context":32000,"output":4096}
            }}}))
        }))
}

fn access_token() -> String {
    jwt(json!({
        "exp": 4_102_444_800_u64,
        "https://api.openai.com/auth":{"chatgpt_account_id":"fixture-workspace"},
    }))
}

fn jwt(claims: Value) -> String {
    format!(
        "{}.{}.fixture-signature",
        URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256"}"#),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    )
}
