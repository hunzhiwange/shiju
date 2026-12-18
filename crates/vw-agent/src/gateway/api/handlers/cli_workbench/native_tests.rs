use axum::{
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::Request,
};
use tower::ServiceExt;

use super::*;

const CAPABILITY: &str = "/cli-workbench/terminal-capability";

#[test]
fn cli_workbench_initial_prompt_requires_a_supported_new_native_terminal() {
    let codex = CliWorkbenchTarget::NativeCli { app_id: "codex".into() };
    let claude = CliWorkbenchTarget::NativeCli { app_id: "claude".into() };
    let kimi = CliWorkbenchTarget::NativeCli { app_id: "kimi".into() };
    let acp = CliWorkbenchTarget::Acp { agent: "acp-codex".into() };
    assert!(validate_initial_prompt(&codex, false, "--flag\n帮我写5篇50字的文章").is_ok());
    assert!(validate_initial_prompt(&claude, false, "write").is_ok());
    for (target, resume, prompt) in [
        (&codex, true, "write"),
        (&kimi, false, "write"),
        (&acp, false, "write"),
        (&CliWorkbenchTarget::Shell, false, "write"),
        (&codex, false, " \n "),
        (&codex, false, "x\0y"),
        (&codex, false, &"x".repeat(MAX_TEXT + 1)),
    ] {
        assert_eq!(validate_initial_prompt(target, resume, prompt).unwrap_err().0, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn cli_workbench_native_capability_requires_a_direct_local_gateway() {
    let tenant = TenantScope::new("native-fixture", "capability").unwrap();
    let plain = router::<()>().layer(Extension(tenant));
    let local = plain.clone().layer(Extension(LocalWorkbenchGateway::default()));
    for (router, peer, header, available) in [
        (local.clone(), "127.0.0.1:1234", None, cfg!(target_os = "macos")),
        (plain, "127.0.0.1:1234", None, false),
        (local.clone(), "192.0.2.2:1234", None, false),
        (local.clone(), "127.0.0.1:1234", Some(("forwarded", "for=127.0.0.1")), false),
        (local, "127.0.0.1:1234", Some(("origin", "https://example.test")), false),
    ] {
        let mut request = Request::builder()
            .uri(CAPABILITY)
            .extension(ConnectInfo(peer.parse::<std::net::SocketAddr>().unwrap()));
        if let Some((name, value)) = header {
            request = request.header(name, value);
        }
        let response = router.oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"available": available})
        );
    }
}

