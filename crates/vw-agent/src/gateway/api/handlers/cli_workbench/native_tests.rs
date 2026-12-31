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
        assert_eq!(
            validate_initial_prompt(target, resume, prompt).unwrap_err().0,
            StatusCode::BAD_REQUEST
        );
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
        workbench.sessions.insert(
            id.into(),
            Session {
                scope: project_scope(scope, project.into()).ok().unwrap(),
                acp: None,
                info: CliWorkbenchSession {
                    id: id.into(),
                    project_id: project.into(),
                    directory: "/fixture".into(),
                    capabilities: capabilities(&target),
                    target,
                    agent_activity: None,
                    acp_model_source: None,
                    acp_model: None,
                    acp_native_selection: None,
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
            },
        );
    }
    let mut projects = [CliWorkbenchProject {
        id: "project".into(),
        name: "Project".into(),
        directory: "/fixture".into(),
        sessions: Vec::new(),
    }];
    attach_project_sessions(&mut workbench, &tenant, &mut projects, None);
    assert_eq!(
        projects[0].sessions.iter().map(|session| session.id.as_str()).collect::<Vec<_>>(),
        ["visible"]
    );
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
                    acp_native_selection: None,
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
                acp_native_selection: None,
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

    let app =
        router::<()>().layer(Extension(tenant)).layer(Extension(LocalWorkbenchGateway::default()));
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
async fn cli_workbench_native_activity_is_for_display_only() {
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

    let tenant =
        TenantScope::new("native-fixture", format!("activity-{}", Uuid::new_v4())).unwrap();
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
        "printf '\\033]0;\\007@6'\n",
        "IFS= read -r _ || exit 0\n",
        "printf '\\033]0;my-repo\\007\\033[2J\\033[H\\033[3;1H• Working (2s • esc to interrupt)'\n",
        "printf '\\033[5;1H› Ask Codex to do anything\\033[7;1H  ? for shortcuts  94%% context left@7'\n",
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
            NativeSessionRef::Codex { id: Uuid::new_v4(), installation_id: "fixture-codex".into() },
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
        (codex_id, CliWorkbenchTarget::NativeCli { app_id: "codex".into() }, codex_pty.clone()),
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
        (
            shell_id,
            CliWorkbenchTarget::Shell,
            terminal::fixture_pty(spawn_script(non_agent_script)),
        ),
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
                    acp_native_selection: None,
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
        let mut workbench = WORKBENCH.lock();
        attach_project_sessions(&mut workbench, &tenant, &mut projects, None);
        let listed = list_project_sessions(&mut workbench, &scope, None);
        let activity = |session: &CliWorkbenchSession| {
            (session.id.clone(), session.state, session.agent_activity)
        };
        assert!(projects[0].sessions.iter().map(activity).eq(listed.iter().map(activity)));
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

    advance(codex_id).await;
    wait_marker(codex_id, b"@2").await;
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, Some(Working)));
    assert_eq!(state[managed_id], (ProcessState::Running, None));

    for id in [managed_id, claude_id, agy_id, opencode_id] {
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

    for id in [codex_id, managed_id] {
        advance(id).await;
        wait_marker(id, b"@6").await;
    }
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, None));
    assert_eq!(state[managed_id], (ProcessState::Running, None));

    // The screen says Working, but shutdown must still observe only the project title.
    for id in [codex_id, managed_id] {
        advance(id).await;
        wait_marker(id, b"@7").await;
    }
    let state = snapshot();
    assert_eq!(state[codex_id], (ProcessState::Running, Some(Working)));
    assert_eq!(state[managed_id], (ProcessState::Running, Some(Working)));

    for process_state in [ProcessState::Stopping, ProcessState::Disconnected] {
        {
            let mut workbench = WORKBENCH.lock();
            let session = workbench.sessions.get_mut(managed_id).unwrap();
            session.info.state = process_state;
            session.info.agent_activity = Some(Working);
        }
        let state = snapshot();
        assert_eq!(state[managed_id], (process_state, None));
        assert_eq!(state[codex_id], (ProcessState::Running, Some(Working)));
    }
    WORKBENCH.lock().sessions.get_mut(managed_id).unwrap().info.state = ProcessState::Running;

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

