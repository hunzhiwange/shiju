use axum::{
    Extension,
    body::Body,
    extract::ConnectInfo,
    http::{Request, StatusCode},
};
use std::net::SocketAddr;
use tower::ServiceExt;
use vw_api_transport::TenantScope;

#[tokio::test]
async fn model_connection_digitalocean_oauth_requires_local_browser() {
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
                .body(Body::from(
                    r#"{"provider_id":"digitalocean","method_id":"digitalocean-browser"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
}

use axum::{
    Form, Json, Router,
    http::HeaderMap,
    response::IntoResponse,
    routing::{delete, get, post},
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

const CHILD: &str = "SHIJU_DIGITALOCEAN_OAUTH_TEST_CHILD";
const TEST: &str = "model_connection_digitalocean_oauth_gateway_lifecycle";
const MANUAL: &str = "dop_v1_fixture-key";
const CLIENT: &str = "client_shiju_fixture";
const MANAGEMENT: &str = "fixture-registration-token";
const SSE: &str = concat!(
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
    "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"fixture-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
    "data: [DONE]\n\n"
);

#[tokio::test]
async fn model_connection_digitalocean_oauth_gateway_lifecycle() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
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
        .expect("isolated DigitalOcean gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let (sent, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let registration = sent.clone();
    let exchange = sent.clone();
    let inference = sent.clone();
    let revoke = sent.clone();
    let upstream = Router::new()
        .route(
            "/v1/oauth/register",
            post(move |Json(body): Json<Value>| {
                let registration = registration.clone();
                async move {
                    assert_eq!(body["client_name"], "ShiJu");
                    assert_eq!(body["token_endpoint_auth_method"], "none");
                    assert_eq!(body["grant_types"], json!(["authorization_code", "refresh_token"]));
                    registration.send(("register", body)).unwrap();
                    (
                        StatusCode::CREATED,
                        Json(json!({"client_id": CLIENT, "registration_access_token": MANAGEMENT})),
                    )
                }
            }),
        )
        .route(
            "/v1/oauth/token",
            post(move |Form(form): Form<HashMap<String, String>>| {
                let exchange = exchange.clone();
                async move {
                    assert_eq!(form["client_id"], CLIENT);
                    let (access, team, expires) = match form["grant_type"].as_str() {
                        "authorization_code" if form["code"] == "team-a" => ("initial-a", 1, 1),
                        "authorization_code" if form["code"] == "team-b" => ("access-b", 2, 3600),
                        "refresh_token" if form["refresh_token"] == "refresh-initial-a" => {
                            ("access-a", 1, 3600)
                        }
                        _ => panic!("unexpected grant"),
                    };
                    exchange.send(("exchange", json!(form))).unwrap();
                    Json(json!({
                        "access_token": access,
                        "refresh_token": format!("refresh-{access}"),
                        "expires_in": expires,
                        "scope": "genai:read inference:query",
                        "token_type": "Bearer",
                        "info": {
                            "uuid": "00000000-0000-0000-0000-000000000001",
                            "team_uuid": format!("00000000-0000-0000-0001-{team:012}"),
                        }
                    }))
                }
            }),
        )
        .route(
            "/v1/oauth/revoke",
            post(move |headers: HeaderMap, Form(form): Form<HashMap<String, String>>| {
                let revoke = revoke.clone();
                async move {
                    assert_eq!(bearer(&headers), form["token"]);
                    revoke.send(("revoke", json!(form["token"]))).unwrap();
                    Json(json!({}))
                }
            }),
        )
        .route(
            &format!("/v1/oauth/register/{CLIENT}"),
            delete(move |headers: HeaderMap| {
                let sent = sent.clone();
                async move {
                    assert_eq!(bearer(&headers), MANAGEMENT);
                    sent.send(("delete", Value::Null)).unwrap();
                    StatusCode::NO_CONTENT
                }
            }),
        )
        .route(
            "/v2/gen-ai/models/routers",
            get(|headers: HeaderMap| async move {
                let name = match bearer(&headers) {
                    "access-a" => "account-a",
                    "access-b" => "account-b",
                    _ => panic!("unexpected Router credentials"),
                };
                Json(json!({"model_routers":[{"name": name}], "meta": {"total": 1}}))
            }),
        )
        .route(
            "/v1/models",
            get(|headers: HeaderMap| async move {
                let mut models = vec![json!({"id":"fixture-model"})];
                match bearer(&headers) {
                    MANUAL => (),
                    "access-a" | "access-b" => models.push(json!({"id":"router:unlisted"})),
                    _ => panic!("unexpected discovery credentials"),
                }
                Json(json!({"data": models}))
            }),
        )
        .route(
            "/v1/chat/completions",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let inference = inference.clone();
                async move {
                    assert_eq!(body["stream"], true);
                    let key = bearer(&headers);
                    let model = match key {
                        MANUAL => "fixture-model",
                        "access-a" => "router:account-a",
                        "access-b" => "router:account-b",
                        _ => panic!("unexpected inference credentials"),
                    };
                    assert_eq!(body["model"], model);
                    inference.send(("inference", json!(key))).unwrap();
                    ([("content-type", "text/event-stream")], SSE).into_response()
                }
            }),
        );
    let (upstream, _upstream) = serve(upstream).await;
    super::digitalocean_oauth::set_test_origin(upstream.clone());
    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers":{"digitalocean":{
            "api":format!("{upstream}/v1"), "adapter":"openai-compatible"
        }}}),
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
    for method in ["api-key", "digitalocean-browser"] {
        assert!(methods.iter().any(|m| m.provider_id == "digitalocean" && m.method_id == method));
    }

    let connections = format!("{gateway}/provider/connections");
    let ProviderConnectResult::Connected { connection: manual } = client
        .post(&connections)
        .json(&json!({"provider_id":"digitalocean","method_id":"api-key","input":{"key":MANUAL}}))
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
    select(&client, &connections, &manual.connection_id).await;
    stream(&tenant, &manual.connection_id, "fixture-model").await;
    expect_request(&mut requests, "inference", json!(MANUAL));

    let account_a = authorize(&client, &connections, &upstream, "team-a", &mut requests).await;
    assert_ne!(account_a.connection_id, manual.connection_id);
    select(&client, &connections, &account_a.connection_id).await;
    stream(&tenant, &account_a.connection_id, "router:account-a").await;
    let (operation, form) = requests.try_recv().unwrap();
    assert_eq!(operation, "exchange");
    assert_eq!(form["grant_type"], "refresh_token");
    expect_request(&mut requests, "inference", json!("access-a"));
    assert_unavailable(&tenant, &account_a.connection_id, "router:unlisted").await;

    let account_b = authorize(&client, &connections, &upstream, "team-b", &mut requests).await;
    assert_ne!(account_a.connection_id, account_b.connection_id);
    select(&client, &connections, &account_b.connection_id).await;
    stream(&tenant, &account_b.connection_id, "router:account-b").await;
    expect_request(&mut requests, "inference", json!("access-b"));
    assert_unavailable(&tenant, &account_a.connection_id, "router:account-a").await;
    assert_unavailable(&tenant, &account_b.connection_id, "router:account-a").await;

    client
        .delete(format!("{connections}/{}", account_b.connection_id))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    expect_request(&mut requests, "revoke", json!("access-b"));
    expect_request(&mut requests, "delete", Value::Null);
    assert_unavailable(&tenant, &account_b.connection_id, "router:account-b").await;
    assert!(requests.try_recv().is_err());
}