#[tokio::test]
async fn cli_workbench_native_catalog_is_not_disclosed_to_a_forwarded_request() {
    let tenant = TenantScope::new("native-fixture", "catalog").unwrap();
    let response = router::<()>()
        .layer(Extension(tenant))
        .layer(Extension(LocalWorkbenchGateway::default()))
        .oneshot(
            Request::builder()
                .uri(format!("{CAPABILITY}?include_apps=true"))
                .extension(ConnectInfo("127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap()))
                .header("forwarded", "for=127.0.0.1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"available": false}));
}

#[test]
fn cli_workbench_project_snapshot_only_attaches_sessions_in_scope() {
    use vw_api_types::cli_workbench::{
        CliWorkbenchProcessState, CliWorkbenchProject, CliWorkbenchSession, CliWorkbenchTarget,
    };

    let tenant = TenantScope::new("workbench-fixture", "snapshot").unwrap();
    let other_user = tenant.clone().with_user_id(vw_api_transport::UserId::new("other").unwrap());
    let other_tenant = TenantScope::new("workbench-fixture", "other").unwrap();
    let mut workbench = Workbench::default();
    for (id, project, scope) in [
        ("visible", "project", tenant.clone()),
        ("removed", "obsolete", tenant.clone()),
        ("other-user", "project", other_user),
        ("other-tenant", "project", other_tenant),
    ] {
        let target = CliWorkbenchTarget::Acp { agent: "fixture".into() };
        workbench.sessions.insert(id.into(), Session {
            scope: project_scope(scope, project.into()).ok().unwrap(),
            acp: None,
            info: CliWorkbenchSession {
                id: id.into(), project_id: project.into(), directory: "/fixture".into(),
                capabilities: capabilities(&target), target,
                agent_activity: None,
                acp_model_source: None,
                acp_model: None,
                reasoning_effort: None,
                ssh_surface: None,
                recent_request_ids: Vec::new(),
                state: CliWorkbenchProcessState::Running,
            },
            turn: None,
            #[cfg(unix)]
            terminal: None,
            #[cfg(not(target_arch = "wasm32"))]
            child_access: None,
        });
    }
    let mut projects = [CliWorkbenchProject {
        id: "project".into(), name: "Project".into(), directory: "/fixture".into(),
        sessions: Vec::new(),
    }];
    attach_project_sessions(&mut workbench, &tenant, &mut projects, None);
    assert_eq!(projects[0].sessions.iter().map(|session| session.id.as_str()).collect::<Vec<_>>(), ["visible"]);
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn cli_workbench_native_drafts_are_scoped_and_manual() {
    let tenant = TenantScope::new("native-fixture", "drafts").unwrap();
    let project = "native-project";
    let scope = project_scope(tenant.clone(), project.into()).ok().unwrap();
    let native = "native-draft-fixture";
    let shell = "native-shell-fixture";

    struct Cleanup(ProjectScope);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let mut workbench = WORKBENCH.lock();
            workbench.sessions.retain(|_, session| session.scope != self.0);
            workbench.deliveries.retain(|(scope, _), _| scope != &self.0);
        }
    }
    let _cleanup = Cleanup(scope.clone());
    for (id, target) in [
        (native, CliWorkbenchTarget::NativeCli { app_id: "codex".into() }),
        (shell, CliWorkbenchTarget::Shell),
    ] {
        let (status, Json(session)) = insert_session(
            Session {
                scope: scope.clone(),
                acp: None,
                info: CliWorkbenchSession {
                    id: id.into(),
                    project_id: project.into(),
                    directory: "/fixture".into(),
                    state: ProcessState::Running,
                    capabilities: capabilities(&target),
                    agent_activity: None,
                    acp_model_source: None,
                    acp_model: None,
                    reasoning_effort: None,
                    ssh_surface: None,
                    recent_request_ids: Vec::new(),
                    target,
                },
                turn: None,
                terminal: None,
                child_access: None,
            },
            None,
        )
        .ok()
        .unwrap();
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(session.id, id);
    }
    let core = router::<()>().layer(Extension(LocalWorkbenchGateway::default()));
    let local = core.clone().layer(Extension(tenant));
    let foreign = core.layer(Extension(TenantScope::new("native-fixture", "other").unwrap()));
    let sessions = format!("/projects/{project}/cli-workbench/sessions");
    let native_path = format!("{sessions}/{native}");
    let messages = format!("{native_path}/messages");
    let draft = format!("{native_path}/drafts/n1");
    let content = "line one\nline two";
    let request = |method: &str, path: &str, body: Value| {
        Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .extension(ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 1234))))
            .body(Body::from(body.to_string()))
            .unwrap()
    };

    for _ in 0..2 {
        let response = local
            .clone()
            .oneshot(request("POST", &messages, json!({"request_id": "n1", "text": content})))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let message: CliWorkbenchMessage = serde_json::from_slice(&body).unwrap();
        assert_eq!(message.state, MessageState::PendingSubmission);
        assert!(message.manual_submission && message.output.is_empty());
        assert_eq!(message.revision, 1);
    }
    let response = local
        .clone()
        .oneshot(request(
            "POST",
            &format!("{sessions}/{shell}/messages"),
            json!({"request_id": "s1", "text": content}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

    let list = format!("{sessions}/drafts");
    let response = local.clone().oneshot(request("GET", &list, Value::Null)).await.unwrap();
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let entries: Vec<vw_api_types::cli_workbench::CliWorkbenchDraft> =
        serde_json::from_slice(&body).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].text, content);

    let response = foreign.oneshot(request("POST", &draft, json!("cancel"))).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    for _ in 0..2 {
        let response =
            local.clone().oneshot(request("POST", &draft, json!("mark_submitted"))).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let message: CliWorkbenchMessage = serde_json::from_slice(&body).unwrap();
        assert_eq!(message.state, MessageState::Submitted);
        assert!(message.is_settled());
        assert_eq!(message.revision, 2);
    }
    let response = local.clone().oneshot(request("POST", &draft, json!("cancel"))).await.unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);

    let response = local
        .clone()
        .oneshot(request("POST", &messages, json!({"request_id": "n2", "text": content})))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = local
        .clone()
        .oneshot(request("POST", &format!("{native_path}/drafts/n2"), json!("cancel")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let cancelled: CliWorkbenchMessage = serde_json::from_slice(&body).unwrap();
    assert_eq!(cancelled.error, Some(ErrorCode::Cancelled));
    assert!(cancelled.is_settled());

    let response = local.oneshot(request("GET", &list, Value::Null)).await.unwrap();
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!([]));
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn cli_workbench_terminal_long_poll_wakes_immediately_on_input_echo() {
    use std::time::Instant;
    use vw_agent_apps::apps::launch::workbench_pty::{PtySize, WorkbenchPty};
    use vw_api_types::cli_workbench::{CliWorkbenchTerminalInput, CliWorkbenchTerminalOutput};

    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let mut command = std::process::Command::new("/bin/cat");
    command.current_dir(&cwd);
    let process = WorkbenchPty::spawn(command, &cwd, PtySize { rows: 24, cols: 80 }).unwrap();
    let pty = terminal::fixture_pty(process);

    let tenant = TenantScope::new("native-fixture", "long-poll").unwrap();
    let project = "long-poll-project";
    let session_id = "native-long-poll";
    let scope = project_scope(tenant.clone(), project.into()).ok().unwrap();

    struct Cleanup(ProjectScope, String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let removed = WORKBENCH.lock().sessions.remove(&self.1);
            drop(removed);
            WORKBENCH.lock().sessions.retain(|_, session| session.scope != self.0);
        }
    }
    let _cleanup = Cleanup(scope.clone(), session_id.into());

    let target = CliWorkbenchTarget::Shell;
    let _ = insert_session(
        Session {
            scope,
            acp: None,
            info: CliWorkbenchSession {
                id: session_id.into(),
                project_id: project.into(),
                directory: cwd.to_string_lossy().into_owned(),
                state: ProcessState::Running,
                capabilities: capabilities(&target),
                agent_activity: None,
                acp_model_source: None,
                acp_model: None,
                reasoning_effort: None,
                ssh_surface: None,
                recent_request_ids: Vec::new(),
                target,
            },
            turn: None,
            terminal: Some(pty),
            child_access: None,
        },
        None,
    )
    .ok()
    .unwrap();

    let app = router::<()>()
        .layer(Extension(tenant))
        .layer(Extension(LocalWorkbenchGateway::default()));
    let path = format!("/projects/{project}/cli-workbench/sessions/{session_id}/terminal");
    let peer = ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 1234)));

    let started = Instant::now();
    let poll_app = app.clone();
    let poll_path = format!("{path}?cursor=0&wait_ms=5000");
    let poll = tokio::spawn(async move {
        poll_app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(poll_path)
                    .extension(peer)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    });

    tokio::time::sleep(Duration::from_millis(20)).await;
    let input = CliWorkbenchTerminalInput { bytes: b"hello\n".to_vec(), size: None };
    let write_response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&path)
                .header("content-type", "application/json")
                .extension(peer)
                .body(Body::from(serde_json::to_vec(&input).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(write_response.status(), StatusCode::OK);

    let read_response = tokio::time::timeout(Duration::from_secs(1), poll).await.unwrap().unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(read_response.status(), StatusCode::OK);
    let body = to_bytes(read_response.into_body(), 4096).await.unwrap();
    let output: CliWorkbenchTerminalOutput = serde_json::from_slice(&body).unwrap();
    assert!(!output.bytes.is_empty());
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn cli_workbench_native_display_activity_delegates_without_polluting_recovery() {
    use std::{collections::HashMap, sync::Arc};
    use uuid::Uuid;
    use vw_agent_apps::apps::launch::workbench_pty::{PtySize, WorkbenchPty};
    use vw_api_types::cli_workbench::{
        CliWorkbenchAgentActivity::{self, Idle, NeedsInput, Working},
        CliWorkbenchProject, CliWorkbenchTerminalInput, CliWorkbenchTerminalOutput,
    };

    use super::recovery_store::{
        AttemptOwner, NativeSessionRef, RecoveryLaunch, RecoveryStore, RecoveryTarget,
    };

    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let pty_dir = cwd.join("pty");
    std::fs::create_dir(&pty_dir).unwrap();

    let tenant = TenantScope::new("native-fixture", format!("activity-{}", Uuid::new_v4())).unwrap();
    let project = "activity-project";
    let scope = project_scope(tenant.clone(), project.into()).ok().unwrap();

    struct Cleanup(ProjectScope);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let removed: Vec<_> = {
                let mut workbench = WORKBENCH.lock();
                let ids: Vec<_> = workbench
                    .sessions
                    .iter()
                    .filter(|(_, session)| session.scope == self.0)
                    .map(|(id, _)| id.clone())
                    .collect();
                workbench.deliveries.retain(|(scope, _), _| scope != &self.0);
                ids.into_iter().filter_map(|id| workbench.sessions.remove(&id)).collect()
            };
            drop(removed);
        }
    }
    let _cleanup = Cleanup(scope.clone());

    let spawn_script = |script: &str| {
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", script]).current_dir(&cwd);
        WorkbenchPty::spawn(command, &pty_dir, PtySize { rows: 24, cols: 80 }).unwrap()
    };

    let codex_script = concat!(
        "stty -echo\n",
        "printf '\\033]0;my-repo\\007@1'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]0;⠋ my-repo\\007@2'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]0;✳ my-repo\\007@3'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]0;Codex - Action Required\\007@4'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]0;my-repo\\007@5'\n",
        "IFS= read -r _ || exit 0\n",
    );
    let claude_script = concat!(
        "stty -echo\n",
        "printf '\\033]0;my-repo\\007@1'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]0;⠋ claude\\007@2'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]0;✳ claude\\007@3'\n",
        "IFS= read -r _ || exit 0\n",
    );
    let agy_script = concat!(
        "stty -echo\n",
        "printf '\\033]7501;app=antigravity:state=working\\007@1'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]7501;app=antigravity:state=blocked\\007@2'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]7501;app=antigravity:state=idle\\007@3'\n",
        "IFS= read -r _ || exit 0\n",
    );
    let opencode_script = concat!(
        "stty -echo\n",
        "printf '\\033]7501;app=opencode:state=working\\007@1'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]7501;app=opencode:state=blocked\\007@2'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]7501;app=opencode:state=idle\\007@3'\n",
        "IFS= read -r _ || exit 0\n",
    );
    let non_agent_script = concat!(
        "stty -echo\n",
        "printf '\\033]7501;app=antigravity:state=working\\007'\n",
        "printf '\\033]7501;app=opencode:state=working\\007'\n",
        "printf '\\033]0;⠋ my-repo\\007@1'\n",
        "IFS= read -r _ || exit 0\n",
    );

    let store = Arc::new(RecoveryStore::open(&cwd).unwrap());
    let codex_id = "native-codex-activity";
    let record = store
        .create(
            &scope,
            codex_id,
            RecoveryLaunch {
                host_id: "fixture-host".into(),
                directory: cwd.to_string_lossy().into_owned(),
                target: RecoveryTarget::NativeCodex,
            },
            true,
            AttemptOwner {
                boot_id: Uuid::new_v4(),
                gateway: terminal::process_identity(std::process::id()).unwrap(),
            },
        )
        .unwrap();
    let attempt = record.attempt.unwrap();
    let codex_process = spawn_script(codex_script);
    let codex_child = terminal::process_identity(codex_process.pid()).unwrap();
    store.record_process(&scope, codex_id, attempt.generation, codex_child).unwrap();
    store
        .confirm_native_start(
            &scope,
            codex_id,
            attempt.generation,
            codex_child,
            NativeSessionRef::Codex {
                id: Uuid::new_v4(),
                installation_id: "fixture-codex".into(),
            },
        )
        .unwrap();
    let codex_pty = terminal::recovery_fixture_pty(
        codex_process,
        recovery::TrackedAttempt::new(scope.clone(), codex_id.into(), store.clone(), attempt),
    );

    let managed_id = "managed-codex-activity";
    let claude_id = "native-claude-activity";
    let agy_id = "native-agy-activity";
    let opencode_id = "native-opencode-activity";
    let shell_id = "native-shell-activity";
    let ssh_id = "native-ssh-activity";

    for (id, target, pty) in [
        (
            codex_id,
            CliWorkbenchTarget::NativeCli { app_id: "codex".into() },
            codex_pty.clone(),
        ),
        (
            managed_id,
            CliWorkbenchTarget::ManagedCodex { model: "gpt-5.4".into() },
            terminal::fixture_pty(spawn_script(codex_script)),
        ),
        (
            claude_id,
            CliWorkbenchTarget::NativeCli { app_id: "claude".into() },
            terminal::fixture_pty(spawn_script(claude_script)),
        ),
        (
            agy_id,
            CliWorkbenchTarget::NativeCli { app_id: "agy".into() },
            terminal::fixture_pty(spawn_script(agy_script)),
        ),
        (
            opencode_id,
            CliWorkbenchTarget::NativeCli { app_id: "opencode".into() },
            terminal::fixture_pty(spawn_script(opencode_script)),
        ),
        (shell_id, CliWorkbenchTarget::Shell, terminal::fixture_pty(spawn_script(non_agent_script))),
        (
            ssh_id,
            CliWorkbenchTarget::Ssh { connection_id: "ssh-fixture".into() },
            terminal::fixture_pty(spawn_script(non_agent_script)),
        ),
    ] {
        let _ = insert_session(
            Session {
                scope: scope.clone(),
                acp: None,
                info: CliWorkbenchSession {
                    id: id.into(),
                    project_id: project.into(),
                    directory: cwd.to_string_lossy().into_owned(),
                    state: ProcessState::Running,
                    capabilities: capabilities(&target),
                    agent_activity: None,
                    acp_model_source: None,
                    acp_model: None,
                    reasoning_effort: None,
                    ssh_surface: None,
                    recent_request_ids: Vec::new(),
                    target,
                },
                turn: None,
                terminal: Some(pty),
                child_access: None,
            },
            None,
        )
        .ok()
        .unwrap();
    }

    let app = router::<()>()
        .layer(Extension(tenant.clone()))
        .layer(Extension(LocalWorkbenchGateway::default()));
    let peer = ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 1234)));

    let wait_marker = |session_id: &'static str, marker: &'static [u8]| {
        let app = app.clone();
        async move {
            let mut cursor = 0_u64;
            let mut collected = Vec::new();
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let uri = format!(
                        "/projects/{project}/cli-workbench/sessions/{session_id}/terminal?cursor={cursor}&wait_ms=500"
                    );
                    let response = app
                        .clone()
                        .oneshot(
                            Request::builder()
                                .method("GET")
                                .uri(uri)
                                .extension(peer)
                                .body(Body::empty())
                                .unwrap(),
                        )
                        .await
                        .unwrap();
                    assert_eq!(response.status(), StatusCode::OK);
                    let body = to_bytes(response.into_body(), 16384).await.unwrap();
                    let output: CliWorkbenchTerminalOutput = serde_json::from_slice(&body).unwrap();
                    cursor = output.next;
                    collected.extend(output.bytes);
                    if collected.windows(marker.len()).any(|window| window == marker) {
                        return;
                    }
                    assert!(
                        !output.finished,
                        "session {session_id} exited before marker {marker:?}; output={collected:?}"
                    );
                }
            })
            .await
            .unwrap();
        }
    };

    let advance = |session_id: &'static str| {
        let app = app.clone();
        async move {
            let uri = format!("/projects/{project}/cli-workbench/sessions/{session_id}/terminal");
            let input = CliWorkbenchTerminalInput { bytes: b"\n".to_vec(), size: None };
            let response = app
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .header("content-type", "application/json")
                        .extension(peer)
                        .body(Body::from(serde_json::to_vec(&input).unwrap()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
    };

    let wait_exit = |session_id: &'static str| {
        let app = app.clone();
        async move {
            let mut cursor = 0_u64;
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let uri = format!(
                        "/projects/{project}/cli-workbench/sessions/{session_id}/terminal?cursor={cursor}&wait_ms=500"
                    );
                    let response = app
                        .clone()
                        .oneshot(
                            Request::builder()
                                .method("GET")
                                .uri(uri)
                                .extension(peer)
                                .body(Body::empty())
                                .unwrap(),
                        )
                        .await
                        .unwrap();
                    assert_eq!(response.status(), StatusCode::OK);
                    let body = to_bytes(response.into_body(), 16384).await.unwrap();
                    let output: CliWorkbenchTerminalOutput = serde_json::from_slice(&body).unwrap();
                    cursor = output.next;
                    if output.finished {
                        return;
                    }
                }
            })
            .await
            .unwrap();
        }
    };

    let snapshot = || -> HashMap<String, (ProcessState, Option<CliWorkbenchAgentActivity>)> {
        let mut projects = [CliWorkbenchProject {
            id: project.into(),
            name: "Activity".into(),
            directory: cwd.to_string_lossy().into_owned(),
            sessions: Vec::new(),
        }];
        attach_project_sessions(&mut WORKBENCH.lock(), &tenant, &mut projects, None);
        projects[0]
            .sessions
            .iter()
            .map(|session| (session.id.clone(), (session.state, session.agent_activity)))
            .collect()
    };

    for id in [codex_id, managed_id, claude_id, agy_id, opencode_id, shell_id, ssh_id] {
        wait_marker(id, b"@1").await;
    }
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, None));
    assert_eq!(state[managed_id], (ProcessState::Running, None));
    assert_eq!(state[claude_id], (ProcessState::Running, None));
    assert_eq!(state[agy_id], (ProcessState::Running, Some(Working)));
    assert_eq!(state[opencode_id], (ProcessState::Running, Some(Working)));
    assert_eq!(state[shell_id], (ProcessState::Running, None));
    assert_eq!(state[ssh_id], (ProcessState::Running, None));

    for id in [codex_id, managed_id, claude_id, agy_id, opencode_id] {
        advance(id).await;
        wait_marker(id, b"@2").await;
    }
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, Some(Working)));
    assert_eq!(state[managed_id], (ProcessState::Running, Some(Working)));
    assert_eq!(state[claude_id], (ProcessState::Running, Some(Working)));
    assert_eq!(state[agy_id], (ProcessState::Running, Some(NeedsInput)));
    assert_eq!(state[opencode_id], (ProcessState::Running, Some(NeedsInput)));

    for id in [codex_id, managed_id, claude_id, agy_id, opencode_id] {
        advance(id).await;
        wait_marker(id, b"@3").await;
    }
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, Some(Idle)));
    assert_eq!(state[managed_id], (ProcessState::Running, Some(Idle)));
    assert_eq!(state[claude_id], (ProcessState::Running, Some(Idle)));
    assert_eq!(state[agy_id], (ProcessState::Running, Some(Idle)));
    assert_eq!(state[opencode_id], (ProcessState::Running, Some(Idle)));

    for id in [claude_id, agy_id, opencode_id, shell_id, ssh_id] {
        advance(id).await;
        wait_exit(id).await;
    }
    let state = snapshot();
    assert_eq!(state[claude_id], (ProcessState::Exited, None));
    assert_eq!(state[agy_id], (ProcessState::Exited, None));
    assert_eq!(state[opencode_id], (ProcessState::Exited, None));
    assert_eq!(state[shell_id], (ProcessState::Exited, None));
    assert_eq!(state[ssh_id], (ProcessState::Exited, None));

    for id in [codex_id, managed_id] {
        advance(id).await;
        wait_marker(id, b"@4").await;
    }
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, Some(NeedsInput)));
    assert_eq!(state[managed_id], (ProcessState::Running, Some(NeedsInput)));
    store.observe_activity(&scope, codex_id, attempt.generation, NeedsInput).unwrap();

    for id in [codex_id, managed_id] {
        advance(id).await;
        wait_marker(id, b"@5").await;
    }
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, None));
    assert_eq!(state[managed_id], (ProcessState::Running, None));

    let stop_pty = codex_pty.clone();
    tokio::task::spawn_blocking(move || terminal::stop_recovery_pty(&stop_pty, true))
        .await
        .unwrap();
    assert_eq!(store.get(&scope, codex_id).unwrap().activity, Some(Idle));

    advance(managed_id).await;
    wait_exit(managed_id).await;
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Exited, None));
    assert_eq!(state[managed_id], (ProcessState::Exited, None));
}
