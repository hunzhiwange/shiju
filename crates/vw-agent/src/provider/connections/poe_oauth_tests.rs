use axum::{
    Extension,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Request, StatusCode},
};
use std::net::SocketAddr;
use tower::ServiceExt;
use vw_api_transport::TenantScope;

#[tokio::test]
async fn model_connection_poe_oauth_requires_a_local_browser() {
    let home = tempfile::tempdir().unwrap();
    let database = agent_database::GlobalDatabase::for_home(home.path()).unwrap();
    let app = crate::gateway::api::handlers::provider::router::<()>()
        .layer(Extension(TenantScope::default()))
        .layer(Extension(database))
        .layer(Extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4343)))));
    let response = app
        .oneshot(
            Request::post("/provider/connections")
                .header("content-type", "application/json")
                .header("x-directory", home.path().to_str().unwrap())
                .body(Body::from(r#"{"provider_id":"poe","method_id":"poe-browser"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert!(String::from_utf8_lossy(&body).contains("Poe browser login requires"));
}

use axum::{
    Form, Json, Router,
    http::{HeaderMap, Method},
    response::IntoResponse,
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use model_types::{
    ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionMethod,
    ProviderConnectionSummary,
};
use reqwest::{Client, Url};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, time::Duration};
use tokio_util::task::AbortOnDropHandle;

const CHILD: &str = "SHIJU_POE_OAUTH_TEST_CHILD";
const TEST: &str = "model_connection_poe_oauth_gateway_lifecycle";
const MANUAL: &str = "manual-poe-fixture-key";
const BROWSER: &str = "browser-poe-fixture-key";
const CLIENT: &str = "client_shiju_fixture";
const SSE: &str = concat!(
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
    "data: [DONE]\n\n"
);

#[tokio::test]
async fn model_connection_poe_oauth_gateway_lifecycle() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env("SHIJU_POE_OAUTH_CLIENT_ID", CLIENT)
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated Poe gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let (grants, mut issued) = tokio::sync::mpsc::unbounded_channel();
    let (requests, mut received) = tokio::sync::mpsc::unbounded_channel();
    let model_requests = requests.clone();
    let upstream = Router::new()
        .route(
            "/token",
            post(move |Form(form): Form<HashMap<String, String>>| {
                let grants = grants.clone();
                async move {
                    let expires = match form["code"].as_str() {
                        "authorized" => 3600,
                        "expired" => 0,
                        _ => panic!("unexpected grant"),
                    };
                    grants.send(form).unwrap();
                    Json(json!({"api_key": BROWSER, "api_key_expires_in": expires}))
                }
            }),
        )
        .route(
            "/v1/models",
            get(move |headers: HeaderMap| {
                let requests = model_requests.clone();
                async move {
                    requests.send((Method::GET, headers["authorization"].clone())).unwrap();
                    Json(json!({"data":[{"id":"fixture-model"}]}))
                }
            }),
        )
        .route(
            "/v1/chat/completions",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let requests = requests.clone();
                async move {
                    assert_eq!(body["model"], "fixture-model");
                    assert_eq!(body["stream"], true);
                    requests.send((Method::POST, headers["authorization"].clone())).unwrap();
                    ([("content-type", "text/event-stream")], SSE).into_response()
                }
            }),
        );
    let (upstream, _upstream) = serve(upstream).await;
    super::poe_oauth::set_test_origin(upstream.clone());
    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers":{"poe":{"api":format!("{upstream}/v1"),"adapter":"openai-compatible"}}}),
    )
    .await
    .unwrap();
    let (gateway, _gateway) = serve(
        crate::gateway::api::handlers::provider::router::<()>().layer(Extension(tenant.clone())),
    )
    .await;

    let client = Client::builder().no_proxy().timeout(Duration::from_secs(10)).build().unwrap();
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
    for method in ["api-key", "poe-browser"] {
        assert!(methods.iter().any(|m| m.provider_id == "poe" && m.method_id == method));
    }

    let connections = format!("{gateway}/provider/connections");
    let ProviderConnectResult::Connected { connection: manual } = client
        .post(&connections)
        .json(&json!({"provider_id":"poe","method_id":"api-key","input":{"key":MANUAL}}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
    else {
        panic!("manual key was not saved")
    };
    let (browser, authorization) = authorize(&client, &connections, "authorized").await;
    assert_ne!(manual.connection_id, browser.connection_id);
    assert_eq!(browser.account_provider.as_deref(), Some("poe"));
    assert_eq!(browser.billing_unit.as_deref(), Some("points"));
    assert_eq!(browser.inference_available, Some(true));

    for (connection, key) in [(&manual, MANUAL), (&browser, BROWSER)] {
        client
            .post(format!("{connections}/{}/select", connection.connection_id))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        stream(&tenant, &connection.connection_id).await;
        for method in [Method::GET, Method::POST] {
            let (actual, bearer) = received.try_recv().unwrap();
            assert_eq!(actual, method);
            assert_eq!(bearer.to_str().unwrap(), format!("Bearer {key}"));
        }
    }
    verify_exchange(&issued.try_recv().unwrap(), &authorization, "authorized");

    let (expired, authorization) = authorize(&client, &connections, "expired").await;
    verify_exchange(&issued.try_recv().unwrap(), &authorization, "expired");
    assert_eq!(browser.connection_id, expired.connection_id);
    assert_eq!(expired.inference_available, Some(false));
    assert!(expired.selected);
    let listed: Vec<ProviderConnectionSummary> =
        client.get(&connections).send().await.unwrap().json().await.unwrap();
    assert!(
        listed.iter().any(|row| row.connection_id == expired.connection_id
            && row.inference_available == Some(false))
    );
    let rejected = client
        .post(format!("{connections}/{}/select", expired.connection_id))
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::UNAUTHORIZED);
    assert!(rejected.text().await.unwrap().contains("Log in with Poe again"));
    assert!(received.try_recv().is_err());
}

