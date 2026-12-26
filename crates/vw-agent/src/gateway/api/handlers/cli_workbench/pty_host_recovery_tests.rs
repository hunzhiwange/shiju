use std::{
    net::SocketAddr,
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Extension,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;
use vw_agent_apps::apps::launch::workbench_pty::{PtySize, pty_host::PtyHostClient};
use vw_api_transport::{ProjectScope, TenantScope};
use vw_api_types::cli_workbench::{
    CliWorkbenchProcessState, CliWorkbenchProjects, CliWorkbenchRecovery,
    CliWorkbenchRecoveryAction, CliWorkbenchRecoveryStatus, CliWorkbenchSession,
    CliWorkbenchTarget, CliWorkbenchTerminalOutput,
};

use super::{
    LocalWorkbenchGateway, WORKBENCH, process_identity,
    recovery::Supervisor,
    recovery_store::{
        AttemptOwner, NativeSessionRef, RecoveryLaunch, RecoveryState, RecoveryStore,
        RecoveryTarget,
    },
    router,
};

fn peer() -> ConnectInfo<SocketAddr> {
    ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4321)))
}

#[tokio::test]
async fn gateway_restart_preserves_live_shell_session_state_and_cursor_via_pty_host() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let state_dir = base.join("state");
    let workspace = base.join("repo");
    std::fs::create_dir_all(&state_dir).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();

    let (pty_host, _host_guard) =
        PtyHostClient::in_process(state_dir.clone(), Duration::from_secs(30)).unwrap();

    let tenant = TenantScope::new("pty-host-fixture", Uuid::new_v4().to_string()).unwrap();
    let (project_record, _) = crate::project::from_directory(&tenant, &workspace).await.unwrap();
    let project_id = project_record.id.to_string();
    let scope = ProjectScope::new(tenant.clone(), project_id.clone().into()).unwrap();

    let store = Arc::new(RecoveryStore::open(&state_dir).unwrap());
    let boot_id = Uuid::new_v4();
    let owner_1 = AttemptOwner { boot_id, gateway: process_identity(std::process::id()).unwrap() };
    let supervisor_1 = Supervisor::fixture("local-host".into(), owner_1, store.clone());
    let gateway_1 =
        LocalWorkbenchGateway::with_pty_host_for_test(pty_host.clone(), supervisor_1).await;
    let app_1 = router::<()>().layer(Extension(tenant.clone())).layer(Extension(gateway_1.clone()));

    struct Cleanup(ProjectScope);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            WORKBENCH.lock().sessions.retain(|_, session| session.scope != self.0);
        }
    }
    let _cleanup = Cleanup(scope.clone());

    // 1. Spawn a live Shell session via Gateway #1.
    let start_uri = format!("/projects/{project_id}/cli-workbench/sessions");
    let response = app_1
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&start_uri)
                .extension(peer())
                .header("content-type", "application/json")
                .body(Body::from(json!({"target": {"kind": "shell"}}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: CliWorkbenchSession =
        serde_json::from_slice(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap();
    let session_id = created.id.clone();

    // Set an environment variable inside the shell and print its PID before restarting the gateway.
    let term_uri = format!("/projects/{project_id}/cli-workbench/sessions/{session_id}/terminal");
    let write_resp = app_1
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&term_uri)
                .extension(peer())
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"bytes": b"export SHIJU_PTY_ALIVE=kept; printf 'BEFORE:%s:%s\\n' \"$$\" \"$SHIJU_PTY_ALIVE\"\n".to_vec()})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(write_resp.status(), StatusCode::OK);

    let mut cursor = 0;
    let mut before_text = String::new();
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        let poll_resp = app_1
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("{term_uri}?cursor={cursor}&wait_ms=200"))
                    .extension(peer())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(poll_resp.status(), StatusCode::OK);
        let out: CliWorkbenchTerminalOutput =
            serde_json::from_slice(&to_bytes(poll_resp.into_body(), 65536).await.unwrap()).unwrap();
        cursor = out.next;
        before_text.push_str(&String::from_utf8_lossy(&out.bytes));
        if before_text.contains(":kept") && before_text.contains("BEFORE:") {
            break;
        }
    }
    let shell_pid: u32 = before_text
        .lines()
        .find_map(|line| {
            let rest = line.split("BEFORE:").nth(1)?;
            let pid_str = rest.strip_suffix(":kept")?;
            pid_str.trim().parse().ok()
        })
        .expect("expected BEFORE:<pid>:kept from live shell");

    // 2. Shut down Gateway #1: session detaches from in-memory WORKBENCH, while pty-host keeps the shell alive.
    gateway_1.shutdown().await;
    assert!(!WORKBENCH.lock().sessions.contains_key(&session_id));
    assert_eq!(pty_host.list_if_running().unwrap().len(), 1);

    // 3. Start Gateway #2: adopts surviving sessions from pty-host before serving HTTP requests.
    let supervisor_2 = Supervisor::fixture("local-host".into(), owner_1, store);
    let gateway_2 =
        LocalWorkbenchGateway::with_pty_host_for_test(pty_host.clone(), supervisor_2).await;
    let app_2 = router::<()>().layer(Extension(tenant)).layer(Extension(gateway_2.clone()));

    let projects_resp = app_2
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/cli-workbench/projects")
                .extension(peer())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(projects_resp.status(), StatusCode::OK);
    let projects: CliWorkbenchProjects =
        serde_json::from_slice(&to_bytes(projects_resp.into_body(), 65536).await.unwrap()).unwrap();
    let proj = projects.projects.iter().find(|p| p.id == project_id).unwrap();
    let adopted = proj.sessions.iter().find(|s| s.id == session_id).expect("shell session adopted");
    assert_eq!(adopted.state, CliWorkbenchProcessState::Running);

    // 4. Continue typing and polling from the exact previous cursor without losing shell PID or env!
    let write_after = app_2
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&term_uri)
                .extension(peer())
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"bytes": b"printf 'AFTER:%s:%s\\n' \"$$\" \"$SHIJU_PTY_ALIVE\"\n".to_vec()})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(write_after.status(), StatusCode::OK);

    let expected_after = format!("AFTER:{shell_pid}:kept");
    let mut after_text = String::new();
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        let poll_resp = app_2
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("{term_uri}?cursor={cursor}&wait_ms=200"))
                    .extension(peer())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(poll_resp.status(), StatusCode::OK);
        let out: CliWorkbenchTerminalOutput =
            serde_json::from_slice(&to_bytes(poll_resp.into_body(), 65536).await.unwrap()).unwrap();
        assert_eq!(out.start, cursor);
        cursor = out.next;
        after_text.push_str(&String::from_utf8_lossy(&out.bytes));
        if after_text.contains(&expected_after) {
            break;
        }
    }
    assert!(after_text.contains(&expected_after), "got: {after_text:?}");

    // Explicit stop terminates and removes from pty-host.
    let stop_resp = app_2
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/projects/{project_id}/cli-workbench/sessions/{session_id}/stop"))
                .extension(peer())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stop_resp.status(), StatusCode::OK);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !pty_host.list_if_running().unwrap().is_empty() {
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    gateway_2.shutdown().await;
}