fn bearer(headers: &HeaderMap) -> &str {
    headers["authorization"].to_str().unwrap().strip_prefix("Bearer ").unwrap()
}

fn expect_request(
    requests: &mut tokio::sync::mpsc::UnboundedReceiver<(&'static str, Value)>,
    operation: &'static str,
    body: Value,
) {
    assert_eq!(requests.try_recv().unwrap(), (operation, body));
}

async fn authorize(
    client: &Client,
    connections: &str,
    upstream: &str,
    code: &str,
    requests: &mut tokio::sync::mpsc::UnboundedReceiver<(&'static str, Value)>,
) -> ProviderConnectionSummary {
    let ProviderConnectResult::Pending {
        flow: ProviderConnectionFlow::Pending { flow_id, .. },
        challenge: Some(challenge),
    } = client
        .post(connections)
        .json(&json!({"provider_id":"digitalocean","method_id":"digitalocean-browser"}))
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
    let (operation, registration) = requests.try_recv().unwrap();
    assert_eq!(operation, "register");
    let verification = Url::parse(&challenge.verification_url).unwrap();
    assert_eq!(verification.origin().ascii_serialization(), upstream);
    assert_eq!(verification.path(), "/v1/oauth/authorize");
    let params: HashMap<String, String> = verification.query_pairs().into_owned().collect();
    assert_eq!(params["scope"], "genai:read inference:query");
    assert_eq!(params["response_type"], "code");
    assert_eq!(params["code_challenge_method"], "S256");
    assert_eq!(params["client_id"], CLIENT);
    assert_eq!(registration["redirect_uris"], json!([params["redirect_uri"]]));

    let mut callback = Url::parse(&params["redirect_uri"]).unwrap();
    callback.query_pairs_mut().extend_pairs([("state", "wrong"), ("code", code)]);
    assert_eq!(
        client.get(callback.clone()).send().await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
    assert!(requests.try_recv().is_err());
    callback
        .query_pairs_mut()
        .clear()
        .extend_pairs([("state", params["state"].as_str()), ("code", code)]);
    client.get(callback).send().await.unwrap().error_for_status().unwrap();

    let flow = format!("{connections}/flows/digitalocean-browser/{flow_id}");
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
            let text = client
                .get(&flow)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .text()
                .await
                .unwrap();
            assert!(!text.contains("refresh-"));
            assert!(!text.contains(MANAGEMENT));
            match serde_json::from_str::<ProviderConnectionFlow>(&text).unwrap() {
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

    let (operation, form) = requests.try_recv().unwrap();
    assert_eq!(operation, "exchange");
    assert_eq!(form["grant_type"], "authorization_code");
    assert_eq!(form["code"], code);
    assert_eq!(form["redirect_uri"], params["redirect_uri"]);
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_str().unwrap().as_bytes())),
        params["code_challenge"]
    );
    connected
}

async fn select(client: &Client, connections: &str, connection_id: &str) {
    client
        .post(format!("{connections}/{connection_id}/select"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
}

async fn assert_unavailable(tenant: &TenantScope, connection_id: &str, model_id: &str) {
    let connection_id = connection_id.to_owned();
    let model_id = model_id.to_owned();
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move {
                crate::provider::provider::list().await.unwrap();
                assert!(
                    crate::provider::provider::get_model_for_connection(
                        "digitalocean",
                        &model_id,
                        &connection_id
                    )
                    .await
                    .is_err()
                );
            })
        }),
    )
    .await
    .unwrap();
}

async fn stream(tenant: &TenantScope, connection_id: &str, model_id: &str) {
    let connection_id = connection_id.to_owned();
    let model_id = model_id.to_owned();
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move {
                crate::provider::provider::list().await.unwrap();
                let model = crate::provider::provider::get_model_for_connection(
                    "digitalocean",
                    &model_id,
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
