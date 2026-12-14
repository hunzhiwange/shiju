use super::*;
use axum::{Router, body::Body, http::{Request, StatusCode, HeaderValue, header}, middleware::{from_fn, from_fn_with_state}, routing::{any, get}};
use tower::ServiceExt;
struct StaticProvider;

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Provider for StaticProvider {
    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        Ok("ok".to_string())
    }
}

fn auth_state(require_pairing: bool, paired_tokens: &[String]) -> AppState {
    AppState {
        config: Arc::new(Mutex::new(Config::default())),
        provider: Arc::new(StaticProvider),
        model: "test-model".to_string(),
        temperature: 0.0,
        pairing: Arc::new(PairingGuard::new(require_pairing, paired_tokens)),
        trust_forwarded_headers: false,
        rate_limiter: Arc::new(GatewayRateLimiter::new(100, 100, 100)),
        idempotency_store: Arc::new(IdempotencyStore::new(Duration::from_secs(300), 1000)),
        observer: Arc::new(observer_backends::NoopObserver),
        tools_registry: Arc::new(Vec::new()),
        tools_registry_exec: Arc::new(Vec::new()),
        multimodal: agent_config::runtime::MultimodalConfig::default(),
        max_iterations: 10,
        event_tx: tokio::sync::broadcast::channel(16).0,
        session_query_engines: Default::default(),
        hook_runtime: None,
        channels: Default::default(),
    }
}

fn auth_app(state: AppState) -> Router {
    Router::new()
        .route("/protected", any(|| async { StatusCode::CREATED }))
        .route("/v1/global/health", any(|| async { StatusCode::NO_CONTENT }))
        .route("/global/health", any(|| async { StatusCode::NO_CONTENT }))
        .route("/v1/global/health/", any(|| async { StatusCode::CREATED }))
        .route("/global/healthcheck", any(|| async { StatusCode::CREATED }))
        .with_state(state.clone())
        .layer(from_fn_with_state(state, skey_auth_middleware))
}

fn bearer_request(path: &str, token: &str) -> Request<Body> {
    let value = format!("Bearer {token}");
    Request::get(path)
        .header(header::AUTHORIZATION, HeaderValue::from_str(&value).unwrap())
        .body(Body::empty())
        .unwrap()
}

#[test]
fn workflow_chat_messages_path_matches_collection_and_application_routes() {
    assert!(is_workflow_chat_messages_path("/v1/workflow/applications/chat-messages"));
    assert!(is_workflow_chat_messages_path("/v1/workflow/applications/demo/chat-messages"));
    assert!(is_workflow_chat_messages_path(
        "/v1/workflow/applications/demo/sub-path/chat-messages"
    ));
}

#[test]
fn workflow_chat_messages_path_rejects_empty_or_partial_matches() {
    assert!(!is_workflow_chat_messages_path("/v1/workflow/applications//chat-messages"));
    assert!(!is_workflow_chat_messages_path("/v1/workflow/applications/   /chat-messages"));
    assert!(!is_workflow_chat_messages_path("/v1/workflow/applications/demo/chat-messages/extra"));
    assert!(!is_workflow_chat_messages_path("/v1/workflow/application/demo/chat-messages"));
}

#[test]
fn timeout_for_path_uses_extended_window_for_long_running_sse() {
    assert_eq!(
        request_timeout_for_path("/v1/workflow/applications/chat-messages"),
        Duration::from_secs(WORKFLOW_CHAT_MESSAGES_TIMEOUT_SECS)
    );
    assert_eq!(
        request_timeout_for_path("/v1/workflow/applications/demo/chat-messages"),
        Duration::from_secs(WORKFLOW_CHAT_MESSAGES_TIMEOUT_SECS)
    );
    assert_eq!(
        request_timeout_for_path("/v1/chat/stream"),
        Duration::from_secs(WORKFLOW_CHAT_MESSAGES_TIMEOUT_SECS)
    );
    assert_eq!(
        request_timeout_for_path("/v1/task-plan-run/stream"),
        Duration::from_secs(WORKFLOW_CHAT_MESSAGES_TIMEOUT_SECS)
    );
    assert_eq!(
        request_timeout_for_path("/v1/workflow/applications/demo/messages"),
        Duration::from_secs(REQUEST_TIMEOUT_SECS)
    );
}

