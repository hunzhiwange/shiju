use super::METHODS;

#[test]
fn model_connection_snowflake_pat_requires_account_scope() {
    let method = METHODS
        .iter()
        .find(|method| method.id == "snowflake-pat")
        .expect("Snowflake PAT / Bearer must be discovered as its own connection method");
    assert!(method.fields.iter().any(|(id, _, secret)| *id == "account" && !secret));
    assert!(method.fields.iter().any(|(id, _, secret)| *id == "key" && *secret));
}

use axum::{
    Extension, Json, Router,
    body::{Body, to_bytes},
    extract::Request,
    http::StatusCode,
    response::IntoResponse,
    routing::any,
};
use model_types::{ProviderConnectResult, ProviderConnectionSummary};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio_util::task::AbortOnDropHandle;
use tower::ServiceExt;
use vw_api_transport::TenantScope;

const CHILD: &str = "SHIJU_SNOWFLAKE_PAT_TEST_CHILD";
const TEST: &str = "model_connection_snowflake_pat_gateway_account_and_protocol";
const ALPHA: &str = "org-alpha";
const BETA: &str = "org-beta";
const ALPHA_MODEL: &str = "openai-gpt-5";
const BETA_MODEL: &str = "openai-gpt-5-mini";
const ALPHA_TOKEN: &str = "fixture-alpha-pat";
const BETA_TOKEN: &str = "fixture-beta-bearer";

