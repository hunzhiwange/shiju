use super::*;

struct TestDir(PathBuf);

impl TestDir {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create test temp dir");
        let canonical = std::fs::canonicalize(&dir).expect("canonicalize test temp dir");
        Self(canonical)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn test_scope() -> ProjectScope {
    ProjectScope::new(
        vw_api_transport::TenantScope::default(),
        vw_api_transport::local_project_id(),
    )
    .expect("valid local scope")
}

#[test]
fn schedule_timing_returns_none_when_idle_and_exact_deadline_when_enabled() {
    let now = Instant::now();
    let mut timing = ScheduleTiming {
        paused: false,
        preferences: None,
        refresh_seconds: 120,
        has_enabled_source: false,
        last_scan: Some(now),
        pending_immediate: false,
    };
    assert_eq!(timing.next_due(now), None);

    timing.has_enabled_source = true;
    assert_eq!(timing.next_due(now), Some(now + Duration::from_secs(120)));

    timing.paused = true;
    assert_eq!(timing.next_due(now), None);

    timing.paused = false;
    timing.preferences =
        Some(usage::source_settings::UsageScanPreferences { enabled: false, refresh_seconds: 45 });
    assert_eq!(timing.next_due(now), None);

    timing.preferences =
        Some(usage::source_settings::UsageScanPreferences { enabled: true, refresh_seconds: 45 });
    assert_eq!(timing.next_due(now), Some(now + Duration::from_secs(45)));

    timing.paused = true;
    timing.pending_immediate = true;
    assert_eq!(timing.next_due(now), Some(now));
}

#[test]
fn wait_for_next_cycle_sleeps_when_none_and_wakes_on_notify_or_revision() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("build tokio runtime");
    runtime.block_on(async {
        let notify = std::sync::Arc::new(tokio::sync::Notify::new());
        let (rev_tx, mut rev_rx) = tokio::sync::watch::channel(0u64);

        // When next_due is None and no signal arrives, wait_for_next_cycle stays asleep (0 wakeups).
        let timed_out = tokio::time::timeout(
            Duration::from_millis(30),
            wait_for_next_cycle(None, &notify, &mut rev_rx),
        )
        .await;
        assert!(timed_out.is_err());

        // Wakes immediately on Notify.
        let notify_trigger = std::sync::Arc::clone(&notify);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(5)).await;
            notify_trigger.notify_one();
        });
        tokio::time::timeout(
            Duration::from_millis(500),
            wait_for_next_cycle(None, &notify, &mut rev_rx),
        )
        .await
        .expect("should wake on notify");

        // Wakes immediately on revision watch change.
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(5)).await;
            let _ = rev_tx.send(1);
        });
        tokio::time::timeout(
            Duration::from_millis(500),
            wait_for_next_cycle(None, &notify, &mut rev_rx),
        )
        .await
        .expect("should wake on revision change");
    });
}

#[test]
fn discover_enumerates_provider_files_without_full_session_parsing() {
    let dir = TestDir::new("shiju-usage-discover");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).expect("home");

    // 1. Codex: rollout file without JSON body is still discovered without body parsing.
    let codex_root = dir.path().join("codex");
    std::fs::create_dir_all(codex_root.join("sessions/2026/01")).expect("codex sessions");
    let codex_file =
        codex_root.join("sessions/2026/01/rollout-11111111-1111-1111-1111-111111111111.jsonl");
    std::fs::write(&codex_file, "raw-unparsed-placeholder\n").expect("write codex");

    // 2. Gemini: session file discovered without parsing JSON document.
    let gemini_root = dir.path().join("gemini");
    std::fs::create_dir_all(gemini_root.join("tmp/proj/chats")).expect("gemini chats");
    let gemini_file = gemini_root.join("tmp/proj/chats/chat-1.json");
    std::fs::write(&gemini_file, "not-parsed-during-discover").expect("write gemini");

    // 3. OpenCode: empty regular opencode.db file discovered without opening SQLite.
    let opencode_root = dir.path().join("opencode");
    std::fs::create_dir_all(&opencode_root).expect("opencode root");
    let opencode_db = opencode_root.join("opencode.db");
    std::fs::write(&opencode_db, b"").expect("write opencode.db");

    // 4. Kimi: wire.jsonl discovered without reading state.json.
    let kimi_root = dir.path().join("kimi");
    std::fs::create_dir_all(kimi_root.join("sessions/ws1/sess1/agents/main")).expect("kimi dir");
    let kimi_wire = kimi_root.join("sessions/ws1/sess1/agents/main/wire.jsonl");
    std::fs::write(&kimi_wire, "").expect("write kimi wire");

    let scope = test_scope();
    let instances = vec![
        (
            home.clone(),
            app_access_service::access::ExternalHistoryInstance {
                instance_id: "codex-1".into(),
                provider: SessionProvider::Codex,
                root: codex_root,
                resume: None,
            },
        ),
        (
            home.clone(),
            app_access_service::access::ExternalHistoryInstance {
                instance_id: "gemini-1".into(),
                provider: SessionProvider::Gemini,
                root: gemini_root,
                resume: None,
            },
        ),
        (
            home.clone(),
            app_access_service::access::ExternalHistoryInstance {
                instance_id: "opencode-1".into(),
                provider: SessionProvider::Opencode,
                root: opencode_root,
                resume: None,
            },
        ),
        (
            home.clone(),
            app_access_service::access::ExternalHistoryInstance {
                instance_id: "kimi-1".into(),
                provider: SessionProvider::Kimi,
                root: kimi_root,
                resume: None,
            },
        ),
    ];

    let codex_work =
        discover(&scope, "local", SessionProvider::Codex, &instances).expect("codex discover");
    assert_eq!(codex_work.len(), 1);
    assert_eq!(codex_work[0].path, codex_file);
    assert_eq!(codex_work[0].identity.session_id.0, "11111111-1111-1111-1111-111111111111");

    let gemini_work =
        discover(&scope, "local", SessionProvider::Gemini, &instances).expect("gemini discover");
    assert_eq!(gemini_work.len(), 1);
    assert_eq!(gemini_work[0].path, gemini_file);

    let opencode_work = discover(&scope, "local", SessionProvider::Opencode, &instances)
        .expect("opencode discover");
    assert_eq!(opencode_work.len(), 1);
    assert_eq!(opencode_work[0].path, opencode_db);

    let kimi_work =
        discover(&scope, "local", SessionProvider::Kimi, &instances).expect("kimi discover");
    assert_eq!(kimi_work.len(), 1);
    assert_eq!(kimi_work[0].path, kimi_wire);
    assert_eq!(kimi_work[0].identity.session_id.0, "sess1");

    // Symlinked instance root must be rejected.
    #[cfg(unix)]
    {
        let real_root = dir.path().join("real-claude");
        let link_root = dir.path().join("link-claude");
        std::fs::create_dir_all(&real_root).expect("real root");
        std::os::unix::fs::symlink(&real_root, &link_root).expect("symlink root");
        let bad_instances = vec![(
            home,
            app_access_service::access::ExternalHistoryInstance {
                instance_id: "claude-link".into(),
                provider: SessionProvider::Claude,
                root: link_root,
                resume: None,
            },
        )];
        assert!(discover(&scope, "local", SessionProvider::Claude, &bad_instances).is_err());
    }
}
