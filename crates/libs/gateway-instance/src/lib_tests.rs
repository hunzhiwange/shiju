use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

struct TestInstanceHost;

impl InstanceHost for TestInstanceHost {
    fn resolve_directory(query: &InstanceQuery, _headers: &HeaderMap) -> String {
        query.directory.clone().unwrap_or_default()
    }

    fn with_instance<T: Send + 'static>(
        directory: String,
        action: impl FnOnce() -> host::HostFuture<Result<T, ApiError>> + Send + 'static,
    ) -> host::HostFuture<Result<T, ApiError>> {
        Box::pin(async move {
            let context = agent_project::instance::Context {
                directory: directory.clone(),
                worktree: directory,
                project: agent_project::Info {
                    id: "gateway-instance-test".to_string(),
                    worktree: String::new(),
                    vcs: None,
                    name: None,
                    icon: None,
                    commands: None,
                    time: agent_project::TimeInfo { created: 0, updated: 0, initialized: None },
                    sandboxes: Vec::new(),
                },
            };
            agent_project::instance::provide_context(context, action()).await
        })
    }

    fn clear_approval_manager_for_directory(_directory: &str) {}
}

#[test]
fn branch_for_worktree_handles_blank_and_missing_directories() {
    assert_eq!(branch_for_worktree("   "), "");
    let missing = std::env::temp_dir().join("shiju-gateway-instance-missing-dir-does-not-exist");
    assert_eq!(branch_for_worktree(&missing.to_string_lossy()), "");
}

#[test]
fn sse_pump_unsubscribes_immediately_when_receiver_is_dropped() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("build tokio runtime");
    runtime.block_on(async {
        let (tx, mut rx) = mpsc::channel::<Event>(8);
        let unsubscribed = Arc::new(AtomicBool::new(false));
        let unsubscribed_flag = Arc::clone(&unsubscribed);

        let handle = spawn_instance_sse_pump(tx, move || {
            unsubscribed_flag.store(true, Ordering::SeqCst);
        });

        // Receive initial connected event so the pump enters the heartbeat wait loop.
        let connected = tokio::time::timeout(Duration::from_secs(1), rx.recv())
            .await
            .expect("connected event should arrive")
            .expect("channel should be open");
        let _ = connected;

        drop(rx);

        // Must terminate and invoke unsub well before the 30s heartbeat interval.
        tokio::time::timeout(Duration::from_millis(500), handle)
            .await
            .expect("sse pump must exit immediately on disconnect")
            .expect("sse pump task should not panic");
        assert!(unsubscribed.load(Ordering::SeqCst));
    });
}

#[test]
fn vcs_get_runs_via_spawn_blocking_for_non_git_directory() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("build tokio runtime");
    let dir =
        std::env::temp_dir().join(format!("shiju-gateway-instance-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let result = runtime.block_on(vcs_get::<TestInstanceHost>(
        Query(InstanceQuery { directory: Some(dir.to_string_lossy().into_owned()) }),
        HeaderMap::new(),
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let Json(info) = result.expect("vcs_get should succeed");
    assert_eq!(info.branch, "");
}