#[tokio::test]
async fn model_connection_snowflake_pat_gateway_account_and_protocol() {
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
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated Snowflake gateway test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let expired = Arc::new(AtomicBool::new(false));
    let (sent, mut observed) = tokio::sync::mpsc::unbounded_channel();
    let state = expired.clone();
    let upstream = Router::new().fallback(any(move |request: Request| {
        let state = state.clone();
        let sent = sent.clone();
        async move {
            let (account, operation) = request.uri().path().trim_start_matches('/').split_once('/').unwrap();
            let (token, model) = match account {
                ALPHA => (ALPHA_TOKEN, ALPHA_MODEL),
                BETA => (BETA_TOKEN, BETA_MODEL),
                _ => panic!("Cortex request used an unbound account"),
            };
            let authorization = request.headers()["authorization"].to_str().unwrap();
            sent.send((account.to_owned(), operation.to_owned(), authorization == format!("Bearer {token}"))).unwrap();
            if authorization != format!("Bearer {token}") || (account == ALPHA && state.load(Ordering::Relaxed)) {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            assert!(!request.headers().contains_key("x-snowflake-authorization-token-type"));
            match operation {
                "api/v2/cortex/models" => Json(json!({"models":[model]})).into_response(),
                "api/v2/cortex/v1/chat/completions" => {
                    let request: Value = serde_json::from_slice(&to_bytes(request.into_body(), 65536).await.unwrap()).unwrap();
                    assert_eq!(request["model"], model);
                    assert_eq!(request["stream"], true);
                    (
                        [("content-type", "text/event-stream")],
                        concat!(
                            "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"verified\"},\"finish_reason\":null}]}\n\n",
                            "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                            "data: [DONE]\n\n",
                        ),
                    ).into_response()
                }
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let _server = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    }));
    for account in [ALPHA, BETA] {
        super::snowflake_oauth::FIXTURES
            .lock()
            .unwrap()
            .insert(account.into(), format!("http://{address}/{account}/").parse().unwrap());
    }

    let tenant = TenantScope::default();
    let directory = std::env::current_dir().unwrap().to_str().unwrap().to_owned();
    let app =
        crate::gateway::api::handlers::provider::router::<()>().layer(Extension(tenant.clone()));
    let registration = |account: &str, key: &str| {
        json!({
            "provider_id":"snowflake-cortex", "method_id":"snowflake-pat",
            "input":{"account":account,"key":key}
        })
    };
    let mut missing = registration(ALPHA, ALPHA_TOKEN);
    missing["input"].as_object_mut().unwrap().remove("account");
    for body in [
        missing,
        registration("https://elsewhere.test", ALPHA_TOKEN),
        registration("org-alpha.snowflakecomputing.com@elsewhere.test", ALPHA_TOKEN),
    ] {
        assert_eq!(
            call(&app, &directory, "POST", "/provider/connections", Some(body)).await.0,
            StatusCode::BAD_REQUEST,
        );
    }
    assert!(observed.try_recv().is_err());

    let registry_scope = tenant.clone();
    let registry_directory = directory.clone();
    let browser = super::on_storage_thread(move || {
        let registry = super::chatgpt::open_registry(&registry_scope, &registry_directory)?;
        registry.store.save_snowflake_oauth(
            &registry.owner(),
            "separate-browser-account".into(),
            "fixture-browser-grant",
            false,
        )
    })
    .await
    .unwrap();

    let mut connections = Vec::new();
    for (account, token, model) in
        [(ALPHA, ALPHA_TOKEN, ALPHA_MODEL), (BETA, BETA_TOKEN, BETA_MODEL)]
    {
        let (status, body) = call(
            &app,
            &directory,
            "POST",
            "/provider/connections",
            Some(registration(&format!("https://{account}.snowflakecomputing.com/"), token)),
        )
        .await;
        assert!(status.is_success(), "{status} {body}");
        assert!(!body.contains(token));
        let ProviderConnectResult::Connected { connection } = serde_json::from_str(&body).unwrap()
        else {
            panic!("expected a saved Snowflake token");
        };
        assert_eq!(connection.account_scope.as_deref(), Some(account));
        select(&app, &directory, &connection.connection_id).await;
        exercise(&tenant, &connection.connection_id, model, None).await;
        connections.push(connection.connection_id);
    }

    let (status, body) = call(&app, &directory, "GET", "/provider/connections", None).await;
    assert!(status.is_success(), "{status} {body}");
    let saved: Vec<ProviderConnectionSummary> = serde_json::from_str(&body).unwrap();
    assert_eq!(saved.len(), 3);
    assert!(saved.iter().any(|connection| connection.connection_id == browser.connection_id));
    assert!(
        saved
            .iter()
            .any(|connection| connection.connection_id == connections[0] && !connection.selected)
    );

    select(&app, &directory, &connections[0]).await;
    expired.store(true, Ordering::Relaxed);
    let (status, _) = call(
        &app,
        &directory,
        "POST",
        "/provider/connections",
        Some(registration(ALPHA, ALPHA_TOKEN)),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    expired.store(false, Ordering::Relaxed);
    exercise(&tenant, &connections[0], ALPHA_MODEL, Some(expired.clone())).await;
    expired.store(false, Ordering::Relaxed);

    let (status, _) = call(
        &app,
        &directory,
        "DELETE",
        &format!("/provider/connections/{}", connections[0]),
        None,
    )
    .await;
    assert!(status.is_success());
    assert_eq!(
        call(
            &app,
            &directory,
            "POST",
            &format!("/provider/connections/{}/select", connections[0]),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND,
    );
    select(&app, &directory, &connections[1]).await;
    exercise(&tenant, &connections[1], BETA_MODEL, None).await;

    let mut generated = Vec::new();
    while let Ok((account, path, matched)) = observed.try_recv() {
        assert!(matched, "upstream account {account} received another account's token");
        if path.ends_with("chat/completions") {
            generated.push(account);
        }
    }
    assert_eq!(generated, [ALPHA, BETA, ALPHA, BETA]);
}

async fn exercise(
    tenant: &TenantScope,
    connection_id: &str,
    model_id: &str,
    expire_before_send: Option<Arc<AtomicBool>>,
) {
    let connection_id = connection_id.to_owned();
    let model_id = model_id.to_owned();
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(std::env::current_dir().unwrap(), None, move || {
            Box::pin(async move {
                use crate::provider::provider;
                provider::list().await.unwrap();
                let model = provider::get_model_for_connection(
                    "snowflake-cortex",
                    &model_id,
                    &connection_id,
                )
                .await
                .unwrap();
                let other_model = if model_id == ALPHA_MODEL { BETA_MODEL } else { ALPHA_MODEL };
                assert!(
                    provider::get_model_for_connection(
                        "snowflake-cortex",
                        other_model,
                        &connection_id
                    )
                    .await
                    .is_err()
                );
                let (tokens, mut received) = tokio::sync::mpsc::unbounded_channel();
                if let Some(expire) = &expire_before_send {
                    expire.store(true, Ordering::Relaxed);
                }
                let result = crate::session::llm::stream(
                    super::manual_key_tests::stream_input(model),
                    move |event| {
                        if let llm_runtime::StreamEvent::Delta(text) = event {
                            tokens.send(text).unwrap();
                        }
                    },
                )
                .await;
                if expire_before_send.is_some() {
                    assert!(
                        matches!(
                            result,
                            Err(llm_runtime::Error::Api(message_types::AssistantError::APIError {
                                status_code: Some(401),
                                ..
                            }))
                        ),
                        "{result:?}"
                    );
                } else {
                    result.unwrap();
                    assert_eq!(received.try_recv().unwrap(), "verified");
                }
            })
        }),
    )
    .await
    .unwrap();
}

async fn select(app: &Router, directory: &str, id: &str) {
    let (status, body) =
        call(app, directory, "POST", &format!("/provider/connections/{id}/select"), None).await;
    assert!(status.is_success(), "{status} {body}");
}

async fn call(
    app: &Router,
    directory: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("x-directory", directory)
                .header("content-type", "application/json")
                .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}