#[tokio::test]
async fn gateway_restart_adopts_recovery_enrolled_native_cli_without_relaunching_process() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let state_dir = base.join("state");
    let workspace = base.join("repo");
    std::fs::create_dir_all(&state_dir).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();

    let (pty_host, _host_guard) =
        PtyHostClient::in_process(state_dir.clone(), Duration::from_secs(30)).unwrap();

    let tenant = TenantScope::new("pty-host-rec-fixture", Uuid::new_v4().to_string()).unwrap();
    let (project_record, _) = crate::project::from_directory(&tenant, &workspace).await.unwrap();
    let project_id = project_record.id.to_string();
    let scope = ProjectScope::new(tenant.clone(), project_id.clone().into()).unwrap();

    struct Cleanup(ProjectScope);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            WORKBENCH.lock().sessions.retain(|_, session| session.scope != self.0);
        }
    }
    let _cleanup = Cleanup(scope.clone());

    let store = Arc::new(RecoveryStore::open(&state_dir).unwrap());
    let boot_id = Uuid::new_v4();

    // Simulate a dead previous gateway owner process on the same OS boot_id.
    let mut dead_gateway_proc = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let old_owner =
        AttemptOwner { boot_id, gateway: process_identity(dead_gateway_proc.id()).unwrap() };

    let session_id = "ses-claude-live";
    let record = store
        .create(
            &scope,
            session_id,
            RecoveryLaunch {
                host_id: "local-host".into(),
                directory: workspace.to_str().unwrap().to_owned(),
                target: RecoveryTarget::NativeCli { app_id: "claude".into() },
            },
            true,
            old_owner,
        )
        .unwrap();
    let generation = record.attempt.unwrap().generation;

    let mut cli_cmd = Command::new("/bin/cat");
    cli_cmd.current_dir(&workspace);
    let hosted = pty_host
        .spawn(session_id.into(), &cli_cmd, PtySize { rows: 24, cols: 80 }, Value::Null)
        .unwrap();
    let child_pid = hosted.pid();
    let child_identity = process_identity(child_pid).unwrap();
    hosted
        .update_metadata(json!({
            "scope": scope,
            "directory": workspace.to_str().unwrap(),
            "target": CliWorkbenchTarget::NativeCli { app_id: "claude".into() },
            "child_identity": child_identity,
            "recovery": {
                "generation": generation,
                "app_id": "claude",
            }
        }))
        .unwrap();
    store.record_process(&scope, session_id, generation, child_identity).unwrap();
    let conv_uuid = Uuid::new_v4().to_string();
    store
        .confirm_native_start(
            &scope,
            session_id,
            generation,
            child_identity,
            NativeSessionRef::NativeCli {
                app_id: "claude".into(),
                id: conv_uuid,
                installation_id: "claude-inst".into(),
            },
        )
        .unwrap();

    // Kill the old gateway process (simulating SIGKILL crash of vw-agent #1!).
    dead_gateway_proc.kill().unwrap();
    dead_gateway_proc.wait().unwrap();

    // Start Gateway #2 on the same boot_id: must adopt the surviving Claude PTY in-place!
    let new_owner =
        AttemptOwner { boot_id, gateway: process_identity(std::process::id()).unwrap() };
    let supervisor_2 = Supervisor::fixture("local-host".into(), new_owner, store.clone());
    let gateway_2 =
        LocalWorkbenchGateway::with_pty_host_for_test(pty_host.clone(), supervisor_2).await;
    let app_2 = router::<()>().layer(Extension(tenant)).layer(Extension(gateway_2.clone()));

    let adopted_record = store.get(&scope, session_id).unwrap();
    assert_eq!(adopted_record.state, RecoveryState::Running);
    assert!(!adopted_record.reopened);
    assert_eq!(adopted_record.attempt.unwrap().generation, 1);
    assert_eq!(adopted_record.attempt.unwrap().owner, new_owner);
    assert_eq!(adopted_record.attempt.unwrap().child, Some(child_identity));

    // Triggering Automatic recovery on Gateway #2 sees the live adopted PTY (Status::Attached)
    // and does NOT kill or relaunch the running child process!
    let rec_resp = app_2
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/cli-workbench/recovery?project={project_id}"))
                .extension(peer())
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_string(&CliWorkbenchRecoveryAction::Automatic).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rec_resp.status(), StatusCode::OK);
    let snapshot: CliWorkbenchRecovery =
        serde_json::from_slice(&to_bytes(rec_resp.into_body(), 65536).await.unwrap()).unwrap();
    let rec_session = snapshot.sessions.iter().find(|s| s.id == session_id).unwrap();
    assert_eq!(rec_session.status, CliWorkbenchRecoveryStatus::Attached);
    assert_eq!(pty_host.list_if_running().unwrap()[0].pid, child_pid);

    let _ = pty_host.remove(session_id);
    gateway_2.shutdown().await;
}

