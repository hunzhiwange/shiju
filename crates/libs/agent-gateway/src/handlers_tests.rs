// 覆盖渠道 Webhook 处理器的鉴权、签名校验、代理与错误响应边界。

// 渠道 fixture 覆盖成功回复与降级回复，并验证外部签名先于载荷处理。
use super::*;
use channel_types::{ChannelMessage, SendMessage};
use crate::app::agent::channels::QQChannel;
use crate::app::agent::config::Config;
use crate::app::agent::gateway::{GatewayRateLimiter, IdempotencyStore};
use crate::app::agent::memory::NoneMemory;
use model_types::Provider;
use crate::app::agent::security::pairing::PairingGuard;
use axum::body::{Bytes, to_bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::Duration;

struct StaticProvider;

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Provider for StaticProvider {
    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        Ok(format!("echo: {message}"))
    }
}

struct FailingProvider;

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Provider for FailingProvider {
    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        anyhow::bail!("provider failed")
    }
}

fn state() -> AppState {
    AppState {
        config: Arc::new(Mutex::new(Config::default())),
        provider: Arc::new(StaticProvider),
        model: "test-model".into(),
        temperature: 0.0,
        mem: Arc::new(NoneMemory::new()),
        auto_save: false,
        pairing: Arc::new(PairingGuard::new(false, &[])),
        trust_forwarded_headers: false,
        rate_limiter: Arc::new(GatewayRateLimiter::new(100, 100, 100)),
        idempotency_store: Arc::new(IdempotencyStore::new(Duration::from_secs(300), 1_000)),
        observer: Arc::new(crate::app::agent::observability::NoopObserver),
        tools_registry: Arc::new(Vec::new()),
        tools_registry_exec: Arc::new(Vec::new()),
        multimodal: Default::default(),
        max_iterations: 5,
        event_tx: tokio::sync::broadcast::channel(1).0,
        session_query_engines: Default::default(),
        hook_runtime: None,
        channels: Default::default(),
    }
}

async fn response_text(response: axum::response::Response) -> (StatusCode, String) {
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

async fn response_json(response: axum::response::Response) -> (StatusCode, serde_json::Value) {
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

// 签名由测试正文现算，避免把固定样例误当成对任意载荷都有效。

#[tokio::test]
async fn process_channel_messages_sends_fallback_with_thread_when_gateway_chat_fails() {
    let mut state = state();
    state.provider = Arc::new(FailingProvider);
    state.auto_save = true;
    let channel = RecordingChannel::default();
    let messages = vec![channel_message()];

    process_channel_messages_with_chat(
        &state,
        "Recording",
        &channel,
        &messages,
        |msg| format!("recording:{}", msg.sender),
        "recording message",
        true,
        run_gateway_chat_with_tools_boxed,
    )
    .await;

    let sent = channel.sent.lock();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].recipient, "target-1");
    assert_eq!(sent[0].thread_ts.as_deref(), Some("thread-1"));
    assert_eq!(sent[0].content, "Sorry, I couldn't process your message right now.");
}