#[tokio::test]
async fn request_timeout_middleware_returns_inner_response_before_deadline() {
    let app = Router::new()
        .route("/ok", get(|| async { StatusCode::CREATED }))
        .layer(from_fn(request_timeout_middleware));

    let response = app.oneshot(Request::get("/ok").body(Body::empty()).unwrap()).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test(start_paused = true)]
async fn request_timeout_middleware_returns_timeout_after_deadline() {
    let app = Router::new()
        .route(
            "/slow",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(REQUEST_TIMEOUT_SECS + 1)).await;
                StatusCode::OK
            }),
        )
        .layer(from_fn(request_timeout_middleware));

    let response = app.oneshot(Request::get("/slow").body(Body::empty()).unwrap()).await.unwrap();

    assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
}

#[tokio::test(start_paused = true)]
async fn git_and_worktree_requests_have_a_five_minute_deadline() {
    let app = Router::new()
        .fallback(|request: Request<Body>| async move {
            let wait = request.uri().query().unwrap().parse::<u64>().unwrap();
            tokio::time::sleep(Duration::from_secs(wait)).await;
            StatusCode::OK
        })
        .layer(from_fn(request_timeout_middleware));
    for (method, path, wait, expected) in [
        ("POST", "/v1/git/resolve", 299, StatusCode::OK),
        ("POST", "/v1/git/remote", 299, StatusCode::OK),
        ("POST", "/v1/git/remote", 301, StatusCode::REQUEST_TIMEOUT),
        ("POST", "/v1/git/command", 299, StatusCode::OK),
        ("POST", "/v1/git/commit", 299, StatusCode::OK),
        ("POST", "/v1/git/merge", 299, StatusCode::OK),
        ("POST", "/v1/git/repository", 299, StatusCode::OK),
        ("POST", "/v1/git/history/detail", 299, StatusCode::OK),
        ("GET", "/v1/projects/p/worktrees", 299, StatusCode::OK),
        ("POST", "/v1/projects/p/worktrees", 299, StatusCode::OK),
        ("POST", "/v1/projects/p/worktrees/w/reset", 299, StatusCode::OK),
        ("DELETE", "/v1/projects/p/git-worktrees/w", 299, StatusCode::OK),
        ("POST", "/v1/projects/p/managed-worktrees/w/retry-initialization", 299, StatusCode::OK),
        ("GET", "/v1/git/remote", 31, StatusCode::REQUEST_TIMEOUT),
        ("POST", "/v1/git/remote/extra", 31, StatusCode::REQUEST_TIMEOUT),
        ("POST", "/v1/projects/resolve", 31, StatusCode::REQUEST_TIMEOUT),
        ("GET", "/v1/projects/p/worktrees/w/extra", 31, StatusCode::REQUEST_TIMEOUT),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(format!("{path}?{wait}"))
            .body(Body::empty())
            .unwrap();
        let status = app.clone().oneshot(request).await.unwrap().status();
        assert_eq!(status, expected, "{method} {path} after {wait}s");
    }
}

#[tokio::test(start_paused = true)]
async fn task_draft_post_uses_its_own_bounded_deadline() {
    let path = "/v1/agent-scheduler/projects/demo/tasks/draft";
    let sibling = "/v1/agent-scheduler/projects/demo/tasks/tree";
    let slow = |request: Request<Body>| async move {
        let wait = request.uri().query().unwrap().parse::<u64>().unwrap();
        tokio::time::sleep(Duration::from_secs(wait)).await;
        StatusCode::OK
    };
    let app = Router::new()
        .route(path, any(slow))
        .route(sibling, any(slow))
        .layer(from_fn(request_timeout_middleware));
    for (method, path, wait, expected) in [
        ("POST", path, 31, StatusCode::OK),
        ("POST", path, 121, StatusCode::REQUEST_TIMEOUT),
        ("GET", path, 31, StatusCode::REQUEST_TIMEOUT),
        ("POST", sibling, 31, StatusCode::REQUEST_TIMEOUT),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(format!("{path}?{wait}"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), expected);
    }
}

#[tokio::test(start_paused = true)]
async fn request_timeout_middleware_preserves_workflow_response_past_default_deadline() {
    let app = Router::new()
        .route(
            "/v1/workflow/applications/demo/chat-messages",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(REQUEST_TIMEOUT_SECS + 1)).await;
                StatusCode::ACCEPTED
            }),
        )
        .layer(from_fn(request_timeout_middleware));

    let response = app
        .oneshot(
            Request::get("/v1/workflow/applications/demo/chat-messages")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::ACCEPTED);
}