async fn authorize(
    client: &Client,
    connections: &str,
    code: &str,
) -> (ProviderConnectionSummary, HashMap<String, String>) {
    let ProviderConnectResult::Pending {
        flow: ProviderConnectionFlow::Pending { flow_id, .. },
        challenge: Some(challenge),
    } = client
        .post(connections)
        .json(&json!({"provider_id":"poe","method_id":"poe-browser"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
    else {
        panic!("browser authorization did not start")
    };
    let verification = Url::parse(&challenge.verification_url).unwrap();
    assert_eq!(verification.origin().ascii_serialization(), "https://poe.com");
    assert_eq!(verification.path(), "/oauth/authorize");
    let params: HashMap<String, String> = verification.query_pairs().into_owned().collect();
    assert_eq!(params["scope"], "apikey:create");
    assert_eq!(params["response_type"], "code");
    assert_eq!(params["code_challenge_method"], "S256");
    assert_eq!(params["client_id"], CLIENT);

    let mut callback = Url::parse(&params["redirect_uri"]).unwrap();
    callback.query_pairs_mut().extend_pairs([
        ("state", params["state"].as_str()),
        ("code", code),
        ("iss", "https://other.invalid"),
    ]);
    assert_eq!(
        client.get(callback.clone()).send().await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    callback.query_pairs_mut().clear().extend_pairs([("state", "wrong"), ("code", code)]);
    assert_eq!(
        client.get(callback.clone()).send().await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    callback
        .query_pairs_mut()
        .clear()
        .extend_pairs([("state", params["state"].as_str()), ("code", code)]);
    client.get(callback).send().await.unwrap().error_for_status().unwrap();

    let flow = format!("{connections}/flows/poe-browser/{flow_id}");
    let other = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    let foreign = client
        .get(&flow)
        .header("x-directory", other.path().to_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), StatusCode::NOT_FOUND);

    let connected = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let response = client
                .get(&flow)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .text()
                .await
                .unwrap();
            assert!(!response.contains(BROWSER));
            match serde_json::from_str::<ProviderConnectionFlow>(&response).unwrap() {
                ProviderConnectionFlow::Connected { connection } => break connection,
                ProviderConnectionFlow::Pending { .. } => {
                    tokio::time::sleep(Duration::from_millis(25)).await
                }
                other => panic!("unexpected authorization status {other:?}"),
            }
        }
    })
    .await
    .unwrap();
    (connected, params)
}

fn verify_exchange(form: &HashMap<String, String>, params: &HashMap<String, String>, code: &str) {
    assert_eq!(form["code"], code);
    assert_eq!(form["grant_type"], "authorization_code");
    assert_eq!(form["client_id"], CLIENT);
    assert_eq!(form["redirect_uri"], params["redirect_uri"]);
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes())),
        params["code_challenge"]
    );
}

async fn stream(tenant: &TenantScope, connection_id: &str) {
    let connection_id = connection_id.to_owned();
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move {
                crate::provider::provider::list().await.unwrap();
                let model = crate::provider::provider::get_model_for_connection(
                    "poe",
                    "fixture-model",
                    &connection_id,
                )
                .await
                .unwrap();
                let (tokens, mut received) = tokio::sync::mpsc::unbounded_channel();
                crate::session::llm::stream(
                    super::manual_key_tests::stream_input(model),
                    move |event| {
                        if let llm_runtime::StreamEvent::Delta(text) = event {
                            tokens.send(text).unwrap();
                        }
                    },
                )
                .await
                .unwrap();
                assert_eq!(received.try_recv().unwrap(), "verified");
            })
        }),
    )
    .await
    .unwrap();
}

async fn serve(router: Router) -> (String, AbortOnDropHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .unwrap();
    });
    (base, AbortOnDropHandle::new(task))
}
