use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use agent_config::schema::{
        FeishuConfig, FeishuInstanceConfig, LarkReceiveMode, WebhookConfig,
    };
    use config_channel_services::{WeChatConfig, WeComConfig};
    use tempfile::TempDir;

    fn test_config(tmp: &TempDir) -> Config {
        let config = Config {
            workspace_dir: tmp.path().join("workspace"),
            config_path: tmp.path().join("vibewindow.json"),
            ..Config::default()
        };
        std::fs::create_dir_all(&config.workspace_dir).unwrap();
        config
    }

    #[test]
    fn state_file_path_uses_config_directory() {
        let tmp = TempDir::new().unwrap();
        let config = test_config(&tmp);

        let path = state_file_path(&config);
        assert_eq!(path, tmp.path().join("daemon_state.json"));
    }

    #[test]
    fn shutdown_reason_for_ctrl_c_mentions_sigint() {
        assert_eq!(shutdown_reason(ShutdownSignal::CtrlC), "shutdown requested (SIGINT)");
    }

    #[test]
    fn shutdown_reason_for_sigterm_mentions_sigterm() {
        assert_eq!(shutdown_reason(ShutdownSignal::SigTerm), "shutdown requested (SIGTERM)");
    }

    #[test]
    fn shutdown_hint_matches_platform_signal_support() {
        #[cfg(unix)]
        assert_eq!(shutdown_hint(), "Ctrl+C or SIGTERM to stop");

        #[cfg(not(unix))]
        assert_eq!(shutdown_hint(), "Ctrl+C to stop");
    }

    #[tokio::test]
    async fn shutdown_keeps_completed_handles_finished() {
        let finished = tokio::spawn(async {});
        while !finished.is_finished() {
            tokio::task::yield_now().await;
        }
        let stopped = shutdown_handles(vec![finished]).await;
        assert_eq!(stopped, 0);
    }

    #[tokio::test]
    async fn shutdown_accepts_empty_handle_list() {
        let stopped = shutdown_handles(Vec::new()).await;

        assert_eq!(stopped, 0);
    }

    #[tokio::test]
    async fn shutdown_stops_only_unfinished_handles() {
        let finished = tokio::spawn(async {});
        while !finished.is_finished() {
            tokio::task::yield_now().await;
        }
        let unfinished = tokio::spawn(async {
            std::future::pending::<()>().await;
        });

        let stopped = shutdown_handles(vec![finished, unfinished]).await;

        assert_eq!(stopped, 1);
    }

    #[tokio::test]
    async fn shutdown_stops_stuck_handles_without_delay() {
        let never_finishes = tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let started = tokio::time::Instant::now();
        let stopped = shutdown_handles(vec![never_finishes]).await;

        assert_eq!(stopped, 1);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "shutdown should not block indefinitely"
        );
    }

    #[tokio::test]
    async fn supervisor_marks_error_and_restart_on_failure() {
        let handle =
            spawn_component_supervisor("daemon-test-fail", || async { anyhow::bail!("boom") });

        tokio::time::sleep(Duration::from_millis(50)).await;
        handle.abort();
        let _ = handle.await;

        let snapshot = agent_health::snapshot_json();
        let component = &snapshot["components"]["daemon-test-fail"];
        assert_eq!(component["status"], "error");
        assert!(component["restart_count"].as_u64().unwrap_or(0) >= 1);
        assert!(component["last_error"].as_str().unwrap_or("").contains("boom"));
    }

    #[tokio::test]
    async fn supervisor_marks_unexpected_exit_as_error() {
        let handle = spawn_component_supervisor("daemon-test-exit", || async { Ok(()) });

        tokio::time::sleep(Duration::from_millis(50)).await;
        handle.abort();
        let _ = handle.await;

        let snapshot = agent_health::snapshot_json();
        let component = &snapshot["components"]["daemon-test-exit"];
        assert_eq!(component["status"], "error");
        assert!(component["restart_count"].as_u64().unwrap_or(0) >= 1);
        assert!(
            component["last_error"]
                .as_str()
                .unwrap_or("")
                .contains("component exited unexpectedly")
        );
    }

    #[test]
    fn detects_no_supervised_channels() {
        let config = Config::default();
        assert!(!has_supervised_channels(&config));
    }

    #[test]
    fn configured_webhook_is_not_a_supervised_channel() {
        let mut config = Config::default();
        config.channels_config.webhook = Some(WebhookConfig { port: 8787, secret: None });

        assert!(!has_supervised_channels(&config));
    }

    #[test]
    fn blank_feishu_is_not_supervised() {
        let mut config = Config::default();
        config.channels_config.feishu = Some(FeishuConfig {
            app_id: String::new(),
            app_secret: "secret".to_string(),
            encrypt_key: None,
            verification_token: None,
            allowed_users: Vec::new(),
            group_reply: None,
            receive_mode: LarkReceiveMode::Websocket,
            port: None,
            draft_update_interval_ms: 3000,
            max_draft_edits: 20,
        });
        config.channels_config.feishu_instances.push(FeishuInstanceConfig {
            id: "partial".to_string(),
            config: FeishuConfig {
                app_id: "instance-app".to_string(),
                app_secret: "\t".to_string(),
                encrypt_key: None,
                verification_token: None,
                allowed_users: Vec::new(),
                group_reply: None,
                receive_mode: LarkReceiveMode::Websocket,
                port: None,
                draft_update_interval_ms: 3000,
                max_draft_edits: 20,
            },
        });

        assert!(!has_supervised_channels(&config));
    }

    #[test]
    fn detects_dingtalk_as_supervised_channel() {
        let mut config = Config::default();
        config.channels_config.dingtalk = Some(agent_config::schema::DingTalkConfig {
            client_id: "client_id".into(),
            client_secret: "client_secret".into(),
            allowed_users: vec!["*".into()],
        });
        assert!(has_supervised_channels(&config));
    }

    #[test]
    fn detects_qq_as_supervised_channel() {
        let mut config = Config::default();
        config.channels_config.qq = Some(agent_config::schema::QQConfig {
            app_id: "app-id".into(),
            app_secret: "app-secret".into(),
            allowed_users: vec!["*".into()],
            receive_mode: agent_config::schema::QQReceiveMode::Websocket,
        });
        assert!(has_supervised_channels(&config));
    }

    #[test]
    fn detects_qq_webhook_as_gateway_only() {
        let mut config = Config::default();
        config.channels_config.qq = Some(agent_config::schema::QQConfig {
            app_id: "app-id".into(),
            app_secret: "app-secret".into(),
            allowed_users: vec!["*".into()],
            receive_mode: agent_config::schema::QQReceiveMode::Webhook,
        });

        assert!(!has_supervised_channels(&config));
    }

    #[test]
    fn detects_wecom_and_wechat_as_supervised_channels() {
        let mut config = Config::default();
        config.channels_config.wecom =
            Some(WeComConfig { bot_id: "bot-id".into(), secret: "secret".into() });
        assert!(has_supervised_channels(&config));

        config.channels_config.wecom = None;
        config.channels_config.wechat = Some(WeChatConfig {
            bot_token: "bot-token".into(),
            base_url: "https://ilinkai.weixin.qq.com".into(),
        });
        assert!(has_supervised_channels(&config));
    }

    #[test]
    fn state_file_path_uses_current_directory_when_config_has_no_parent() {
        let config = Config { config_path: PathBuf::new(), ..Config::default() };

        assert_eq!(state_file_path(&config), PathBuf::from(".").join("daemon_state.json"));
    }

    #[test]
    fn gateway_base_url_normalizes_probe_hosts_and_ipv6() {
        assert_eq!(gateway_base_url("", 8080), "http://127.0.0.1:8080");
        assert_eq!(gateway_base_url("0.0.0.0", 8080), "http://127.0.0.1:8080");
        assert_eq!(gateway_base_url("::", 8080), "http://[::1]:8080");
        assert_eq!(gateway_base_url("localhost", 8080), "http://localhost:8080");
        assert_eq!(gateway_base_url("2001:db8::1", 8080), "http://[2001:db8::1]:8080");
    }

    #[test]
    fn gateway_base_url_trims_hosts_and_preserves_bracketed_ipv6() {
        assert_eq!(gateway_base_url("  localhost  ", 8080), "http://localhost:8080");
        assert_eq!(gateway_base_url("[::1]", 8080), "http://[::1]:8080");
    }

    #[test]
    fn gateway_probe_urls_append_expected_paths() {
        assert_eq!(gateway_health_url("localhost", 7777), "http://localhost:7777/v1/health");
        assert_eq!(
            gateway_cron_history_probe_url("localhost", 7777),
            "http://localhost:7777/v1/cron/runs/__probe__"
        );
    }

    #[test]
    fn addr_in_use_gateway_errors_are_non_retryable() {
        let err =
            anyhow::Error::new(std::io::Error::new(ErrorKind::AddrInUse, "already listening"));

        assert!(is_non_retryable_component_error("gateway", &err));
        assert!(!is_non_retryable_component_error("channels", &err));
    }

    #[test]
    fn gateway_error_retryability_checks_error_kind_and_entire_chain() {
        let retryable = anyhow::Error::new(std::io::Error::new(
            ErrorKind::ConnectionRefused,
            "connection refused",
        ));
        assert!(!is_non_retryable_component_error("gateway", &retryable));

        let wrapped =
            anyhow::Error::new(std::io::Error::new(ErrorKind::AddrInUse, "already listening"))
                .context("gateway startup failed");
        assert!(is_non_retryable_component_error("gateway", &wrapped));
    }

    #[tokio::test]
    async fn gateway_supervisor_stops_on_non_retryable_addr_in_use() {
        let component = "gateway";
        let handle = spawn_component_supervisor(component, || async {
            Err(anyhow::Error::new(std::io::Error::new(ErrorKind::AddrInUse, "already listening")))
        });

        tokio::time::timeout(Duration::from_millis(200), handle)
            .await
            .expect("non-retryable gateway supervisor should finish")
            .unwrap();

        let snapshot = agent_health::snapshot_json();
        let entry = &snapshot["components"][component];
        assert_eq!(entry["status"], "error");
        assert_eq!(entry["restart_count"].as_u64().unwrap_or(0), 0);
    }

    #[tokio::test]
    async fn state_writer_creates_parent_directory_and_writes_json() {
        let tmp = TempDir::new().unwrap();
        let mut config = test_config(&tmp);
        config.config_path = tmp.path().join("nested").join("vibewindow.json");
        agent_health::mark_component_ok("daemon-test-state-writer");

        let handle = spawn_state_writer(config.clone());
        let path = state_file_path(&config);
        tokio::time::timeout(Duration::from_millis(500), async {
            loop {
                if path.exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("state writer should create the state file");
        handle.abort();
        let _ = handle.await;

        let raw = std::fs::read_to_string(path).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert!(json.get("written_at").and_then(serde_json::Value::as_str).is_some());
        assert_eq!(json["components"]["daemon-test-state-writer"]["status"], "ok");
    }

    #[test]
    fn state_writer_tracker_skips_unchanged_snapshots_until_heartbeat_or_change() {
        let mut tracker = StateWriterTracker::new(Duration::from_secs(STATUS_HEARTBEAT_SECONDS));
        let t0 = std::time::Instant::now();
        let snap_a = serde_json::json!({"components": {"gateway": {"status": "ok"}}});
        let snap_b = serde_json::json!({"components": {"gateway": {"status": "error"}}});

        assert!(tracker.should_write(&snap_a, t0));
        tracker.record_written(snap_a.clone(), t0);

        assert!(!tracker.should_write(&snap_a, t0 + Duration::from_secs(5)));
        assert!(!tracker.should_write(&snap_a, t0 + Duration::from_secs(59)));
        assert!(tracker.should_write(&snap_a, t0 + Duration::from_secs(60)));

        // Content change must trigger immediate write even before heartbeat interval elapses.
        assert!(tracker.should_write(&snap_b, t0 + Duration::from_secs(5)));
        tracker.record_written(snap_b.clone(), t0 + Duration::from_secs(5));
        assert!(!tracker.should_write(&snap_b, t0 + Duration::from_secs(10)));
    }
}
