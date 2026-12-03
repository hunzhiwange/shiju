use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn session(runner: Arc<Runner>) -> MimoWindowsSession {
    MimoWindowsSession::new("request-reference".into(), runner)
}

#[tokio::test]
async fn windows_mimo_actor_runs_normal_initialize_session_and_prompt_then_joins_cleanup() {
    tokio::task::LocalSet::new().run_until(async {
        let cleaned = Arc::new(AtomicBool::new(false));
        let observed = cleaned.clone();
        let launch = session(Arc::new(move |io, started, revoked| {
            let cleaned = cleaned.clone();
            Box::pin(async move {
                let _ = started.send(4321);
                let (input, mut output) = tokio::io::split(io);
                let mut input = BufReader::new(input);
                let protocol = async {
                    for (method, result) in [
                        ("initialize", json!({"protocolVersion":1,"agentCapabilities":{},"authMethods":[]})),
                        ("session/new", json!({"sessionId":"native-session"})),
                        ("session/prompt", json!({"stopReason":"end_turn"})),
                    ] {
                        let mut line = String::new();
                        input.read_line(&mut line).await?;
                        let frame: Value = serde_json::from_str(&line)?;
                        assert_eq!(frame["method"], method);
                        let reply = json!({"jsonrpc":"2.0","id":frame["id"],"result":result});
                        output.write_all(format!("{reply}\n").as_bytes()).await?;
                    }
                    std::future::pending::<io::Result<()>>().await
                };
                tokio::select! { result = protocol => result?, _ = revoked => {} }
                // Cleanup is asynchronous; a drop or signal alone cannot satisfy close().
                tokio::task::yield_now().await;
                cleaned.store(true, Ordering::SeqCst);
                Ok(())
            })
        }));
        let (lease, io) = SessionLease::start(&launch).await.unwrap();
        let client = AcpClient::new("mimo-code", Default::default());
        let (input, output) = tokio::io::split(io);
        let runtime = client.connect_actor_transport(
            Path::new("."), ActorChild::Mimo(lease), None, Box::pin(input), Box::pin(output),
        ).await.unwrap();
        assert_eq!(client.get_agent_lifecycle_snapshot().pid, Some(4321));
        let info = runtime.conn.new_session(acp::NewSessionRequest::new(".")).await.unwrap();
        let response = runtime.conn.prompt(acp::PromptRequest::new(
            info.session_id, vec![acp::ContentBlock::Text(acp::TextContent::new("fixture"))],
        )).await.unwrap();
        assert_eq!(response.stop_reason, acp::StopReason::EndTurn);
        assert!(!observed.load(Ordering::SeqCst));
        client.shutdown_actor_runtime(runtime, Some("test_close"), false).await;
        assert!(observed.load(Ordering::SeqCst));
        assert!(client.get_agent_lifecycle_snapshot().pid.is_none());
    }).await;
}

#[tokio::test]
async fn windows_mimo_actor_rejects_zero_pid_and_waits_for_owned_cleanup() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let cleaned = Arc::new(AtomicBool::new(false));
            let observed = cleaned.clone();
            let launch = session(Arc::new(move |_io, started, revoked| {
                let cleaned = cleaned.clone();
                Box::pin(async move {
                    let _ = started.send(0);
                    let _ = revoked.await;
                    cleaned.store(true, Ordering::SeqCst);
                    Ok(())
                })
            }));
            assert!(SessionLease::start(&launch).await.is_err());
            assert!(observed.load(Ordering::SeqCst));
        })
        .await;
}

#[tokio::test]
async fn windows_mimo_actor_startup_error_is_sanitized() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let launch = session(Arc::new(|_io, _started, _revoked| {
                Box::pin(async { Err(io::Error::other("private upstream details")) })
            }));
            let error = match SessionLease::start(&launch).await {
                Err(error) => error,
                Ok(_) => panic!("unexpected startup"),
            };
            assert!(!error.to_string().contains("private upstream details"));
        })
        .await;
}

#[tokio::test]
async fn windows_mimo_actor_dropped_lease_revokes_without_aborting_cleanup() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let (done, finished) = oneshot::channel();
            let done = Arc::new(Mutex::new(Some(done)));
            let launch = session(Arc::new(move |_io, started, revoked| {
                let done = done.lock().take().unwrap();
                Box::pin(async move {
                    let _ = started.send(1234);
                    let _ = revoked.await;
                    let _ = done.send(());
                    Ok(())
                })
            }));
            let (lease, _io) = SessionLease::start(&launch).await.unwrap();
            drop(lease);
            timeout(Duration::from_secs(2), finished).await.unwrap().unwrap();
        })
        .await;
}

#[test]
fn windows_mimo_actor_wrong_identity_never_invokes_the_runner() {
    let launch = session(Arc::new(|_, _, _| panic!("unverified runner invoked")));
    let client = AcpClient::new(
        "other-agent",
        AcpAgentConfig {
            command: "mimo.exe".into(),
            args: vec!["acp".into(), "--pure".into()],
            env: HashMap::from([("VW_ACP_LAUNCH_REFERENCE".into(), "request-reference".into())]),
        },
    );
    assert!(client.bind_mimo_windows_session(launch).is_err());
    assert!(client.mimo_windows.lock().is_none());
}

#[cfg(windows)]
#[tokio::test]
async fn windows_mimo_actor_never_falls_back_to_a_plain_job_for_managed_requests() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let client = AcpClient::new(
                "mimo-code",
                AcpAgentConfig {
                    command: "must-not-be-spawned.exe".into(),
                    args: vec!["acp".into(), "--pure".into()],
                    env: HashMap::from([(
                        "VW_ACP_LAUNCH_REFERENCE".into(),
                        "request-reference".into(),
                    )]),
                },
            );
            let mut runtime = None;
            let error =
                client.prepare_actor_runtime(&mut runtime, PathBuf::from(".")).await.unwrap_err();
            assert!(error.to_string().contains("Missing Windows MiMo isolated transport"));
            assert!(runtime.is_none());
            assert!(client.get_agent_lifecycle_snapshot().pid.is_none());
        })
        .await;
}

#[cfg(windows)]
#[test]
fn windows_mimo_actor_requires_reviewed_production_identity_before_binding() {
    let client = AcpClient::new(
        "mimo-code",
        AcpAgentConfig {
            command: "mimo.exe".into(),
            args: vec!["acp".into(), "--pure".into()],
            env: HashMap::from([("VW_ACP_LAUNCH_REFERENCE".into(), "request-reference".into())]),
        },
    );
    let launch = session(Arc::new(|_, _, _| panic!("stock artifact cannot start a model relay")));
    assert!(client.bind_mimo_windows_session(launch).is_err());
    assert!(client.mimo_windows.lock().is_none());
}

#[cfg(windows)]
#[test]
fn windows_mimo_native_requires_both_current_host_workspace_and_full_access() {
    let config = AcpAgentConfig {
        command: "mimo.exe".into(), args: vec!["acp".into(), "--pure".into()],
        ..Default::default()
    };
    let client = AcpClient::new("mimo-code", config);
    assert!(client.clone().with_full_access(true)
        .with_permission_mode(PermissionMode::ApproveAll).launch_args().is_err());
    let bound = client.with_desktop_workspace(Some(PathBuf::from(r"C:\project")));
    assert!(bound.clone().with_full_access(false)
        .with_permission_mode(PermissionMode::ApproveReads).launch_args().is_err());
    assert!(bound.with_full_access(true)
        .with_permission_mode(PermissionMode::ApproveAll).launch_args().is_ok());
}
