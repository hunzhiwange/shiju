use super::*;
use axum::{
    Json, Router,
    body::Body,
    http::Method as HttpMethod,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::task::AbortOnDropHandle;
use vw_api_transport::TenantScope;

pub(crate) const PLAN: &str = "stepfun-step-plan";
pub(crate) const PLAN_BASE: &str = "https://api.stepfun.com/step_plan/v1";
const STANDARD: &str = "fixture-standard";
const MODEL: &str = "step-3.5-flash";
const CHILD: &str = "SHIJU_CONNECTIONS_END_TO_END_CHILD";
const TIMEOUT: Duration = Duration::from_secs(20);

tokio::task_local! {
    pub(crate) static UPSTREAM: std::net::SocketAddr;
}

#[cfg_attr(test, test)]
pub fn model_connections_end_to_end_registry_covers_every_method() {
    use ProviderConnectionKind::{Account, ApiKey, Browser, DeviceCode, Local};
    let cases = [
        ("api-key", ApiKey),
        ("environment-key", Local),
        ("chatgpt-token-sharing", Browser),
        ("chatgpt-browser", Browser),
        #[cfg(unix)]
        ("codex-device-code", DeviceCode),
        #[cfg(unix)]
        ("copilot-device", DeviceCode),
        #[cfg(unix)]
        ("copilot-enterprise-device", DeviceCode),
        ("gitlab-duo-oauth", Browser),
        ("gitlab-duo-pat", ApiKey),
        ("poe-browser", Browser),
        ("digitalocean-browser", Browser),
        ("snowflake-browser", Browser),
        ("snowflake-pat", ApiKey),
        ("opencode-console-key", ApiKey),
        ("kimi-code-key", ApiKey),
        #[cfg(unix)]
        ("kimi-native-device", DeviceCode),
        ("azure-cli", Local),
        ("vertex-adc", Local),
        ("bedrock-aws-profile", Local),
        ("managed-account", Account),
    ];
    assert_eq!(METHODS.len(), cases.len());
    for (id, kind) in cases {
        let method = Method::resolve(id).unwrap();
        assert_eq!(method.kind, kind, "{id}");
        assert_eq!(method.flow.is_some(), matches!(kind, Browser | DeviceCode), "{id}");
    }
}

#[derive(Clone)]
pub(super) struct Gateway {
    address: std::net::SocketAddr,
    client: reqwest::Client,
    directory: String,
    tenant: TenantScope,
    user: Option<(&'static str, &'static str)>,
    forwarded: bool,
    _server: std::sync::Arc<AbortOnDropHandle<()>>,
}

impl Gateway {
    pub(super) async fn start(tenant: TenantScope) -> Self {
        let root = std::env::current_dir().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let config = crate::Config {
            workspace_dir: root.clone(),
            config_path: root.join("gateway.json"),
            ..Default::default()
        };
        let scope = chatgpt::local();
        let task = tokio::spawn(async move {
            chatgpt::with_local(
                scope,
                crate::gateway::run_gateway("127.0.0.1", address.port(), config),
            )
            .await
            .unwrap();
        });
        let gateway = Self {
            address,
            tenant,
            client: reqwest::Client::builder().no_proxy().timeout(TIMEOUT).build().unwrap(),
            directory: root.to_str().unwrap().into(),
            user: None,
            forwarded: false,
            _server: std::sync::Arc::new(AbortOnDropHandle::new(task)),
        };
        tokio::time::timeout(TIMEOUT, async {
            while !gateway
                .send(HttpMethod::GET, "/health")
                .send()
                .await
                .is_ok_and(|reply| reply.status().is_success())
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("production gateway did not start");
        gateway
    }

    pub(super) fn for_tenant(&self, tenant: TenantScope) -> Self {
        Self { tenant, ..self.clone() }
    }

    fn send(&self, method: HttpMethod, uri: &str) -> reqwest::RequestBuilder {
        use vw_api_transport::{COMPANY_ID_HEADER, PLATFORM_ID_HEADER};
        let mut request = self
            .client
            .request(method, format!("http://{}/v1{uri}", self.address))
            .header(PLATFORM_ID_HEADER, self.tenant.platform_id().as_ref())
            .header(COMPANY_ID_HEADER, self.tenant.company_id().as_ref())
            .header("x-directory", &self.directory);
        if let Some((user, key)) = self.user {
            request = request.header(vw_api_transport::USER_ID_HEADER, user).bearer_auth(key);
        }
        if self.forwarded {
            request = request.header("forwarded", "for=192.0.2.1");
        }
        request
    }

    pub(super) async fn request(
        &self,
        method: HttpMethod,
        uri: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let response = self.send(method, uri).json(&body).send().await.unwrap();
        let status = response.status();
        let bytes = response.bytes().await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned())),
        )
    }

    pub(super) async fn connect(
        &self,
        provider: &str,
        method: &str,
        input: Value,
    ) -> ProviderConnectionSummary {
        let (status, result) = self
            .request(
                HttpMethod::POST,
                "/provider/connections",
                json!({
                    "provider_id": provider, "method_id": method, "input": input
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{provider}/{method}: {result}");
        let ProviderConnectResult::Connected { connection } =
            serde_json::from_value(result).unwrap()
        else {
            panic!("expected a saved connection for {provider}/{method}")
        };
        assert!(!connection.selected);
        connection
    }

    pub(super) async fn select(&self, id: &str) -> (StatusCode, Value) {
        self.request(HttpMethod::POST, &format!("/provider/connections/{id}/select"), Value::Null)
            .await
    }
}

#[cfg_attr(test, tokio::test)]
pub async fn model_connections_end_to_end_gateway_denies_unavailable_methods() {
    if isolate("model_connections_end_to_end_gateway_denies_unavailable_methods", |path| {
        std::fs::write(path, "{}").unwrap();
    })
    .await
    {
        return;
    }
    let mut gateway = Gateway::start(TenantScope::default()).await;
    gateway.forwarded = true;
    for (provider, method, expected, reason) in [
        ("xai", "supergrok-device", StatusCode::NOT_IMPLEMENTED, "xAI-authorized ShiJu client"),
        ("google-ai-plan", "google-ai-plan", StatusCode::NOT_IMPLEMENTED, "Google approval"),
        (
            "zai-coding-plan",
            "api-key",
            StatusCode::NOT_IMPLEMENTED,
            "GLM Coding Plan requires vendor approval",
        ),
        (
            "zhipuai-coding-plan",
            "api-key",
            StatusCode::NOT_IMPLEMENTED,
            "GLM Coding Plan requires vendor approval",
        ),
        ("umans-ai-coding-plan", "api-key", StatusCode::NOT_IMPLEMENTED, "subscriptions ended"),
        ("azure", "azure-cli", StatusCode::FORBIDDEN, "managed model account access denied"),
        (
            "amazon-bedrock",
            "bedrock-aws-profile",
            StatusCode::FORBIDDEN,
            "AWS host identity is not delegated",
        ),
        ("poe", "poe-browser", StatusCode::CONFLICT, "local gateway browser"),
        ("digitalocean", "digitalocean-browser", StatusCode::CONFLICT, "local gateway browser"),
        ("snowflake-cortex", "snowflake-browser", StatusCode::CONFLICT, "local gateway browser"),
    ] {
        let (status, reply) = gateway
            .request(
                HttpMethod::POST,
                "/provider/connections",
                json!({
                    "provider_id": provider, "method_id": method, "input": {}
                }),
            )
            .await;
        assert_eq!(status, expected, "{provider}/{method}: {reply}");
        assert!(reply.to_string().contains(reason), "{reply}");
    }
}

async fn isolate(test: &str, write_catalog: impl FnOnce(&std::path::Path)) -> bool {
    if std::env::var_os(CHILD).is_some() {
        return false;
    }
    let root = tempfile::tempdir().unwrap();
    let home = root.path().canonicalize().unwrap();
    let catalog = home.join("models.json");
    write_catalog(&catalog);
    let output = tokio::time::timeout(
        Duration::from_secs(100),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([test, "--nocapture"])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", &home)
            .env("TMPDIR", &home)
            .env("NO_PROXY", "127.0.0.1,localhost")
            .env("VIBEWINDOW_TEST_ROOT", &home)
            .env("VIBEWINDOW_CONFIG_DIR", home.join("config"))
            .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
            .env("VIBEWINDOW_MODELS_PATH", catalog)
            .env("STEPFUN_STEP_PLAN_CN_API_KEY", "fixture-environment-plan")
            .env(CHILD, "1")
            .current_dir(&home)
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
    true
}

#[cfg_attr(test, tokio::test)]
pub async fn model_connections_end_to_end_keys_run_in_ordinary_sessions() {
    if isolate("model_connections_end_to_end_keys_run_in_ordinary_sessions", |path| {
        let mut providers = provider_model_cache::bundled_models("stepfun_plan");
        providers.retain(|id, _| id == PLAN);
        std::fs::write(path, serde_json::to_vec(&providers).unwrap()).unwrap();
    })
    .await
    {
        return;
    }

    let (capture, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let (cancelled, mut closed_streams) = tokio::sync::mpsc::unbounded_channel();
    let upstream = Router::new()
        .route("/v1/models", get(|| async { Json(json!({"data": [{"id": MODEL}]})) }))
        .route("/{*path}", post(move |uri: axum::extract::OriginalUri, headers: axum::http::HeaderMap, Json(body): Json<Value>| {
            let capture = capture.clone();
            let cancelled = cancelled.clone();
            async move {
                use axum::response::IntoResponse;
                capture.send((uri.path().to_owned(), headers["authorization"].to_str().unwrap().to_owned(), body.clone())).unwrap();
                if body.to_string().contains("fixture quota") {
                    return (StatusCode::TOO_MANY_REQUESTS, "fixture quota exceeded").into_response();
                }
                let chunk = |delta, finish| json!({
                    "id":"fixture","object":"chat.completion.chunk","created":1,"model":MODEL,
                    "choices":[{"index":0,"delta":delta,"finish_reason":finish}]
                });
                if body.to_string().contains("fixture abort") {
                    use futures_util::StreamExt;
                    let delta = chunk(json!({"role":"assistant","content":"partial"}), Value::Null);
                    let guard = UpstreamStreamGuard(cancelled);
                    let stalled = futures_util::stream::poll_fn(move |_| {
                        let _keep_until_stream_closes = &guard;
                        std::task::Poll::Pending
                    });
                    let body = Body::from_stream(futures_util::stream::once(async move {
                        Ok::<_, std::convert::Infallible>(format!("data: {delta}\n\n"))
                    }).chain(stalled));
                    return ([("content-type", "text/event-stream")], body).into_response();
                }
                let tool_returned = body["messages"].as_array().unwrap().iter().any(|message| {
                    message["role"] == "tool" && message["tool_call_id"] == "call_fixture"
                        && message["content"].to_string().contains("fixture value")
                });
                let (delta, finish) = if tool_returned {
                    (json!({"role":"assistant","content":"fixture complete"}), "stop")
                } else {
                    (json!({"role":"assistant","tool_calls":[{"index":0,"id":"call_fixture","type":"function",
                        "function":{"name":"lookup","arguments":"{}"}}]}), "tool_calls")
                };
                let output = format!("data: {}\n\ndata: {}\n\ndata: [DONE]\n\n", chunk(delta, Value::Null), chunk(json!({}), json!(finish)));
                ([("content-type", "text/event-stream")], output).into_response()
            }
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let _upstream = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    }));
    let tenant = TenantScope::default();
    let other = TenantScope::new("fixture-connection-tenant", "fixture").unwrap();
    for scope in [&tenant, &other] {
        crate::config::update_global_for_tenant(scope, json!({"providers": {
            STANDARD: {"api": format!("http://{address}/v1"), "adapter":"openai-compatible", "models": {
                MODEL: {"name":"Fixture", "tool_call": true, "status": "active"}
            }}
        }})).await.unwrap();
    }
    let gateway = Gateway::start(tenant.clone()).await;
    let foreign = gateway.for_tenant(other.clone());
    let (status, methods) =
        gateway.request(HttpMethod::GET, "/provider/connection-methods", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let methods: Vec<ProviderConnectionMethod> = serde_json::from_value(methods).unwrap();
    for (provider, method) in [(STANDARD, "api-key"), (PLAN, "api-key"), (PLAN, "environment-key")]
    {
        assert!(
            methods.iter().any(|entry| entry.provider_id == provider && entry.method_id == method),
            "{provider}/{method}"
        );
    }
    let (status, reply) = gateway
        .request(
            HttpMethod::PUT,
            "/auth/fixture-cli",
            json!({"type":"api","key":"fixture-cli-key"}),
        )
        .await;
    assert_eq!((status, reply), (StatusCode::OK, json!(true)));
    let deleted = gateway.request(HttpMethod::DELETE, "/auth/fixture-cli", Value::Null).await;
    assert_eq!(deleted, (StatusCode::OK, json!(true)));
    let standard =
        gateway.connect(STANDARD, "api-key", json!({"key":"fixture-standard-key"})).await;
    let plan = gateway.connect(PLAN, "api-key", json!({"key":"fixture-plan-key"})).await;
    let environment = gateway.connect(PLAN, "environment-key", json!({})).await;
    assert_eq!(gateway.select(&environment.connection_id).await.0, StatusCode::OK);
    assert_eq!(foreign.select(&standard.connection_id).await.0, StatusCode::NOT_FOUND);
    assert_eq!(foreign.select(&plan.connection_id).await.0, StatusCode::NOT_FOUND);
    let second_user = "102";
    let second_skey = "fixture-connection-second-user";
    crate::config::replace_gateway_skeys_for_tenant(
        &tenant,
        &[config_gateway::GatewaySkey {
            enabled: true,
            skey: None,
            skey_hash: gateway_pairing::pairing::hash_skey(second_skey),
            masked_skey: String::new(),
            name: String::new(),
            expires_at: None,
            user_id: Some(second_user.into()),
        }],
    )
    .await
    .unwrap();
    let second_account = Gateway { user: Some((second_user, second_skey)), ..gateway.clone() };
    assert_eq!(second_account.select(&plan.connection_id).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        second_account.request(HttpMethod::GET, "/provider/connections", Value::Null).await,
        (StatusCode::OK, json!([]))
    );
    let other_key =
        foreign.connect(STANDARD, "api-key", json!({"key":"fixture-other-tenant-key"})).await;
    let environment_id = environment.connection_id.clone();
    for (gateway, scope, connection, path, key) in [
        (&gateway, tenant.clone(), standard, "/v1/chat/completions", "fixture-standard-key"),
        (
            &gateway,
            tenant.clone(),
            environment,
            "/step_plan/v1/chat/completions",
            "fixture-environment-plan",
        ),
        (&gateway, tenant.clone(), plan, "/step_plan/v1/chat/completions", "fixture-plan-key"),
        (&foreign, other, other_key, "/v1/chat/completions", "fixture-other-tenant-key"),
    ] {
        assert_eq!(gateway.select(&connection.connection_id).await.0, StatusCode::OK);
        let (status, catalog) = gateway.request(HttpMethod::GET, "/provider", Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{catalog}");
        assert!(
            catalog["all"].as_array().unwrap().iter().any(|provider| {
                provider["id"] == connection.provider_id
                    && provider["models"][MODEL]["status"] == "active"
            }),
            "missing selected model for {}",
            connection.provider_id
        );
        assert!(!catalog.to_string().contains(key));
        let provider = connection.provider_id.clone();
        let check_cancellation = provider == STANDARD && scope == tenant;
        let previous =
            (provider == PLAN && connection.method_id == "api-key").then(|| environment_id.clone());
        let id = connection.connection_id;
        let directory = std::env::current_dir().unwrap();
        UPSTREAM
            .scope(
                address,
                crate::session::ui_store::with_tenant_scope(
                    scope,
                    agent_project::instance::provide(directory, None, move || {
                        Box::pin(async move {
                            let model = crate::provider::provider::get_model_for_connection(
                                &provider, MODEL, &id,
                            )
                            .await
                            .unwrap();
                            assert_eq!(model.connection().unwrap().id, id);
                            if let Some(previous) = previous {
                                assert!(crate::provider::provider::get_model_for_connection(&provider, MODEL, &previous)
                                    .await.is_err());
                            }

                            if provider == PLAN {
                                assert_eq!(model.api.url, PLAN_BASE);
                            }
                            tool_round_trip(model.clone()).await;
                            if check_cancellation {
                                let mut input = stream_input(model.clone());
                                let (abort, receiver) = tokio::sync::watch::channel(false);
                                input.abort = Some(receiver);
                                input.messages = vec![json!({"role":"user","content":"fixture abort"})];
                                let result = tokio::time::timeout(TIMEOUT, crate::session::llm::stream(input, move |event| {
                                    if matches!(event, StreamEvent::Delta(ref text) if text == "partial") {
                                        abort.send(true).unwrap();
                                    }
                                })).await.unwrap();
                                assert!(matches!(result, Err(llm_runtime::Error::Aborted)), "{result:?}");
                            }
                            if provider == PLAN {
                                assert_quota_exhausted(model).await;
                            }
                        })
                    }),
                ),
            )
            .await
            .unwrap();
        if check_cancellation {
            tokio::time::timeout(TIMEOUT, closed_streams.recv()).await.unwrap().unwrap();
        }
        let count = if connection.provider_id == PLAN || check_cancellation { 3 } else { 2 };
        for _ in 0..count {
            let (observed_path, auth, request) = requests.try_recv().unwrap();
            assert_eq!(observed_path, path);
            assert_eq!(auth, format!("Bearer {key}"));
            assert_eq!(request["model"], MODEL);
            assert_eq!(request["stream"], true);
        }
    }
    assert!(requests.try_recv().is_err());
}

struct UpstreamStreamGuard(tokio::sync::mpsc::UnboundedSender<()>);

impl Drop for UpstreamStreamGuard {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

use crate::session::llm::{StreamEvent, StreamInput};

fn stream_input(model: model_types::Model) -> StreamInput {
    let mut input = base_stream_input(model);
    input.tools.insert(
        "lookup".into(),
        tool_types::ToolSpec::new(
            "lookup",
            "Read fixture value",
            json!({"type":"object","properties":{}}),
        ),
    );
    input
}

async fn run_stream(input: StreamInput) -> Vec<StreamEvent> {
    let (send, mut events) = tokio::sync::mpsc::unbounded_channel();
    let result = tokio::time::timeout(
        TIMEOUT,
        crate::session::llm::stream(input, move |event| {
            send.send(event).unwrap();
        }),
    )
    .await
    .expect("ordinary session timed out");
    let events: Vec<_> = std::iter::from_fn(|| events.try_recv().ok()).collect();
    assert!(result.is_ok(), "{result:?}, {events:?}");
    events
}

pub(super) async fn assert_quota_exhausted(model: model_types::Model) {
    let mut input = stream_input(model);
    input.messages = vec![json!({"role":"user","content":"fixture quota"})];
    let result =
        tokio::time::timeout(TIMEOUT, crate::session::llm::stream(input, |_| {})).await.unwrap();
    assert!(
        matches!(
            result,
            Err(llm_runtime::Error::Api(message_types::AssistantError::APIError {
                status_code: Some(429),
                ..
            }))
        ),
        "{result:?}"
    );
}

pub(super) async fn tool_round_trip(model: model_types::Model) {
    let mut input = stream_input(model);
    let events = run_stream(input.clone()).await;
    let calls = events
        .iter()
        .find_map(
            |event| {
                if let StreamEvent::ToolCalls(calls) = event { Some(calls) } else { None }
            },
        )
        .unwrap_or_else(|| panic!("expected tool call, received {events:?}"));
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].name, "lookup");
    assert_eq!(calls[0].id, "call_fixture");
    let mut call = json!({"id": calls[0].id, "type":"function",
        "function":{"name": calls[0].name, "arguments": calls[0].arguments}});
    if let Some(namespace) = &calls[0].namespace {
        call["namespace"] = json!(namespace);
    }
    input.messages.extend([
        json!({"role":"assistant","content":"","tool_calls":[call]}),
        json!({"role":"tool","tool_call_id":calls[0].id,"name":"lookup","content":"fixture value"}),
    ]);
    let events = run_stream(input).await;
    assert!(
        events.iter().any(
            |event| matches!(event, StreamEvent::Delta(text) if text.contains("fixture complete"))
        ),
        "{events:?}"
    );
    assert!(events.iter().any(|event| matches!(event, StreamEvent::Done { .. })), "{events:?}");
}

#[cfg(unix)]
#[cfg_attr(test, tokio::test)]
pub async fn model_connections_end_to_end_subscription_runs_in_ordinary_session() {
    if isolate("model_connections_end_to_end_subscription_runs_in_ordinary_session", |path| {
        std::fs::write(path, "{}").unwrap();
    })
    .await
    {
        return;
    }
    super::chatgpt_tests::local::ordinary_session_through_gateway().await;
}

pub(super) fn base_stream_input(model: model_types::Model) -> llm_runtime::types::StreamInput {
    use llm_runtime::types::{AgentInfo, StreamInput};
    use message_types::{ModelRef, UserInfo, UserTime};

    StreamInput {
        user: UserInfo {
            id: "msg_fixture".into(),
            session_id: "ses_fixture".into(),
            time: UserTime { created: 123 },
            summary: None,
            agent: "build".into(),
            model: ModelRef { provider_id: model.provider_id.clone(), model_id: model.id.clone() },
            system: None,
            tools: None,
            variant: None,
        },
        session_id: "ses_fixture".into(),
        model,
        agent: AgentInfo {
            name: "build".into(),
            mode: "build".into(),
            prompt: None,
            temperature: None,
            top_p: None,
            options: Default::default(),
            permission: Default::default(),
        },
        system: Vec::new(),
        abort: None,
        messages: vec![json!({"role":"user", "content":"hello"})],
        small: false,
        tools: Default::default(),
        retries: 0,
        retry_in_caller: true,
    }
}