#[tokio::test]
async fn qq_webhook_handles_configuration_validation_and_empty_events() {
    let (status, _) =
        response_json(handle_qq_webhook(State(state()), HeaderMap::new(), Bytes::new()).await)
            .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let configured = state();
    configured.channels.lock().qq =
        Some(Arc::new(QQChannel::new("app-id".into(), "secret".into(), vec!["*".into()])));

    let (status, body) = response_json(
        handle_qq_webhook(State(configured.clone()), HeaderMap::new(), Bytes::from("{}")).await,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "QQ webhook mode not enabled");

    configured.channels.lock().qq_webhook_enabled = true;
    let mut headers = HeaderMap::new();
    headers.insert("X-Bot-Appid", HeaderValue::from_static("other-app"));
    let (status, body) = response_json(
        handle_qq_webhook(State(configured.clone()), headers, Bytes::from("{}")).await,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "Invalid X-Bot-Appid");

    let (status, body) = response_json(
        handle_qq_webhook(State(configured.clone()), HeaderMap::new(), Bytes::from("{")).await,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "Invalid JSON payload");

    let validation = r#"{"op":13,"d":{"plain_token":"plain","event_ts":"12345"}}"#;
    let (status, body) = response_json(
        handle_qq_webhook(State(configured.clone()), HeaderMap::new(), Bytes::from(validation))
            .await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["plain_token"], "plain");
    assert!(body["signature"].as_str().is_some_and(|value| !value.is_empty()));

    let (status, body) = response_json(
        handle_qq_webhook(State(configured), HeaderMap::new(), Bytes::from(r#"{"op":1}"#)).await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn qq_webhook_accepts_matching_app_id_with_whitespace() {
    let configured = state();
    configured.channels.lock().qq =
        Some(Arc::new(QQChannel::new("app-id".into(), "secret".into(), vec!["*".into()])));
    configured.channels.lock().qq_webhook_enabled = true;

    let mut headers = HeaderMap::new();
    headers.insert("X-Bot-Appid", HeaderValue::from_static(" app-id "));

    let (status, body) = response_json(
        handle_qq_webhook(State(configured), headers, Bytes::from(r#"{"op":1}"#)).await,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn qq_webhook_matching_app_id_does_not_hide_invalid_json() {
    let configured = state();
    configured.channels.lock().qq =
        Some(Arc::new(QQChannel::new("app-id".into(), "secret".into(), vec!["*".into()])));
    configured.channels.lock().qq_webhook_enabled = true;

    let mut headers = HeaderMap::new();
    headers.insert("X-Bot-Appid", HeaderValue::from_static("app-id"));

    let (status, body) =
        response_json(handle_qq_webhook(State(configured), headers, Bytes::from("{")).await).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "Invalid JSON payload");
}

// Use the same runtime and dispatch path as the host webhook adapters.
async fn dispatch_webhook_message<C: channel_types::Channel + 'static>(
    state: &AppState,
    channel: &Arc<C>,
    message: ChannelMessage,
) {
    let runtime = super::super::channel_runtime::channel_runtime(state).unwrap();
    let mut ctx = runtime.as_ref().clone();
    ctx.channels_by_name = Arc::new(std::collections::HashMap::from([(
        channel_support::scope::channel_instance_key(&message.channel, &message.instance_id),
        channel.clone() as Arc<dyn channel_types::Channel>,
    )]));
    crate::channels::manager::process_channel_message(
        Arc::new(ctx),
        message,
        tokio_util::sync::CancellationToken::new(),
    )
    .await;
}

#[tokio::test]
async fn channel_command_cancel_webhook_uses_common_stop_and_help() {
    let state = state();
    let channel = Arc::new(RecordingChannel::default());
    let mut message = channel_message();
    message.channel = "qq".into();
    for command in ["/stop", "/help stop", "/stop extra"] {
        message.content = command.into();
        dispatch_webhook_message(&state, &channel, message.clone()).await;
    }
    let sent = channel.sent.lock();
    assert_eq!(sent.len(), 3);
    assert!(sent[0].content.contains("没有正在执行"));
    assert!(sent[1].content.contains("当前聊天"));
    assert!(sent[2].content.contains("参数错误"));
    assert!(sent.iter().all(
        |reply| reply.recipient == message.reply_target && reply.thread_ts == message.thread_ts
    ));
}

#[tokio::test]
async fn channel_command_cancel_qq_webhook_stops_previous_message_id() {
    let name =
        concat!(module_path!(), "::channel_command_cancel_qq_webhook_stops_previous_message_id");
    let name = name.strip_prefix("vw_agent::").unwrap_or(name);
    if std::env::var("VW_QQ_CANCEL_TEST").as_deref() != Ok(name) {
        let home = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env("VW_QQ_CANCEL_TEST", name)
            .env("HOME", home.path())
            .env("VIBEWINDOW_CONFIG_DIR", home.path().join("config"))
            .env("VIBEWINDOW_WORKSPACE", home.path().join("workspace"))
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    crate::config::update(serde_json::json!({
        "providers": {"channel-cancel-fixture": {"models": {"cancel-model": {"status": "active"}}}}
    }))
    .await
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    crate::project::from_directory(&crate::session::ui_store::current_tenant_scope(), tmp.path())
        .await
        .unwrap();
    let replies = Arc::new(tokio::sync::Mutex::new(Vec::<SendMessage>::new()));
    let mut state = state();
    state.model = "cancel-model".into();
    {
        let mut config = state.config.lock();
        config.workspace_dir = tmp.path().to_path_buf();
        config.default_provider = Some("channel-cancel-fixture".into());
    }
    let qq = Arc::new(
        QQChannel::new(
            "fixture-app".into(),
            "fixture-secret".into(),
            vec!["allowed-sender".into()],
        )
        .with_outbound_recorder(replies.clone()),
    );
    state.channels.lock().qq = Some(qq);
    state.channels.lock().qq_webhook_enabled = true;
    let payload = |id: &str, content: &str, sender: &str| {
        Bytes::from(serde_json::to_vec(&serde_json::json!({
        "op":0,"t":"C2C_MESSAGE_CREATE","d":{"id":id,"content":content,"author":{"user_openid":sender}}
    })).unwrap())
    };
    let mut headers = HeaderMap::new();
    headers.insert("X-Bot-Appid", HeaderValue::from_static("fixture-app"));
    assert_eq!(
        handle_qq_webhook(
            State(state.clone()),
            headers.clone(),
            payload("new-id", "/new", "allowed-sender")
        )
        .await
        .status(),
        StatusCode::OK
    );
    let runtime = super::super::channel_runtime::channel_runtime(&state).unwrap();
    let mut msg = channel_message();
    msg.channel = "qq".into();
    msg.sender = "allowed-sender".into();
    msg.reply_target = "user:allowed-sender".into();
    msg.thread_ts = Some("new-id".into());
    let snapshot = crate::channels::resolve_channel_message_snapshot(&runtime, &msg).await.unwrap();
    let session = crate::channels::sender_session_store()
        .lock()
        .unwrap()
        .get(&snapshot.scope)
        .unwrap()
        .clone();
    let stream = Arc::new(crate::session::processor::ChannelCancelStream::default());
    crate::session::processor::register_channel_cancel_stream(&session, stream.clone());
    let running = tokio::spawn(handle_qq_webhook(
        State(state.clone()),
        headers.clone(),
        payload("ordinary-id", "Tell a story", "allowed-sender"),
    ));
    tokio::time::timeout(Duration::from_secs(5), async {
        while !stream.started.load(std::sync::atomic::Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    // Actor allowlisting still runs before cancellation control.
    handle_qq_webhook(
        State(state.clone()),
        headers.clone(),
        payload("denied-stop", "/stop", "other-sender"),
    )
    .await;
    assert!(!stream.exited.load(std::sync::atomic::Ordering::Acquire));
    let response = tokio::time::timeout(
        Duration::from_secs(2),
        handle_qq_webhook(
            State(state.clone()),
            headers,
            payload("stop-id", "/stop", "allowed-sender"),
        ),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(stream.exited.load(std::sync::atomic::Ordering::Acquire));
    running.await.unwrap();
    let sent = replies.lock().await;
    assert!(
        sent.iter().any(|reply| reply.content.contains("执行已停止")
            && reply.thread_ts.as_deref() == Some("stop-id")
            && reply.recipient == "user:allowed-sender"),
        "captured QQ replies: {sent:?}"
    );
    assert!(!sent.iter().any(|reply| reply.content.contains("completed naturally")));
}

#[tokio::test]
async fn channel_command_cancel_webhook_failed_send_preserves_state() {
    let state = state();
    let channel = Arc::new(RecordingChannel { fail_send: true, ..Default::default() });
    let mut msg = channel_message();
    msg.content = "/stop".into();
    dispatch_webhook_message(&state, &channel, msg).await;
    assert_eq!(channel.sent.lock().len(), 1);
    let runtime = super::super::channel_runtime::channel_runtime(&state).unwrap();
    assert!(runtime.conversation_histories.lock().unwrap().is_empty());
    assert!(runtime.project_state.lock().unwrap().active.is_empty());
    assert!(!runtime.session_full_access);
}