#[tokio::test(start_paused = true)]
async fn request_timeout_middleware_times_out_workflow_after_extended_deadline() {
    let app = Router::new()
        .route(
            "/v1/workflow/applications/chat-messages",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(WORKFLOW_CHAT_MESSAGES_TIMEOUT_SECS + 1))
                    .await;
                StatusCode::OK
            }),
        )
        .layer(from_fn(request_timeout_middleware));

    let response = app
        .oneshot(
            Request::get("/v1/workflow/applications/chat-messages").body(Body::empty()).unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
}

#[test]
fn public_skey_auth_path_matches_only_global_health_routes() {
    assert!(is_public_skey_auth_path("/v1/global/health"));
    assert!(is_public_skey_auth_path("/global/health"));
    assert!(!is_public_skey_auth_path("/v1/health"));
    assert!(!is_public_skey_auth_path("/v1/global/health/"));
    assert!(!is_public_skey_auth_path("/global/healthcheck"));
}

#[tokio::test]
async fn skey_auth_middleware_allows_options_and_public_paths_without_token() {
    let state = auth_state(true, &[String::from("paired-token")]);
    let app = auth_app(state);

    let response = app
        .clone()
        .oneshot(Request::options("/protected").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let response = app
        .clone()
        .oneshot(Request::get("/v1/global/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response =
        app.oneshot(Request::get("/global/health").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn skey_auth_middleware_rejects_public_path_lookalikes_without_token() {
    let app = auth_app(auth_state(true, &[String::from("paired-token")]));

    for path in ["/v1/global/health/", "/global/healthcheck"] {
        let response =
            app.clone().oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[tokio::test]
async fn skey_auth_middleware_accepts_valid_skey() {
    let token = String::from("paired-token");
    let app = auth_app(auth_state(true, std::slice::from_ref(&token)));

    let response = app.oneshot(bearer_request("/protected", &token)).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn skey_auth_middleware_rejects_missing_or_invalid_skey() {
    let token = String::from("paired-token");
    let app = auth_app(auth_state(true, &[token]));

    let response =
        app.clone().oneshot(Request::get("/protected").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app.oneshot(bearer_request("/protected", "wrong-token")).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn acp_install_path_fallback_retains_legacy_deadline() {
    assert_eq!(request_timeout_for_path("/v1/desktop/acp-install/droid"), Duration::from_secs(310));
    for path in [
        "/v1/desktop/acp-install/",
        "/v1/desktop/acp-install/droid/extra",
        "/v1/desktop/acp-diagnostic/droid",
    ] {
        assert_eq!(request_timeout_for_path(path), Duration::from_secs(REQUEST_TIMEOUT_SECS));
    }
}

#[tokio::test(start_paused = true)]
async fn acp_install_post_waits_up_to_seven_days() {
    let install = |request: Request<Body>| async move {
        let wait = request.uri().query().unwrap().parse::<u64>().unwrap();
        tokio::time::sleep(Duration::from_secs(wait)).await;
        StatusCode::OK
    };
    let app = Router::new()
        .route("/v1/desktop/acp-install/{agent}", any(install))
        .layer(from_fn(request_timeout_middleware));
    let seven_days = 7 * 24 * 60 * 60;

    for agent in ["claude", "aionrs", "harn", "cortex-code"] {
        for (wait, expected) in [
            (seven_days - 1, StatusCode::OK),
            (seven_days + 1, StatusCode::REQUEST_TIMEOUT),
        ] {
            let request = Request::post(format!("/v1/desktop/acp-install/{agent}?{wait}"))
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), expected, "POST {agent} after {wait}s");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn acp_install_extended_timeout_excludes_instructions_cancellation_and_progress() {
    let install = |request: Request<Body>| async move {
        let wait = request.uri().query().unwrap().parse::<u64>().unwrap();
        tokio::time::sleep(Duration::from_secs(wait)).await;
        StatusCode::OK
    };
    let claude = "/v1/desktop/acp-install/claude";
    let progress = "/v1/desktop/acp-install/claude/progress";
    let app = Router::new()
        .route(claude, any(install))
        .route(progress, any(install))
        .layer(from_fn(request_timeout_middleware));

    for (method, path, wait) in [
        ("GET", claude, 311),
        ("DELETE", claude, 311),
        ("GET", progress, 31),
        ("POST", progress, 31),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(format!("{path}?{wait}"))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT, "{method} {path} after {wait}s");
    }
}

#[tokio::test(start_paused = true)]
async fn acp_installed_timeout_is_extended_only_for_the_exact_get_and_stays_bounded() {
    let verify = |request: Request<Body>| async move {
        let wait = request.uri().query().unwrap().parse::<u64>().unwrap();
        tokio::time::sleep(Duration::from_secs(wait)).await;
        StatusCode::OK
    };
    let installed = "/v1/global/config/acp/installed";
    let suffix = "/v1/global/config/acp/installed/extra";
    let defaults = "/v1/global/config/acp/defaults";
    let app = Router::new()
        .route(installed, any(verify))
        .route(suffix, any(verify))
        .route(defaults, any(verify))
        .layer(from_fn(request_timeout_middleware));

    for (method, path, wait, expected) in [
        ("GET", installed, 31, StatusCode::OK),
        ("GET", installed, 149, StatusCode::OK),
        ("GET", installed, 151, StatusCode::REQUEST_TIMEOUT),
        ("POST", installed, 31, StatusCode::REQUEST_TIMEOUT),
        ("GET", suffix, 31, StatusCode::REQUEST_TIMEOUT),
        ("GET", defaults, 31, StatusCode::REQUEST_TIMEOUT),
    ] {
        let response = app.clone().oneshot(
            Request::builder()
                .method(method)
                .uri(format!("{path}?{wait}"))
                .body(Body::empty())
                .unwrap(),
        ).await.unwrap();
        assert_eq!(response.status(), expected, "{method} {path} after {wait}s");
    }
}

#[test]
fn acp_model_source_path_does_not_change_the_path_only_default() {
    assert_eq!(
        request_timeout_for_path("/v1/session/s1/acp-model-source"),
        Duration::from_secs(REQUEST_TIMEOUT_SECS),
    );
}

#[tokio::test(start_paused = true)]
async fn acp_session_model_source_timeout_applies_only_to_the_versioned_put() {
    let verify = |request: Request<Body>| async move {
        let wait = request.uri().query().unwrap().parse::<u64>().unwrap();
        tokio::time::sleep(Duration::from_secs(wait)).await;
        StatusCode::OK
    };
    let selection = "/v1/session/s1/acp-model-source";
    let siblings = [
        "/session/s1/acp-model-source",
        "/v1/session/s1/acp-model-source/extra",
        "/v1/session/s1/fork/acp-model-source",
        "/v1/session/s1/acp-options",
        "/v1/acp-model-source/auggie",
    ];
    let mut app = Router::new().route(selection, any(verify));
    for path in siblings {
        app = app.route(path, any(verify));
    }
    let app = app.layer(from_fn(request_timeout_middleware));

    let request_cases = [
        ("PUT", selection, 32, StatusCode::OK),
        ("PUT", selection, 149, StatusCode::OK),
        ("PUT", selection, 151, StatusCode::REQUEST_TIMEOUT),
        ("GET", selection, 31, StatusCode::REQUEST_TIMEOUT),
        ("POST", selection, 31, StatusCode::REQUEST_TIMEOUT),
    ];
    for (method, path, wait, expected) in request_cases.into_iter().chain(
        siblings.into_iter().map(|path| ("PUT", path, 31, StatusCode::REQUEST_TIMEOUT)),
    ) {
        let request = Request::builder()
            .method(method)
            .uri(format!("{path}?{wait}"))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), expected, "{method} {path} after {wait}s");
    }
}

#[test]
fn websocket_initial_history_rejects_invalid_timezone_before_protocol_resolution() {
    let state = auth_state(false, &[]);
    state.config.lock().app_ui.system_settings.timezone = "Mars/Olympus_Mons".into();
    let result = crate::ws::initial_history(&state, |_, _| panic!("invalid timezone must reject first"));
    assert!(result.is_err());
}

#[test]
fn websocket_initial_history_preserves_protocol_before_system_prompt() {
    let state = auth_state(false, &[]);
    let workspace = tempfile::tempdir().unwrap();
    state.config.lock().workspace_dir = workspace.path().to_path_buf();
    state.config.lock().app_ui.system_settings.timezone = "UTC".into();
    let history = crate::ws::initial_history(&state, |_, skill_enabled| {
        assert!(!skill_enabled);
        vec![model_types::ChatMessage::system("workspace protocol")]
    }).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].content, "workspace protocol");
    assert_eq!(history[1].role, "system");
    assert!(!history[1].content.is_empty());
}
