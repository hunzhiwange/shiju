//! Isolated evidence for connection revocation below VT Code release discovery.
use super::Gateway;
use crate::{
    model_relay::{RelayBinding, RelayServer, managed_model_backend},
    project::instance,
    provider::provider,
    session::ui_store::with_tenant_scope,
};
use axum::{
    Json, Router,
    extract::Request,
    http::{Method, StatusCode},
    response::IntoResponse,
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::io::AsyncWriteExt;
use tokio_util::task::AbortOnDropHandle;
use vw_api_transport::TenantScope;

const PROVIDER: &str = "vtcode-linux-fixture";
const MODEL: &str = "deepseek-v4.1-flash-1017";
const KEY: &str = "vtcode-private-connection-fixture";
const MARKER: &str = "VTCODE_GATEWAY_RELAY_VERIFIED";

async fn native_probe(
    candidate: &Path,
    launcher: &Path,
    socket: &Path,
    root: &Path,
    token: &str,
) -> Value {
    let mut process = tokio::process::Command::new("python3")
        .args(["-B", "-m", "acp_skill_coexistence.vtcode_linux_reviewed", "binding-candidate"])
        .args([candidate, launcher, socket, root])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("PYTHONPATH", PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts"))
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = process.stdin.take().unwrap();
    stdin.write_all(token.as_bytes()).await.unwrap();
    drop(stdin);
    let output = tokio::time::timeout(Duration::from_secs(75), process.wait_with_output())
        .await
        .expect("sandboxed candidate probe timed out")
        .unwrap();
    let native: Value =
        serde_json::from_slice(&output.stdout).expect("candidate probe returned no evidence");
    assert!(output.status.success(), "candidate probe failed: {native}");
    native
}

pub async fn vtcode_linux_arm64_gateway_binding_revocation() {
    let root = std::env::current_dir().unwrap();
    let locator = |name| PathBuf::from(std::env::var_os(name).expect("missing private test input"));
    assert_eq!(locator("VIBEWINDOW_TEST_ROOT"), root);
    assert_eq!(locator("HOME"), root.join("home"));
    assert_eq!(locator("TMPDIR"), root.join("tmp"));
    assert_eq!(locator("VIBEWINDOW_CONFIG_DIR"), root.join("config"));
    let candidate = locator("SHIJU_VTCODE_TEST_CANDIDATE");
    let launcher = locator("SHIJU_VTCODE_TEST_LAUNCHER");

    let requests = Arc::new(AtomicUsize::new(0));
    let chat_posts = Arc::new(AtomicUsize::new(0));
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = upstream.local_addr().unwrap();
    let (total, posts) = (requests.clone(), chat_posts.clone());
    let router = Router::new().fallback(move |request: Request| {
        let (total, posts) = (total.clone(), posts.clone());
        async move {
            total.fetch_add(1, Ordering::SeqCst);
            if request.headers().get("authorization").and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer ")) != Some(KEY)
            {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            match (request.method().clone(), request.uri().path()) {
                (Method::GET, "/v1/models") => Json(json!({"data":[{"id":MODEL}]})).into_response(),
                (Method::POST, "/v1/chat/completions") => {
                    let bytes = axum::body::to_bytes(request.into_body(), 4 * 1024 * 1024).await.unwrap();
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(body["stream"], false);
                    assert_eq!(body["model"], MODEL);
                    posts.fetch_add(1, Ordering::SeqCst);
                    Json(json!({"id":"vtcode-fixture","object":"chat.completion","model":MODEL,
                        "choices":[{"index":0,"message":{"role":"assistant","content":MARKER},"finish_reason":"stop"}]}))
                        .into_response()
                }
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
    });
    let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(upstream, router).await.unwrap();
    }));

    let tenant = TenantScope::default();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"providers": {PROVIDER: {
            "api": format!("http://{address}/v1"), "adapter": "openai-compatible",
            "models": {MODEL: {"status":"active", "tool_call":true,
                "limit":{"context":100000,"output":1024}}}
        }}}),
    )
    .await
    .unwrap();
    let gateway = Gateway::start(tenant.clone()).await;
    let connection = gateway.connect(PROVIDER, "api-key", json!({"key":KEY})).await;
    let id = connection.connection_id;
    assert_eq!(gateway.select(&id).await.0, StatusCode::OK);

    // Start below release discovery. The production connection transport and
    // request-owned relay are real, and no gate is overridden by the test.
    with_tenant_scope(tenant.clone(), instance::provide(root.clone(), None, move || Box::pin(async move {
        let _ = provider::list().await.unwrap();
        let model = provider::get_model_for_connection(PROVIDER, MODEL, &id).await.unwrap();
        assert_eq!(model.connection().unwrap().id, id);
        let project = instance::project().unwrap();
        let identity = llm_runtime::acp::model_source::launch_identity(
            tenant, project.id.clone(), "vtcode", &model, "vtcode-acceptance",
        );
        let binding = RelayBinding::for_prompt(identity).unwrap();
        let backend = managed_model_backend(&model, binding.identity(), Some(model_protocols::ModelProtocol::Chat))
            .await.unwrap();
        let context = instance::Context { directory: instance::directory(), worktree: instance::worktree(), project };
        let relay: model_relay_http::RelayServer = RelayServer::start_vtcode_unix(
            binding.clone(), backend, context, Router::new(), Vec::new(),
        ).await.unwrap().into();
        let socket = relay.unix_socket().unwrap().to_owned();
        let native = native_probe(&candidate, &launcher, &socket, &root, binding.bearer_token()).await;
        assert_eq!(chat_posts.load(Ordering::SeqCst), 1);
        let client = reqwest::Client::builder().no_proxy().unix_socket(socket.clone())
            .timeout(Duration::from_secs(15)).build().unwrap();
        let replay = || client.post("http://127.0.0.1:1/v1/chat/completions")
            .bearer_auth(binding.bearer_token())
            .json(&json!({"model":MODEL,"stream":false,"messages":[{"role":"user","content":"connection control"}]}));
        let admitted = replay().send().await.unwrap();
        assert_eq!(admitted.status(), StatusCode::OK);
        assert_eq!(admitted.json::<Value>().await.unwrap()["choices"][0]["message"]["content"], MARKER);
        assert_eq!(chat_posts.load(Ordering::SeqCst), 2);

        let uri = format!("/provider/connections/{id}");
        let delete = gateway.send(Method::DELETE, &uri).send().await.unwrap().status();
        assert!(delete.is_success(), "connection deletion returned {delete}");
        assert!(binding.accepts(binding.bearer_token(), binding.identity()) && socket.exists());
        let before = requests.load(Ordering::SeqCst);
        let denied = replay().send().await.unwrap().status();
        let forwarded = requests.load(Ordering::SeqCst) - before;
        assert!(matches!(denied, StatusCode::FORBIDDEN | StatusCode::CONFLICT), "revoked relay returned {denied}");
        assert_eq!(forwarded, 0, "revoked request reached upstream");
        relay.shutdown().await.unwrap();
        assert!(!socket.parent().unwrap().exists());
        println!("VTCODE_BINDING_EVIDENCE {}", json!({"native":native,
            "pre_delete_chat_posts":2, "connection_delete_status":delete.as_u16(), "revoked_relay_status":denied.as_u16(),
            "revoked_upstream_calls":forwarded, "relay_directory_removed":true,
            "binding_accepted_token_after_delete":true}));
    }))).await.unwrap();
}
