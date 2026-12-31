use super::*;

#[test]
fn channel_reload_replaces_webhook_auth_and_disables_removed_channels() {
    let mut config = ChannelsConfig {
        webhook: Some(
            serde_json::from_value(serde_json::json!({"port":8787,"secret":"first-secret"}))
                .unwrap(),
        ),
        ..ChannelsConfig::default()
    };
    let first = build_gateway_channels(&config);
    assert_eq!(
        first.webhook_secret_hash.as_deref(),
        Some(hash_webhook_secret("first-secret").as_str())
    );
    config.webhook.as_mut().unwrap().secret = Some("second-secret".into());
    let second = build_gateway_channels(&config);
    assert_eq!(
        second.webhook_secret_hash.as_deref(),
        Some(hash_webhook_secret("second-secret").as_str())
    );
    let disabled = build_gateway_channels(&ChannelsConfig::default());
    assert!(disabled.webhook_secret_hash.is_none());
    assert!(disabled.qq.is_none());
    assert!(!disabled.qq_webhook_enabled);
}

#[test]
fn channel_reload_excludes_unavailable_credentials_without_erasing_config() {
    let mut config: ChannelsConfig = serde_json::from_value(serde_json::json!({
        "cli": true,
        "webhook": {"port":8787, "secret":"enc2:not-hex"},
        "qq": {"app_id":"fixture", "app_secret":"enc2:not-hex", "receive_mode":"webhook"}
    }))
    .unwrap();
    config.unavailable_channels.insert("webhook:default".into());
    config.unavailable_channels.insert("qq:default".into());
    let runtime = build_gateway_channels(&config);
    assert!(runtime.webhook_disabled);
    assert!(runtime.qq.is_none());
    assert!(config.webhook.is_some());
    assert!(config.qq.is_some());
}

#[tokio::test]
async fn watch_gateway_channels_loop_reloads_immediately_on_change_notification() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingSource {
        polls: Arc<AtomicUsize>,
        next_secret: Option<String>,
    }

    impl GatewayChannelSource for CountingSource {
        async fn poll(&mut self, _config: &Config) -> anyhow::Result<Option<ChannelsConfig>> {
            let count = self.polls.fetch_add(1, Ordering::Relaxed) + 1;
            if count == 2
                && let Some(secret) = self.next_secret.take()
            {
                return Ok(Some(ChannelsConfig {
                    webhook: Some(
                        serde_json::from_value(serde_json::json!({
                            "port": 8787,
                            "secret": secret
                        }))
                        .unwrap(),
                    ),
                    ..ChannelsConfig::default()
                }));
            }
            Ok(None)
        }
    }

    struct TestProvider;

    #[async_trait::async_trait]
    impl model_types::Provider for TestProvider {
        async fn chat_with_system(
            &self,
            _system_prompt: Option<&str>,
            message: &str,
            _model: &str,
            _temperature: f64,
        ) -> anyhow::Result<String> {
            Ok(message.to_string())
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config::default();
    config.config_path = tmp.path().join("vibewindow.json");

    let state: AppState<(), GatewayChannels, ()> = AppState {
        config: Arc::new(parking_lot::Mutex::new(config.clone())),
        provider: Arc::new(TestProvider),
        model: "test-model".into(),
        temperature: 0.0,
        pairing: Arc::new(gateway_pairing::pairing::PairingGuard::new(false, &[])),
        trust_forwarded_headers: false,
        rate_limiter: Arc::new(gateway_types::GatewayRateLimiter::new(100, 100, 100)),
        idempotency_store: Arc::new(gateway_types::IdempotencyStore::new(
            Duration::from_secs(300),
            1_000,
        )),
        channels: Arc::new(parking_lot::Mutex::new(build_gateway_channels(
            &config.channels_config,
        ))),
        observer: Arc::new(observer_backends::NoopObserver),
        tools_registry: Arc::new(Vec::new()),
        tools_registry_exec: Arc::new(Vec::new()),
        multimodal: Default::default(),
        max_iterations: 5,
        event_tx: tokio::sync::broadcast::channel(1).0,
        session_query_engines: (),
        hook_runtime: None,
    };
    let polls = Arc::new(AtomicUsize::new(0));
    let source = CountingSource {
        polls: Arc::clone(&polls),
        next_secret: Some("notified-secret".to_string()),
    };
    let (tx, rx) = tokio::sync::watch::channel(1_u64);

    let handle = tokio::spawn(watch_gateway_channels_loop(
        state.clone(),
        config,
        source,
        rx,
        Duration::from_secs(300),
    ));

    // Wait for initial startup sync.
    tokio::time::timeout(Duration::from_secs(1), async {
        while polls.load(Ordering::Relaxed) < 1 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("initial startup poll should run");

    // Push in-process config revision bump; reload must happen immediately without waiting 300s.
    tx.send(2).unwrap();
    tokio::time::timeout(Duration::from_secs(1), async {
        while polls.load(Ordering::Relaxed) < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("change notification should trigger immediate poll");

    assert_eq!(
        state.channels.lock().webhook_secret_hash.as_deref(),
        Some(hash_webhook_secret("notified-secret").as_str())
    );
    handle.abort();
    let _ = handle.await;
}