#[cfg(target_os = "macos")]
#[tokio::test]
async fn cli_workbench_native_full_catalog_forty_six_identities_matrix() {
    use std::{
        collections::{BTreeMap, BTreeSet, HashMap, HashSet},
        io::Write,
    };
    use uuid::Uuid;
    use vw_agent_apps::apps::{
        acp_projection::catalog_with_acp,
        catalog::{app_id_key, catalog},
        launch::workbench_pty::{PtySize, WorkbenchPty},
    };
    use vw_api_app_identity::{AppId, AppRuntimeKind};
    use vw_api_types::cli_workbench::{
        CliWorkbenchAgentActivity::{self, Idle, NeedsInput, Working},
        CliWorkbenchProject, CliWorkbenchTerminalOutput,
    };

    struct AppMatrixSpec {
        supported: bool,
        stages: [String; 4],
    }

    let projected = catalog_with_acp();
    let adapters: HashSet<_> = projected
        .iter()
        .filter(|app| app.metadata.runtime_kinds.contains(&AppRuntimeKind::AcpAdapter))
        .map(|app| app.metadata.id)
        .collect();
    assert_eq!(adapters.len(), 43);
    let ids: HashSet<_> =
        projected.into_iter().chain(catalog()).map(|app| app.metadata.id).collect();
    assert_eq!(ids.len(), 46);
    assert_eq!(ids.iter().filter(|id| id.is_workbench_catalog_cli()).count(), 41);
    let (interactive, excluded): (HashSet<_>, HashSet<_>) =
        ids.into_iter().partition(|id| id.is_workbench_catalog_cli() || *id == AppId::ShiJu);
    assert_eq!(
        excluded,
        HashSet::from([
            AppId::ClaudeDesktop,
            AppId::CorustAgent,
            AppId::DeepAgents,
            AppId::GlmAgent,
        ])
    );
    for &id in interactive.iter().filter(|&&id| id != AppId::ShiJu) {
        assert_eq!(gateway_agent_apps::launch::workbench_catalog_cli(&app_id_key(id)), Ok(id));
    }
    for &id in &excluded {
        assert_eq!(
            gateway_agent_apps::launch::workbench_catalog_cli(&app_id_key(id)),
            Err(StatusCode::UNPROCESSABLE_ENTITY),
        );
    }
    let catalog_keys: BTreeSet<_> = interactive.into_iter().map(app_id_key).collect();
    assert_eq!(catalog_keys.len(), 42);
    assert!(catalog_keys.contains("shiju"));

    let oc_border = "─".repeat(40);
    let oc_footer = " agent main | session wb-1 | claude-sonnet-4-6 | deliver:off | tokens 1k/200k";

    let mut specs: BTreeMap<&str, AppMatrixSpec> = BTreeMap::from([
        (
            "agy",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]0;shiju\x07\x1b]7501;state=working:app=opencode\x07Antigravity booting"
                        .into(),
                    "\x1b]7501;state=working:app=antigravity\x07".into(),
                    "\x1b]7501;state=blocked:app=antigravity\x07".into(),
                    "\x1b]7501;state=idle:app=antigravity\x07".into(),
                ],
            },
        ),
        (
            "opencode",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]0;opencode\x07OpenCode booting".into(),
                    "\x1b[?1049h\x1b[2J\x1b[24;1H■■■■ thinking · esc to interrupt".into(),
                    "\x1b[2J\x1b[22;1H△ Permission required\x1b[24;1H⇆ select  enter confirm"
                        .into(),
                    OPENCODE_READY.into(),
                ],
            },
        ),
        (
            "claude",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]0;shiju\x07\x1b[2J\x1b[1;1HClaude Code starting...".into(),
                    "\x1b[2J\x1b[18;1H✻ Reading files… (2s · esc to interrupt)\
                     \x1b[20;1H────────────────────\x1b[21;1H❯ \
                     \x1b[22;1H────────────────────\
                     \x1b[23;1H  ⏵⏵ bypass permissions on (shift+tab to cycle)"
                        .into(),
                    "\x1b[2J\x1b[18;1H────────────────────\x1b[19;1HDo you want to proceed?\
                     \x1b[21;1H❯ 1. Yes\x1b[22;1H  2. No\x1b[23;1HEsc to cancel"
                        .into(),
                    "\x1b[2J\x1b[20;1H────────────────────\x1b[21;1H❯ \
                     \x1b[22;1H────────────────────\
                     \x1b[23;1H  ⏵⏵ bypass permissions on (shift+tab to cycle)"
                        .into(),
                ],
            },
        ),
        (
            "codex",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]0;shiju\x07\x1b[2J\x1b[1;1HOpenAI Codex".into(),
                    "\x1b[2J\x1b[20;1H• Working (3s • esc to interrupt)\
                     \x1b[22;1H› \x1b[23;1H  ? for shortcuts · 98% context left"
                        .into(),
                    "\x1b[2J\x1b[19;1HWould you like to run the following command?\
                     \x1b[21;1H› 1. Yes, proceed\x1b[22;1H  2. No\
                     \x1b[23;1HPress enter to confirm or esc to cancel"
                        .into(),
                    "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts · 97% context left".into(),
                ],
            },
        ),
        (
            "gemini",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]0;Gemini CLI (shiju)\x07\x1b[2J\x1b[1;1HInitializing Gemini CLI..."
                        .into(),
                    "\x1b]0;✦  Working… (shiju)\x07\x1b[2J\
                     \x1b[20;1H⠋ Thinking... (esc to cancel, 2s)\
                     \x1b[22;1H *   Type your message or @path/to/file\
                     \x1b[24;1H ~/shiju  gemini-2.5-pro (98% context left)"
                        .into(),
                    "\x1b]0;✋  Action Required (shiju)\x07\x1b[2J\
                     \x1b[21;1H ● 1. app-launch\x1b[22;1H ○ 2. vw-agent\
                     \x1b[24;1H Enter to submit · Esc to cancel"
                        .into(),
                    "\x1b]0;◇  Ready (shiju)\x07\x1b[2J\
                     \x1b[22;1H *   Type your message or @path/to/file\
                     \x1b[24;1H ~/shiju  gemini-2.5-pro (98% context left)"
                        .into(),
                ],
            },
        ),
        (
            "grokbuild",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]7501;state=working:app=grok\x07\x1b[2J\x1b[1;1HGrok starting...".into(),
                    "\x1b]0;⠋ Responding · grok\x07\x1b[?1049h\x1b[2J\
                     \x1b[21;1H ⠋ Responding… │ Grok 4.6 │ 14% ctx [stop]\
                     \x1b[23;1H > Type a message..."
                        .into(),
                    "\x1b]0;⚠ Action Required · grok\x07\x1b[2J\
                     \x1b[20;1H ● 1. Option A\x1b[21;1H ○ 2. Other (type your own answer)\
                     \x1b[23;1H ←/→ question  ↑/↓ navigate  enter confirm  esc cancel"
                        .into(),
                    "\x1b]0;grok\x07\x1b[2J\x1b[22;1H agent idle │ Grok 4.6\
                     \x1b[23;1H > Type a message..."
                        .into(),
                ],
            },
        ),
        (
            "hermes",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b[2J\x1b[1;1HHermes Agent booting...".into(),
                    "\x1b]0;⏳ turn · claude-sonnet-4-5 · ~/shiju\x07\x1b[?1049h\x1b[2J\
                     \x1b[22;1H ─ pondering · 3s │ claude-sonnet-4-5\
                     \x1b[23;1H ❯  Ctrl+C to interrupt…"
                        .into(),
                    "\x1b]0;⚠ clarify · claude-sonnet-4-5\x07\x1b[2J\
                     \x1b[20;1H Other (type your answer)\
                     \x1b[22;1H ↑/↓ select · Enter confirm · Esc/Ctrl+C cancel\
                     \x1b[23;1H ─ waiting │ claude-sonnet-4-5"
                        .into(),
                    "\x1b]0;✓ · claude-sonnet-4-5 · ~/shiju\x07\x1b[2J\
                     \x1b[22;1H ─ ready │ claude-sonnet-4-5\x1b[23;1H ❯ "
                        .into(),
                ],
            },
        ),
        (
            "pi",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]7501;state=working:id=subagent-1:app=pi\x1b\\Pi starting...".into(),
                    "\x1b]7501;state=working:app=pi\x1b\\".into(),
                    "\x1b]7501;state=blocked:app=pi:kind=permission\x1b\\".into(),
                    "\x1b]7501;state=done:app=pi\x1b\\".into(),
                ],
            },
        ),
        (
            "kimi",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]7501;state=working:id=agent-1:app=kimi-code\x1b\\Kimi starting...".into(),
                    "\x1b]7501;state=working:app=kimi-code\x1b\\".into(),
                    "\x1b]7501;state=blocked:app=kimi-code:kind=question\x1b\\".into(),
                    "\x1b]7501;state=idle:app=kimi-code\x1b\\".into(),
                ],
            },
        ),
        (
            "omp",
            AppMatrixSpec {
                supported: true,
                stages: [
                    "\x1b]7501;state=working:id=subagent-1:app=omp\x1b\\Oh My Pi starting..."
                        .into(),
                    "\x1b]0;π ⠋ shiju\x07\x1b]7501;state=working:app=omp\x1b\\".into(),
                    "\x1b]0;π ! shiju\x07\x1b]7501;state=blocked:kind=question:app=omp\x1b\\"
                        .into(),
                    "\x1b]0;π > shiju\x07\x1b]7501;state=done:app=omp\x1b\\".into(),
                ],
            },
        ),
        (
            "openclaw",
            AppMatrixSpec {
                supported: true,
                stages: [
                    format!(
                        "\x1b[2J\x1b[H\x1b]9;4;3;0\x1b\\ openclaw tui\r\n connecting | idle\r\n\
                         {oc_footer}\r\n{oc_border}\r\n \r\n{oc_border}"
                    ),
                    format!(
                        "\x1b[2J\x1b[H openclaw tui\r\n ⠋ running • 1s | gateway connected\r\n\
                         {oc_footer}\r\n{oc_border}\r\n \r\n{oc_border}"
                    ),
                    format!(
                        "\x1b[2J\x1b[H plugin approval: Update workflow\r\n Severity: Warning\r\n\
                         \x20→ Allow once\r\n ⠹ running • 2s | connected\r\n\
                         {oc_footer}\r\n{oc_border}\r\n \r\n{oc_border}"
                    ),
                    format!(
                        "\x1b[2J\x1b[H openclaw tui\r\n gateway connected | idle\r\n\
                         {oc_footer}\r\n{oc_border}\r\n \r\n{oc_border}"
                    ),
                ],
            },
        ),
        (
            "mcode",
            AppMatrixSpec {
                supported: false,
                stages: [
                    "\x1b]0;⠋ my-repo\x07\x1b]9;4;1;50\x07\
                     \x1b]7501;state=working:app=mcode\x07\
                     \x1b]7501;state=working:app=mimo-code\x07"
                        .into(),
                    "\x1b]7501;state=working:app=antigravity\x07\
                     \x1b[?1049h\x1b[2J\x1b[24;1H■■■■ thinking · esc to interrupt"
                        .into(),
                    "\x1b]7501;state=blocked:app=opencode\x07\
                     \x1b]0;✋  Action Required (shiju)\x07"
                        .into(),
                    "\x1b]0;✳ my-repo\x07\x1b]7501;state=idle:app=pi\x07".into(),
                ],
            },
        ),
        (
            "dsh",
            AppMatrixSpec {
                supported: false,
                stages: [
                    "\x1b]0;⠋ claude\x07\x1b]9;4;3\x07\x1b]7501;state=working:app=dsh\x07".into(),
                    "\x1b]7501;state=working:app=kimi-code\x07\x1b[2J\
                     \x1b[20;1H• Working (3s • esc to interrupt)\x1b[22;1H› "
                        .into(),
                    "\x1b]7501;state=blocked:app=omp\x07\x1b]0;Codex - Action Required\x07".into(),
                    "\x1b]0;◇  Ready (shiju)\x07\x1b]7501;state=idle:app=antigravity\x07".into(),
                ],
            },
        ),
    ]);

    assert_eq!(specs.len(), 13);
    let report = |key: &str, state: &str| format!("\x1b]7501;state={state}:app={key}\x07");
    let redraw = |text: &str| format!("\x1b[2J\x1b[18;1H{text}");
    let dirac = |activity: &str, status: &str| {
        format!(
            "\x1b[2J\x1b[H{activity}\r\n╭──────────────────╮\r\n│                  │\r\n╰──────────────────╯\r\n\
             Act · Ctrl+↑↓ prompts\r\np: m  {status}\r\nrepo\r\nAuto-approve all disabled"
        )
    };
    for (key, working, blocked, idle) in [
        (
            "shiju",
            redraw(
                "• ⠋ Working (0s • esc to interrupt)\r\n\r\n› Compose a ShiJu task\r\n  esc interrupt",
            ),
            redraw(
                "Command\r\n$ echo ok\r\nRun command?\r\n› 1. Allow\r\n  2. Deny\r\n  3. Cancel",
            ),
            redraw("› Compose a ShiJu task\r\n  ? shortcuts"),
        ),
        (
            "copilot",
            "\x1b]9;4;3;0\x07".into(),
            redraw(
                "\x1b]9;4;0\x071. Yes\r\n2. No, and tell Copilot what to do differently\r\nenter to select · esc to cancel",
            ),
            redraw("/ commands · ? help"),
        ),
        (
            "cursor",
            redraw("Add a follow-up    ctrl+c to stop"),
            redraw("Read this file?\r\nAllow once (y)\r\nSkip (esc or n)"),
            redraw("Plan, search, build anything"),
        ),
        (
            "droid",
            "\x1b]9;4;3;\x07".into(),
            redraw(
                "\x1b]9;4;0\x07Trust this folder?\r\n1. Trust this folder\r\n2. Exit without trusting\r\nEnter to confirm · Esc to exit",
            ),
            redraw("Try \"Write unit tests for this file\""),
        ),
        (
            "auggie",
            redraw("⠋ Working (2s • esc to interrupt)"),
            redraw("● Yes, submit answers\r\n  No, edit answers"),
            redraw("› Try 'how do I log an error?' or type / for commands\r\n? to show shortcuts"),
        ),
        (
            "autohand",
            "\x1b]0;⠙ demo · Autohand\x07".into(),
            "\x1b]0;◐ demo · Autohand\x07".into(),
            "\x1b]0;✓ Autohand Code\x07".into(),
        ),
        (
            "mimo-code",
            "\x1b[?1049h\x1b[2J\x1b[18;1H🛸              esc interrupt".into(),
            redraw("△ Permission required\r\nAllow once  Allow always  Reject"),
            redraw("@ attach file  $ subagent  / commands"),
        ),
        (
            "qoder",
            "\x1b]0;✦ demo | Working   \x07".into(),
            "\x1b]2;▲ demo | Action Required\x07".into(),
            "\x1b]0;◇ demo | Ready\x07".into(),
        ),
        (
            "trae",
            report("traecli", "working"),
            redraw(
                "\x1b]7501;state=clear:app=traecli\x07Ready to submit your answers?\r\n\
                 1. Submit answers\r\n2. Cancel\r\nEnter to select · Tab/Arrow keys to navigate · Esc to cancel",
            ),
            report("traecli", "idle"),
        ),
        (
            "nova",
            redraw("● Running tool... (2 seconds)"),
            redraw("Press Enter to finish\r\nEsc cancel & stop • ←/→ steps • ↑/↓ focus"),
            report("nova", "idle"),
        ),
        ("dimcode", "\x1b]9;4;3;0\x07".into(), "\x1b]9;4;4;100\x07".into(), report("dim", "idle")),
        (
            "dirac",
            dirac("⠋ Acting... (1s · esc to interrupt)", ""),
            dirac(
                "│ Permission required │\r\n│ y approve  n deny │\r\n╰──────────────────╯",
                "Needs input",
            ),
            dirac("Earlier: Needs input", "Done"),
        ),
    ] {
        assert!(
            specs
                .insert(
                    key,
                    AppMatrixSpec {
                        supported: true,
                        stages: ["booting".into(), working, blocked, idle],
                    }
                )
                .is_none()
        );
    }
    assert_eq!(specs.values().filter(|spec| spec.supported).count(), 23);
    let protocol_only: Vec<_> =
        catalog_keys.iter().map(String::as_str).filter(|key| !specs.contains_key(key)).collect();
    assert_eq!(protocol_only.len(), 17);
    for &key in &protocol_only {
        specs.insert(key, AppMatrixSpec {
            supported: true,
            stages: [
                "\x1b]0;✦ demo | Working\x07\x1b]9;4;3;0\x07\x1b]7501;state=working:app=codex\x07\
                 ⠋ Working (2s • esc to interrupt)\r\nPermission required".into(),
                report(key, "working"),
                report(key, "blocked"),
                report(key, "idle"),
            ],
        });
    }
    assert_eq!(
        specs.keys().copied().collect::<BTreeSet<_>>(),
        catalog_keys.iter().map(String::as_str).collect::<BTreeSet<_>>(),
    );

    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let pty_dir = cwd.join("pty");
    std::fs::create_dir(&pty_dir).unwrap();

    let tenant = TenantScope::new("native-fixture", format!("matrix-{}", Uuid::new_v4())).unwrap();
    let project = "matrix-project";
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

    let mut writers: HashMap<String, std::fs::File> = HashMap::new();
    let mut cursors: HashMap<String, u64> = HashMap::new();

    for app_key in &catalog_keys {
        let fifo = cwd.join(format!("{app_key}.fifo"));
        let c_fifo = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c_fifo.as_ptr(), 0o600) }, 0);

        let mut command = std::process::Command::new("/bin/cat");
        command.arg(&fifo).current_dir(&cwd);
        let process =
            WorkbenchPty::spawn(command, &pty_dir, PtySize { rows: 24, cols: 80 }).unwrap();
        let tx = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();

        let session_id = format!("matrix-{app_key}");
        let target = CliWorkbenchTarget::NativeCli { app_id: app_key.clone() };
        let _ = insert_session(
            Session {
                scope: scope.clone(),
                acp: None,
                info: CliWorkbenchSession {
                    id: session_id.clone(),
                    project_id: project.into(),
                    directory: cwd.to_string_lossy().into_owned(),
                    state: ProcessState::Running,
                    capabilities: capabilities(&target),
                    agent_activity: None,
                    acp_model_source: None,
                    acp_model: None,
                    acp_native_selection: None,
                    reasoning_effort: None,
                    ssh_surface: None,
                    recent_request_ids: Vec::new(),
                    target,
                },
                turn: None,
                terminal: Some(terminal::fixture_pty(process)),
                child_access: None,
            },
            None,
        )
        .ok()
        .unwrap();

        writers.insert(app_key.clone(), tx);
        cursors.insert(session_id, 0);
    }

    let app = router::<()>()
        .layer(Extension(tenant.clone()))
        .layer(Extension(LocalWorkbenchGateway::default()));
    let peer = ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 1234)));

    let emit_stage =
        |app_key: &str, frame: &str, tag: &str, writers: &mut HashMap<String, std::fs::File>| {
            let sentinel = format!("\x1b]9;sync-{tag}\x07");
            let tx = writers.get_mut(app_key).unwrap();
            tx.write_all(frame.as_bytes()).unwrap();
            tx.write_all(sentinel.as_bytes()).unwrap();
            tx.flush().unwrap();
            sentinel.into_bytes()
        };

    async fn wait_for_sentinel(
        app: &Router,
        peer: ConnectInfo<std::net::SocketAddr>,
        project: &str,
        session_id: &str,
        cursor: &mut u64,
        sentinel: &[u8],
    ) {
        let mut collected = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let uri = format!(
                    "/projects/{project}/cli-workbench/sessions/{session_id}/terminal?cursor={}&wait_ms=500",
                    *cursor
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
                let body = to_bytes(response.into_body(), 32768).await.unwrap();
                let output: CliWorkbenchTerminalOutput = serde_json::from_slice(&body).unwrap();
                *cursor = output.next;
                collected.extend(output.bytes);
                if collected.windows(sentinel.len()).any(|w| w == sentinel) {
                    return;
                }
                assert!(
                    !output.finished,
                    "session {session_id} exited before sentinel {sentinel:?}; bytes={collected:?}"
                );
            }
        })
        .await
        .unwrap();
    }

    async fn wait_for_exit(
        app: &Router,
        peer: ConnectInfo<std::net::SocketAddr>,
        project: &str,
        session_id: &str,
        cursor: &mut u64,
    ) {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let uri = format!(
                    "/projects/{project}/cli-workbench/sessions/{session_id}/terminal?cursor={}&wait_ms=500",
                    *cursor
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
                let body = to_bytes(response.into_body(), 32768).await.unwrap();
                let output: CliWorkbenchTerminalOutput = serde_json::from_slice(&body).unwrap();
                *cursor = output.next;
                if output.finished {
                    return;
                }
            }
        })
        .await
        .unwrap();
    }

    let snapshot = || -> HashMap<String, (ProcessState, Option<CliWorkbenchAgentActivity>)> {
        let mut projects = [CliWorkbenchProject {
            id: project.into(),
            name: "Matrix".into(),
            directory: cwd.to_string_lossy().into_owned(),
            sessions: Vec::new(),
        }];
        attach_project_sessions(&mut WORKBENCH.lock(), &tenant, &mut projects, None);
        assert_eq!(projects[0].sessions.len(), 42);
        projects[0]
            .sessions
            .iter()
            .map(|session| (session.id.clone(), (session.state, session.agent_activity)))
            .collect()
    };

    // Even a matching OSC report must not give a desktop or stdio bridge an activity slot.
    let mut rejected_reports = String::new();
    for id in &excluded {
        rejected_reports.push_str(&report(&app_id_key(*id), "working"));
    }
    let sentinel = emit_stage("shiju", &rejected_reports, "excluded", &mut writers);
    wait_for_sentinel(
        &app,
        peer,
        project,
        "matrix-shiju",
        cursors.get_mut("matrix-shiju").unwrap(),
        &sentinel,
    )
    .await;
    {
        let workbench = WORKBENCH.lock();
        let pty = workbench.sessions["matrix-shiju"].terminal.as_ref().unwrap();
        for id in &excluded {
            assert_eq!(pty.agent_activity(&app_id_key(*id)), None, "{id:?}");
        }
    }

    let stage_expectations = [None, Some(Working), Some(NeedsInput), Some(Idle)];
    for (stage_idx, expected_supported) in stage_expectations.into_iter().enumerate() {
        let tag = format!("s{stage_idx}");
        for app_key in &catalog_keys {
            let spec = &specs[app_key.as_str()];
            let sentinel = emit_stage(app_key, &spec.stages[stage_idx], &tag, &mut writers);
            let session_id = format!("matrix-{app_key}");
            wait_for_sentinel(
                &app,
                peer,
                project,
                &session_id,
                cursors.get_mut(&session_id).unwrap(),
                &sentinel,
            )
            .await;
        }
        let state = snapshot();
        for app_key in &catalog_keys {
            let session_id = format!("matrix-{app_key}");
            let expected_activity =
                if specs[app_key.as_str()].supported { expected_supported } else { None };
            assert_eq!(
                state[&session_id],
                (ProcessState::Running, expected_activity),
                "stage {stage_idx} mismatch for native app `{app_key}`",
            );
        }
    }

    for &key in &protocol_only {
        let id = format!("matrix-{key}");
        let sentinel = emit_stage(key, &report(key, "clear"), "clear", &mut writers);
        wait_for_sentinel(&app, peer, project, &id, cursors.get_mut(&id).unwrap(), &sentinel).await;
    }
    let cleared = snapshot();
    for key in protocol_only {
        assert_eq!(cleared[&format!("matrix-{key}")], (ProcessState::Running, None), "{key}");
    }

    // Verify strong-protocol Working -> per-app clear on Kimi (`app=kimi-code`) settles immediately
    // while the child process is still running, without a 700ms weak-working hold.
    let kimi_session = "matrix-kimi".to_owned();
    let s_work =
        emit_stage("kimi", "\x1b]7501;state=working:app=kimi-code\x1b\\", "kwork", &mut writers);
    wait_for_sentinel(
        &app,
        peer,
        project,
        &kimi_session,
        cursors.get_mut(&kimi_session).unwrap(),
        &s_work,
    )
    .await;
    assert_eq!(snapshot()[&kimi_session], (ProcessState::Running, Some(Working)));

    let s_clear =
        emit_stage("kimi", "\x1b]7501;state=clear:app=kimi-code\x1b\\", "kclear", &mut writers);
    wait_for_sentinel(
        &app,
        peer,
        project,
        &kimi_session,
        cursors.get_mut(&kimi_session).unwrap(),
        &s_clear,
    )
    .await;
    assert_eq!(snapshot()[&kimi_session], (ProcessState::Running, None));

    // Re-enter active state before exit so we prove child termination zeroes `agent_activity`.
    for app_key in &catalog_keys {
        if specs[app_key.as_str()].supported {
            let spec = &specs[app_key.as_str()];
            let working = match app_key.as_str() {
                "nova" => report("nova", "working"),
                "dimcode" => report("dim", "working"),
                _ => spec.stages[1].clone(),
            };
            let sentinel = emit_stage(app_key, &working, "preexit", &mut writers);
            let session_id = format!("matrix-{app_key}");
            wait_for_sentinel(
                &app,
                peer,
                project,
                &session_id,
                cursors.get_mut(&session_id).unwrap(),
                &sentinel,
            )
            .await;
        }
    }
    let pre_exit = snapshot();
    for app_key in &catalog_keys {
        let session_id = format!("matrix-{app_key}");
        let expected = specs[app_key.as_str()].supported.then_some(Working);
        assert_eq!(pre_exit[&session_id], (ProcessState::Running, expected));
    }

    drop(writers);
    for app_key in &catalog_keys {
        let session_id = format!("matrix-{app_key}");
        wait_for_exit(&app, peer, project, &session_id, cursors.get_mut(&session_id).unwrap())
            .await;
    }
    let exited = snapshot();
    for app_key in &catalog_keys {
        let session_id = format!("matrix-{app_key}");
        assert_eq!(
            exited[&session_id],
            (ProcessState::Exited, None),
            "exited session `{app_key}` must clear agent_activity to None",
        );
    }
}