#[tokio::test]
async fn hosted_session_self_heals_after_transient_ipc_errors_without_revoking_child_access() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let state_dir = base.join("state");
    let workspace = base.join("repo");
    std::fs::create_dir_all(&state_dir).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();

    let (pty_host, _host_guard) =
        PtyHostClient::in_process(state_dir.clone(), Duration::from_secs(30)).unwrap();

    let tenant = TenantScope::new("pty-host-heal", Uuid::new_v4().to_string()).unwrap();
    let (project_record, _) = crate::project::from_directory(&tenant, &workspace).await.unwrap();
    let project_id = project_record.id.to_string();
    let scope = ProjectScope::new(tenant.clone(), project_id.clone().into()).unwrap();

    struct Cleanup(ProjectScope);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            WORKBENCH.lock().sessions.retain(|_, session| session.scope != self.0);
        }
    }
    let _cleanup = Cleanup(scope.clone());

    let store = Arc::new(RecoveryStore::open(&state_dir).unwrap());
    let owner = AttemptOwner {
        boot_id: Uuid::new_v4(),
        gateway: process_identity(std::process::id()).unwrap(),
    };
    let supervisor = Supervisor::fixture("local-host".into(), owner, store);
    let gateway = LocalWorkbenchGateway::with_pty_host_for_test(pty_host.clone(), supervisor).await;
    let app = router::<()>().layer(Extension(tenant)).layer(Extension(gateway.clone()));

    let start_uri = format!("/projects/{project_id}/cli-workbench/sessions");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&start_uri)
                .extension(peer())
                .header("content-type", "application/json")
                .body(Body::from(json!({"target": {"kind": "shell"}}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: CliWorkbenchSession =
        serde_json::from_slice(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap();
    let session_id = created.id;

    let access = super::child_access::ChildAccess::start(&scope, &session_id).await.unwrap();
    {
        let mut workbench = WORKBENCH.lock();
        let session = workbench.sessions.get_mut(&session_id).unwrap();
        session.child_access = Some(access);

        // Two transient wake/IPC timeouts keep the hosted session Running and preserve child_access.
        for _ in 0..2 {
            session.refresh_process_state_with(Some(Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "transient wake timeout",
            ))));
            assert_eq!(session.info.state, CliWorkbenchProcessState::Running);
            assert!(session.child_access.is_some());
        }

        // Sustained transient failures surface Disconnected without revoking child_access.
        session.refresh_process_state_with(Some(Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "sustained wake timeout",
        ))));
        assert_eq!(session.info.state, CliWorkbenchProcessState::Disconnected);
        assert!(session.child_access.is_some());
    }

    // Next normal project listing against the live pty-host automatically heals back to Running.
    let projects_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/cli-workbench/projects")
                .extension(peer())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(projects_resp.status(), StatusCode::OK);
    let projects: CliWorkbenchProjects =
        serde_json::from_slice(&to_bytes(projects_resp.into_body(), 65536).await.unwrap()).unwrap();
    let proj = projects.projects.iter().find(|p| p.id == project_id).unwrap();
    let healed = proj.sessions.iter().find(|s| s.id == session_id).unwrap();
    assert_eq!(healed.state, CliWorkbenchProcessState::Running);
    assert!(WORKBENCH.lock().sessions[&session_id].child_access.is_some());

    let _ = pty_host.remove(&session_id);
    gateway.shutdown().await;
}
