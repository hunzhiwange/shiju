use super::*;
use crate::app::agent::approval::ApprovalManager;
use crate::app::agent::config::AutonomyConfig;
use crate::app::agent::hooks::{HookHandler, HookResult};
use crate::app::agent::observability::NoopObserver;
use model_types::Provider;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct RecordingChannel {
    sent: tokio::sync::Mutex<Vec<SendMessage>>,
}

impl RecordingChannel {
    async fn sent_messages(&self) -> Vec<SendMessage> {
        self.sent.lock().await.clone()
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Channel for RecordingChannel {
    fn name(&self) -> &str {
        "recording"
    }

    async fn send(&self, message: &SendMessage) -> anyhow::Result<()> {
        self.sent.lock().await.push(message.clone());
        Ok(())
    }

    async fn listen(
        &self,
        _tx: tokio::sync::mpsc::Sender<traits::ChannelMessage>,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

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

struct MutatingHook;

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl HookHandler for MutatingHook {
    fn name(&self) -> &str {
        "mutating"
    }

    async fn on_message_received(
        &self,
        mut message: traits::ChannelMessage,
    ) -> HookResult<traits::ChannelMessage> {
        message.content.push_str(" patched");
        HookResult::Continue(message)
    }
}

struct CancelHook;

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl HookHandler for CancelHook {
    fn name(&self) -> &str {
        "cancel"
    }

    async fn on_message_received(
        &self,
        _message: traits::ChannelMessage,
    ) -> HookResult<traits::ChannelMessage> {
        HookResult::Cancel("drop".to_string())
    }
}

fn channel_message(content: &str) -> traits::ChannelMessage {
    traits::ChannelMessage {
        instance_id: "default".to_string(),
        id: "msg-1".to_string(),
        sender: "sender".to_string(),
        reply_target: "recipient".to_string(),
        content: content.to_string(),
        channel: "test".to_string(),
        timestamp: 1,
        thread_ts: Some("thread".to_string()),
    }
}

fn test_context(
    hooks: Option<Arc<crate::app::agent::hooks::HookRunner>>,
) -> ChannelRuntimeContext {
    let provider: Arc<dyn Provider> = Arc::new(StaticProvider);
    ChannelRuntimeContext {
        project_state: Default::default(),
        message_snapshot: None,
        session_full_access: true,
        channels_by_name: Arc::new(HashMap::new()),
        provider: Arc::clone(&provider),
        default_provider: Arc::new("test-provider".to_string()),
        tools_registry: Arc::new(Vec::new()),
        observer: Arc::new(NoopObserver),
        system_prompt: Arc::new("system".to_string()),
        model: Arc::new("model".to_string()),
        temperature: 0.0,
        max_iterations: 1,
        conversation_histories: Arc::new(Mutex::new(HashMap::new())),
        provider_cache: Arc::new(Mutex::new(HashMap::new())),
        route_overrides: Arc::new(Mutex::new(HashMap::new())),
        api_key: None,
        api_url: None,
        provider_runtime_options: crate::app::agent::providers::ProviderRuntimeOptions::default(),
        workspace_dir: Arc::new(PathBuf::from(".")),
        message_timeout_secs: 30,
        multimodal: crate::app::agent::config::MultimodalConfig::default(),
        hooks,
        approval_manager: Arc::new(ApprovalManager::from_config(&AutonomyConfig::default())),
    }
}

#[test]
fn log_inbound_message_accepts_long_unicode_content() {
    let msg = channel_message(&"你好 ".repeat(80));

    log_inbound_message(&msg);
}

#[tokio::test]
async fn apply_inbound_hooks_returns_original_message_without_hooks() {
    let ctx = test_context(None);
    let msg = channel_message("hello");

    let processed = apply_inbound_hooks(&ctx, msg.clone()).await.expect("message should continue");

    assert_eq!(processed.content, msg.content);
}

#[tokio::test]
async fn apply_inbound_hooks_applies_modified_message() {
    let mut runner = crate::hooks::new_hook_runner();
    runner.register(Box::new(MutatingHook));
    let ctx = test_context(Some(Arc::new(runner)));

    let processed = apply_inbound_hooks(&ctx, channel_message("hello")).await.unwrap();

    assert_eq!(processed.content, "hello patched");
}

#[tokio::test]
async fn apply_inbound_hooks_returns_none_when_hook_cancels() {
    let mut runner = crate::hooks::new_hook_runner();
    runner.register(Box::new(CancelHook));
    let ctx = test_context(Some(Arc::new(runner)));

    assert!(apply_inbound_hooks(&ctx, channel_message("hello")).await.is_none());
}

#[tokio::test]
async fn notify_provider_init_failure_sends_sanitized_threaded_notice() {
    let channel = Arc::new(RecordingChannel::default());
    let target_channel: Arc<dyn Channel> = channel.clone();
    let msg = channel_message("hello");
    let error = anyhow::anyhow!("request failed with token sk-{}", "a".repeat(48));

    notify_provider_init_failure(&msg, Some(&target_channel), "openai", error).await;

    let sent = channel.sent_messages().await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].recipient, "recipient");
    assert_eq!(sent[0].thread_ts.as_deref(), Some("thread"));
    assert!(sent[0].content.contains("Failed to initialize provider `openai`"));
    assert!(sent[0].content.contains("Please run `/models`"));
    assert!(sent[0].content.contains("[REDACTED]"));
    assert!(!sent[0].content.contains("sk-"));
}

#[tokio::test]
async fn notify_provider_init_failure_without_channel_is_noop() {
    let msg = channel_message("hello");

    notify_provider_init_failure(&msg, None, "openai", anyhow::anyhow!("boom")).await;
}

#[test]
fn has_prior_history_reports_only_non_empty_history() {
    let ctx = test_context(None);

    assert!(!!load_prior_turns(&ctx, "sender").is_empty());
    ctx.conversation_histories
        .lock()
        .unwrap()
        .insert("sender".to_string(), vec![ChatMessage::user("hello")]);

    assert!(!load_prior_turns(&ctx, "sender").is_empty());
}

#[test]
fn has_prior_history_recovers_from_poisoned_lock() {
    let ctx = test_context(None);
    let histories = Arc::clone(&ctx.conversation_histories);
    let poison_result = std::panic::catch_unwind(move || {
        let mut guard = histories.lock().unwrap();
        guard.insert("sender".to_string(), vec![ChatMessage::user("hello")]);
        panic!("poison history lock");
    });

    assert!(poison_result.is_err());
    assert!(!load_prior_turns(&ctx, "sender").is_empty());
}

#[tokio::test]
async fn load_prior_turns_preserves_cached_message_boundaries() {
    let ctx = test_context(None);
    ctx.conversation_histories
        .lock()
        .unwrap()
        .insert("sender".to_string(), vec![ChatMessage::user("one"), ChatMessage::user("two")]);

    let turns = load_prior_turns(&ctx, "sender");

    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0].content, "one");
    assert_eq!(turns[1].content, "two");
}