#[cfg(target_os = "macos")]
const OPENCODE_READY: &str = "\x1b[2J\x1b[21;1H┃ Build\x1b[22;1H┃ \
    \x1b[23;1H╹▀▀▀▀▀▀▀▀\x1b[24;1Htab agents  ctrl+p commands";

#[cfg(target_os = "macos")]
#[tokio::test]
async fn cli_workbench_activity_mixed_background_sessions() {
    use super::super::cli_workbench_tests::request;
    use vw_agent_apps::apps::launch::workbench_pty::{PtySize, WorkbenchPty};
    use vw_api_types::cli_workbench::{
        CliWorkbenchAgentActivity::{Idle, NeedsInput, Working},
        CliWorkbenchProject, CliWorkbenchTerminalOutput,
    };

    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "mixed-activity").unwrap();
    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let pty_dir = cwd.join("pty");
    std::fs::create_dir(&pty_dir).unwrap();
    let (record, _) = crate::project::from_directory(&tenant, &cwd).await.unwrap();
    let project = record.id.to_string();
    let other = "mixed-other";
    let path = format!("/v1/projects/{project}/cli-workbench/sessions");

    struct Cleanup(TenantScope);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let mut workbench = WORKBENCH.lock();
            let ids = workbench
                .sessions
                .iter()
                .filter(|(_, s)| s.scope.tenant_scope() == &self.0)
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            let removed =
                ids.iter().filter_map(|id| workbench.sessions.remove(id)).collect::<Vec<_>>();
            drop(workbench);
            drop(removed);
        }
    }
    let _cleanup = Cleanup(tenant.clone());
    crate::config::update_global_for_tenant(
        &tenant,
        json!({
            "agents":{"acp-claude":{"enabled":true,"defaults":{"full_access":false}}}
        }),
    )
    .await
    .unwrap();
    let (status, acp) = request(
        &tenant,
        "POST",
        &path,
        json!({
            "target":{"kind":"acp","agent":"acp-claude"}, "acp":{"model_source":"cli_local"}
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let acp_id = acp["id"].as_str().unwrap();

    // Each newline releases one frame. No echo, sleeps or product binaries.
    let spawn = |project: &str, id: &str, app: Option<&str>, frames: &[&str]| {
        let mut command = std::process::Command::new("/bin/sh");
        command
            .current_dir(&cwd)
            .args([
                "-c",
                r#"stty -echo || exit 1
               for frame in "$@"; do
                   printf '%s' "$frame"
                   IFS= read -r line || exit 1
               done"#,
                "fixture",
            ])
            .args(frames);
        let process =
            WorkbenchPty::spawn(command, &pty_dir, PtySize { rows: 24, cols: 80 }).unwrap();
        let target = match app {
            Some(app_id) => CliWorkbenchTarget::NativeCli { app_id: app_id.into() },
            None => CliWorkbenchTarget::Shell,
        };
        let _ = insert_session(
            Session {
                scope: project_scope(tenant.clone(), project.into()).ok().unwrap(),
                acp: None,
                info: CliWorkbenchSession {
                    id: id.into(),
                    project_id: project.into(),
                    directory: cwd.to_string_lossy().into_owned(),
                    state: ProcessState::Running,
                    capabilities: capabilities(&target),
                    target,
                    agent_activity: None,
                    acp_model_source: None,
                    acp_model: None,
                    acp_native_selection: None,
                    reasoning_effort: None,
                    ssh_surface: None,
                    recent_request_ids: Vec::new(),
                },
                turn: None,
                terminal: Some(terminal::fixture_pty(process)),
                child_access: None,
            },
            None,
        )
        .ok()
        .unwrap();
    };
    let boot = "\x1b]0;opencode\x07OpenCode booting";
    let work = "\x1b[2J\x1b[24;1H■■■■ thinking · esc to interrupt";
    let ask = "\x1b[2J\x1b[22;1H△ Permission required\x1b[24;1H⇆ select  enter confirm";
    let redraw = format!("\x1b[2J\x1b[H{work}");
    let frames = [boot, work, ask, &redraw, OPENCODE_READY, work];
    let claude = ["\x1b]0;⠋ claude\x07", "\x1b]0;✳ claude\x07"];
    let reports = [
        "\x1b]7501;app=opencode:state=working\x07",
        "\x1b]7501;app=opencode:state=blocked\x07",
        "\x1b]7501;app=opencode:state=working\x07",
        "\x1b]7501;app=opencode:state=idle\x07",
    ];
    let mini = [
        "\x1b]7501;state=working:app=mcode\x1b\\",
        "\x1b]7501;state=blocked:kind=permission:app=mcode\x1b\\",
        "\x1b]7501;state=done:app=mcode\x1b\\",
    ];
    spawn(&project, "mixed-open", Some("opencode"), &frames);
    spawn(&project, "mixed-claude", Some("claude"), &claude);
    spawn(&project, "mixed-shell", None, &reports[..1]);
    spawn(&project, "mixed-mini", Some("mcode"), &mini);
    spawn(other, "mixed-root", Some("opencode"), &reports);

    let app = router::<()>()
        .layer(Extension(tenant.clone()))
        .layer(Extension(LocalWorkbenchGateway::default()));
    let peer = ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 1234)));
    let advance = |project: &str, id: &str, cols: u16| {
        let uri = format!("/projects/{project}/cli-workbench/sessions/{id}/terminal");
        let app = app.clone();
        async move {
            let body = json!({"bytes":[10],"size":{"rows":24,"cols":cols}});
            let response = app
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .extension(peer)
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
    };
    let read = |project: &str, id: &str, offset: usize, frame: &str| {
        let uri = format!("/projects/{project}/cli-workbench/sessions/{id}/terminal");
        let app = app.clone();
        let expected = frame.as_bytes().to_vec();
        async move {
            tokio::time::timeout(Duration::from_secs(5), async {
                let mut cursor = offset;
                loop {
                    let response = app
                        .clone()
                        .oneshot(
                            Request::builder()
                                .uri(format!("{uri}?cursor={cursor}&wait_ms=500"))
                                .extension(peer)
                                .body(Body::empty())
                                .unwrap(),
                        )
                        .await
                        .unwrap();
                    assert_eq!(response.status(), StatusCode::OK);
                    let bytes = to_bytes(response.into_body(), 32768).await.unwrap();
                    let out: CliWorkbenchTerminalOutput = serde_json::from_slice(&bytes).unwrap();
                    assert!(!out.truncated);
                    assert_eq!(out.start, cursor as u64);
                    let begin = cursor - offset;
                    cursor += out.bytes.len();
                    assert_eq!(out.next, cursor as u64);
                    assert_eq!(out.bytes.as_slice(), &expected[begin..cursor - offset]);
                    if expected.is_empty() {
                        if out.finished {
                            break;
                        }
                    } else {
                        assert!(!out.finished);
                        if cursor - offset == expected.len() {
                            break;
                        }
                    }
                }
            })
            .await
            .unwrap();
        }
    };

    read(&project, "mixed-shell", 0, reports[0]).await;
    let mut history = String::new();
    let mut root_cursor = 0;
    let mut mini_cursor = 0;
    for (step, activity) in
        [None, Some(Working), Some(NeedsInput), Some(Working), Some(Idle), Some(Working), None]
            .into_iter()
            .enumerate()
    {
        if step > 0 {
            advance(&project, "mixed-open", if step == 2 { 100 } else { 80 }).await;
            if step < reports.len() {
                advance(other, "mixed-root", 80).await;
            }
            if step < mini.len() {
                advance(&project, "mixed-mini", 80).await;
            }
        }
        if step == 2 {
            advance(&project, "mixed-claude", 80).await;
        }
        if step == 0 || step == 2 {
            read(
                &project,
                "mixed-claude",
                if step == 0 { 0 } else { claude[0].len() },
                claude[step / 2],
            )
            .await;
        }
        if let Some(frame) = reports.get(step) {
            read(other, "mixed-root", root_cursor, frame).await;
            root_cursor += frame.len();
        }
        if let Some(frame) = mini.get(step) {
            read(&project, "mixed-mini", mini_cursor, frame).await;
            mini_cursor += frame.len();
        }
        // A background tab has no terminal reader to drive status refresh.
        if matches!(step, 1 | 2 | 4) {
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let (status, list) = request(&tenant, "GET", &path, Value::Null).await;
                    assert_eq!(status, StatusCode::OK);
                    let open = list
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|session| session["id"] == "mixed-open")
                        .unwrap();
                    if open["agent_activity"] == json!(activity) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
        }
        let frame = frames.get(step).copied().unwrap_or("");
        read(&project, "mixed-open", history.len(), frame).await;
        history.push_str(frame);
        let exited = step == frames.len();
        if exited {
            spawn(&project, "mixed-new", Some("opencode"), &[boot]);
            read(&project, "mixed-new", 0, boot).await;
        }

        for reconnect in [false, true] {
            if reconnect && !exited {
                read(&project, "mixed-open", 0, &history).await;
            }
            let (status, list) = request(&tenant, "GET", &path, Value::Null).await;
            assert_eq!(status, StatusCode::OK);
            let mut projects = [project.as_str(), other].map(|id| CliWorkbenchProject {
                id: id.into(),
                name: "Mixed".into(),
                directory: cwd.to_string_lossy().into_owned(),
                sessions: Vec::new(),
            });
            attach_project_sessions(&mut WORKBENCH.lock(), &tenant, &mut projects, None);
            assert_eq!(json!(projects[0].sessions), list);
            assert_eq!(projects[1].sessions.len(), 1);
            let remote = &projects[1].sessions[0];
            assert_eq!(remote.id, "mixed-root");
            assert_eq!(
                remote.agent_activity,
                Some([Working, NeedsInput, Working, Idle][step.min(3)])
            );
            let sessions = &projects[0].sessions;
            assert_eq!(sessions.len(), if exited { 6 } else { 5 });
            let check = |id: &str, state, expected| {
                let session = sessions.iter().find(|s| s.id == id).unwrap();
                assert_eq!(session.project_id, project);
                assert_eq!(
                    (session.state, session.agent_activity),
                    (state, expected),
                    "{id} step {step}"
                );
            };
            check(acp_id, ProcessState::Ready, None);
            check("mixed-shell", ProcessState::Running, None);
            check(
                "mixed-claude",
                ProcessState::Running,
                Some(if step < 2 { Working } else { Idle }),
            );
            check(
                "mixed-mini",
                ProcessState::Running,
                Some([Working, NeedsInput, Idle][step.min(2)]),
            );
            check(
                "mixed-open",
                if exited { ProcessState::Exited } else { ProcessState::Running },
                activity,
            );
            if exited {
                check("mixed-new", ProcessState::Running, None);
            }
        }
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn cli_workbench_native_registered_cli_outside_default_path_is_discovered_and_launched() {
    use std::os::unix::fs::PermissionsExt;
    use vw_agent_apps::apps::discovery::registry::NativeCliRegistry;

    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;

    let tenant = TenantScope::new("workbench-fixture", "registered-cli").unwrap();
    let home = agent_paths::paths().home.canonicalize().unwrap();
    let workspace = home.join("registered-cli-project");
    std::fs::create_dir_all(&workspace).unwrap();

    let outside = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let outside_bin_dir = outside.path().canonicalize().unwrap().join("isolated-tools");
    std::fs::create_dir_all(&outside_bin_dir).unwrap();
    let sigit_bin = outside_bin_dir.join("sigit");
    std::fs::write(&sigit_bin, "#!/bin/sh\nprintf 'sigit 3.1.4\\n'\n").unwrap();
    std::fs::set_permissions(&sigit_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let registry_path = agent_paths::paths().config.join("native-cli-registry.json");
    NativeCliRegistry::new(&registry_path)
        .set(local_app_auth::HOST_ID, vw_api_app_identity::AppId::Sigit, &sigit_bin)
        .unwrap();

    let apps = gateway_agent_apps::launch::workbench_native_apps(&tenant);
    assert!(apps.iter().any(|app| app.id == "sigit"));

    let cmd = gateway_agent_apps::launch::workbench_command(
        &tenant,
        &CliWorkbenchTarget::NativeCli { app_id: "sigit".into() },
        workspace.to_str().unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(cmd.get_program(), sigit_bin.as_os_str());
    let path_env = cmd
        .get_envs()
        .find_map(|(k, v)| (k == "PATH").then_some(v).flatten())
        .expect("PATH must be present on workbench command");
    assert_eq!(std::env::split_paths(path_env).next().as_deref(), Some(outside_bin_dir.as_path()));
}

#[test]
fn projects_etag_matching_supports_strong_weak_lists_and_wildcard() {
    let current = "\"v3-0123456789abcdef\"";
    assert!(etag_matches(current, current));
    assert!(etag_matches("W/\"v3-0123456789abcdef\"", current));
    assert!(etag_matches("\"v1-0000\", \"v3-0123456789abcdef\"", current));
    assert!(etag_matches("*", current));
    assert!(!etag_matches("\"v2-0123456789abcdef\"", current));
    assert!(!etag_matches("", current));
}
