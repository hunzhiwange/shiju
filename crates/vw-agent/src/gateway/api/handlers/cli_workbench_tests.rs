use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use vw_api_transport::{COMPANY_ID_HEADER, PLATFORM_ID_HEADER, TenantScope};

pub(super) async fn request(
    tenant: &TenantScope,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = crate::gateway::router::build_router(Vec::new())
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .header(PLATFORM_ID_HEADER, tenant.platform_id().as_ref())
                .header(COMPANY_ID_HEADER, tenant.company_id().as_ref())
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 131_072).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn cli_workbench_acp_lists_sessions_for_registered_project() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "list").unwrap();
    let root = tempfile::tempdir().unwrap();
    let (project, _) = crate::project::from_directory(
        &tenant,
        root.path().canonicalize().unwrap().to_str().unwrap(),
    )
    .await
    .unwrap();
    let path = format!("/v1/projects/{}/cli-workbench/sessions", project.id);
    let (status, body) = request(&tenant, "GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!([]));

    let (status, body) =
        request(&tenant, "POST", &path, json!({"target": {"kind": "acp", "agent": "acp-codex"}}))
            .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "invalid_request");

    for model in ["", "auto", "provider/", "/model", "provider/model "] {
        let (status, body) = request(
            &tenant,
            "POST",
            &path,
            json!({"target": {"kind": "acp", "agent": "acp-codex"},
                "acp": {"model_source": "session_model", "model": model}}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["message"], "model must be a provider/model reference");
    }
    let (status, body) = request(
        &tenant,
        "POST",
        &path,
        json!({"target": {"kind": "acp", "agent": "acp-codex"},
            "acp": {"model_source": "cli_local", "model": "provider/model"}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["message"], "model requires the session_model source");

    let (status, body) = request(
        &tenant,
        "POST",
        &path,
        json!({"target": {"kind": "acp", "agent": "acp-missing-workbench-fixture"},
            "acp": {"model_source": "cli_local"}}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["code"], "not_found");
    assert_eq!(request(&tenant, "GET", &path, Value::Null).await.1, json!([]));

    let directory = gateway_project::encode_path_segment(&project.worktree);
    let path = format!("/v1/cli-workbench/projects?directory={directory}");
    let (status, body) = request(&tenant, "GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["preferred_project"], json!(project.id.as_str()));
    let entry = body["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == project.id.as_str())
        .unwrap();
    assert_eq!(entry["sessions"], json!([]));
    assert!(entry.get("git").is_none());

    let nested = root.path().join("nested directory");
    std::fs::create_dir(&nested).unwrap();
    let directory = gateway_project::encode_path_segment(nested.to_str().unwrap());
    let path = format!("/v1/cli-workbench/projects?directory={directory}");
    let (status, body) = request(&tenant, "GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["preferred_project"], json!(project.id.as_str()));
}

#[tokio::test]
async fn cli_workbench_catalog_recovers_legacy_submodule_checkout() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "legacy-submodule").unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let legacy_worktree = root.join(".git/modules/packages");
    let checkout = root.join("packages/app-web");
    let unrelated = root.join("unrelated");
    std::fs::create_dir_all(&checkout).unwrap();
    git2::Repository::init(&unrelated).unwrap();
    git2::Repository::init_opts(
        legacy_worktree.join("app-web"),
        git2::RepositoryInitOptions::new().no_dotgit_dir(true).mkpath(true).workdir_path(&checkout),
    )
    .unwrap();

    let project = agent_project::Info {
        id: "legacy-submodule".into(),
        worktree: legacy_worktree.to_str().unwrap().into(),
        vcs: Some(agent_project::Vcs::Git),
        name: None,
        icon: None,
        commands: None,
        time: agent_project::TimeInfo { created: 0, updated: 0, initialized: None },
        sandboxes: vec![unrelated.to_str().unwrap().into(), checkout.to_str().unwrap().into()],
    };
    agent_project::runtime_store().unwrap().create(&tenant, &project).unwrap();

    let directory = gateway_project::encode_path_segment(checkout.to_str().unwrap());
    let path = format!("/v1/cli-workbench/projects?directory={directory}");
    let (status, body) = request(&tenant, "GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["preferred_project"], json!(project.id.as_str()));
    let entry = body["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == project.id.as_str())
        .unwrap();
    assert_eq!(entry["directory"], json!(checkout.to_str().unwrap()));
}

#[tokio::test]
async fn cli_workbench_catalog_returns_the_full_gateway_project_list() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "catalog").unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut ids = Vec::new();
    for index in 0..12 {
        let directory = root.path().join(format!("project-{index}"));
        std::fs::create_dir(&directory).unwrap();
        let (project, _) =
            crate::project::from_directory(&tenant, directory.canonicalize().unwrap())
                .await
                .unwrap();
        ids.push(project.id);
    }
    ids.sort();

    for (route, field) in [
        ("/v1/cli-workbench/projects?catalog_only=true", "projects"),
        ("/v1/cli-workbench/projects", "projects"),
        ("/v1/projects?limit=100", "items"),
    ] {
        let (status, body) = request(&tenant, "GET", route, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let mut returned: Vec<_> = body[field]
            .as_array()
            .unwrap()
            .iter()
            .map(|project| project["id"].as_str().unwrap())
            .collect();
        returned.sort();
        assert_eq!(returned, ids.iter().map(String::as_str).collect::<Vec<_>>());
    }
}

#[tokio::test]
async fn cli_workbench_resolves_unregistered_directory_once() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "resolve").unwrap();
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().canonicalize().unwrap();
    let nested = directory.join("nested");
    std::fs::create_dir(&nested).unwrap();
    assert!(agent_project::list(&tenant).await.unwrap().is_empty());

    let route = "/v1/cli-workbench/projects/resolve";
    let body = json!({"directory": directory});
    let ((status, project), concurrent) = tokio::join!(
        request(&tenant, "POST", route, body.clone()),
        request(&tenant, "POST", route, body),
    );
    assert_eq!(status, StatusCode::OK, "{project}");
    assert_eq!(concurrent, (StatusCode::OK, project.clone()));
    let id = project.as_str().unwrap();
    let (status, resolved) = request(&tenant, "POST", route, json!({"directory": nested})).await;
    assert_eq!(status, StatusCode::OK, "{resolved}");
    assert_eq!(resolved, project);
    let missing = directory.join("missing");
    let (status, rejected) = request(&tenant, "POST", route, json!({"directory": missing})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(rejected["code"], "invalid_request");

    let projects = agent_project::list(&tenant).await.unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].id.as_str(), id);
    assert_eq!(projects[0].worktree, directory.to_str().unwrap());
    let sessions = format!("/v1/projects/{id}/cli-workbench/sessions");
    assert_eq!(request(&tenant, "GET", &sessions, Value::Null).await, (StatusCode::OK, json!([])));
}

#[cfg(unix)]
pub(super) const ACP_PEER: &str = r#"
import json, os, sys, urllib.request, uuid

def send(frame):
    print(json.dumps(dict(jsonrpc='2.0', **frame)), flush=True)

def complete(prompt, answer):
    send(dict(method='session/update', params=dict(sessionId=prompt['params']['sessionId'],
        update=dict(sessionUpdate='agent_message_chunk', content=dict(type='text', text=answer)))))
    send(dict(id=prompt['id'], result=dict(stopReason='end_turn')))

def update_tool(prompt, kind, status):
    send(dict(method='session/update', params=dict(sessionId=prompt['params']['sessionId'],
        update=dict(sessionUpdate=kind, toolCallId='fixture-call',
                    kind='edit', title='Fixture edit', status=status))))

previous, pending = None, None
for line in sys.stdin:
    req = json.loads(line)
    method = req.get('method')
    if len(sys.argv) > 2:
        with open(sys.argv[2], 'a') as out:
            if method:
                out.write(method + ':' + req.get('params', {}).get('sessionId', '') + '\n')
        if method in ('session/load', 'session/resume') and os.path.exists(os.path.join(os.path.dirname(__file__), 'unsupported')):
            send(dict(id=req['id'], error=dict(code=-32601, message='Method not found')))
            continue
        if method == 'session/load':
            previous = req['id']
            send(dict(method='session/update', params=dict(sessionId=req['params']['sessionId'],
                update=dict(sessionUpdate='agent_message_chunk', content=dict(type='text', text='old history')))))
    if method is None and pending and req.get('id') == f"permission-{pending['id']}":
        outcome = req['result']['outcome']
        if outcome.get('optionId') == 'allow':
            update_tool(pending, 'tool_call_update', 'completed')
            complete(pending, 'second result')
        else:
            assert outcome.get('optionId') == 'reject' or outcome['outcome'] == 'cancelled', req
            send(dict(id=pending['id'], result=dict(stopReason='cancelled')))
        pending = None
        continue
    if method == 'session/cancel':
        if pending:
            send(dict(id=pending['id'], result=dict(stopReason='cancelled')))
            pending = None
        continue
    if 'id' not in req or method is None:
        continue
    result = {}
    if method == 'initialize':
        result = dict(protocolVersion=1, agentCapabilities=dict(loadSession=True), authMethods=[])
    elif method == 'session/new':
        result = dict(sessionId=str(uuid.uuid4()))
    if method in ('session/new', 'session/load'):
        result['modes'] = dict(currentModeId='default',
            availableModes=[dict(id='default', name='Restricted fixture')])
    if method == 'session/prompt':
        marker = req['params']['prompt'][-1]['text']
        prefix = '<current_user_request>\n'
        suffix = '\n</current_user_request>'
        if marker.endswith(suffix) and prefix in marker:
            marker = marker.rsplit(prefix, 1)[-1][:-len(suffix)]
        assert marker in ('first turn', 'second turn')
        with open(sys.argv[1], 'a') as out:
            out.write(marker + '\n')
        if marker == 'first turn':
            context = json.loads(os.environ['SHIJU_WORKBENCH_CONTEXT'])
            assert 'VIBEWINDOW_SERVER_PASSWORD' not in os.environ
            url = f"http://127.0.0.1:{context['port']}/v1/projects/{context['project_id']}/cli-workbench/sessions"
            query = urllib.request.Request(url, headers={'Authorization': 'Bearer ' + context['token']})
            opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            with opener.open(query, timeout=2) as response:
                assert any(entry['state'] == 'running' for entry in json.load(response))
            previous = req['id']
            complete(req, 'first result')
        elif marker == 'second turn':
            assert previous is not None, 'workbench did not keep the original ACP process'
            send(dict(id=previous, result=dict(stopReason='end_turn')))
            pending = req
            update_tool(req, 'tool_call', 'in_progress')
            send(dict(id=f"permission-{req['id']}", method='session/request_permission',
                params=dict(sessionId=req['params']['sessionId'],
                    toolCall=dict(toolCallId='fixture-call', kind='edit', title='Fixture edit'),
                    options=[dict(optionId='allow', kind='allow_once', name='Allow'),
                             dict(optionId='reject', kind='reject_once', name='Reject')])))
        continue
    send(dict(id=req['id'], result=result))
"#;

#[cfg(unix)]
pub(super) async fn run_isolated_acp_peer_test(test: &str) -> bool {
    const CHILD: &str = "SHIJU_WORKBENCH_ACP_PEER_TEST";
    if std::env::var_os(CHILD).is_some() {
        return false;
    }
    let home = tempfile::tempdir().unwrap();
    let test = test.split_once("::").unwrap().1;
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", home.path())
            .env("TMPDIR", home.path())
            .env("VIBEWINDOW_TEST_ROOT", home.path())
            .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
            .env("VW_RECOVERY_WINDOW_HTTP", "1")
            .env(CHILD, "1")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .expect("isolated workbench ACP test timed out")
    .expect("launch isolated workbench ACP test");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        if line.starts_with("ACP snapshot | ") {
            eprintln!("{line}");
        }
    }
    true
}

#[cfg(unix)]
pub(super) async fn wait_for_state(
    tenant: &TenantScope,
    path: &str,
    accept: impl Fn(&Value) -> bool,
) -> Value {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        let mut revision = 0;
        loop {
            let events = format!("{path}/events?after_revision={revision}");
            let (status, message) = request(tenant, "GET", &events, Value::Null).await;
            assert_eq!(status, StatusCode::OK, "{message}");
            if accept(&message) {
                return message;
            }
            assert!(
                message["state"] != "completed" && message["state"] != "failed",
                "unexpected terminal state {message}"
            );
            revision = message["revision"].as_u64().unwrap();
        }
    })
    .await
    .expect("workbench subscription timed out")
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_workbench_acp_routes_isolate_projects_and_correlate_approved_turns() {
    if run_isolated_acp_peer_test(concat!(
        module_path!(),
        "::cli_workbench_acp_routes_isolate_projects_and_correlate_approved_turns"
    ))
    .await
    {
        return;
    }
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "turns").unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path().canonicalize().unwrap();
    let foreign = tempfile::tempdir().unwrap();
    let foreign_root = foreign.path().canonicalize().unwrap();
    let (project, _) = crate::project::from_directory(&tenant, &root).await.unwrap();
    let (other, _) = crate::project::from_directory(&tenant, &foreign_root).await.unwrap();
    let script = root.join("peer.py");
    let calls = root.join("prompts.txt");
    std::fs::write(&script, ACP_PEER).unwrap();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({"agents": {"acp-claude": {"defaults": {"full_access": false}}}}),
    )
    .await
    .unwrap();
    crate::config::update_project_for_tenant(
        &tenant,
        &root,
        json!({
            "acp": {"claude": {
                "command": "python3",
                "args": [script, calls],
                "env": {"VIBEWINDOW_SERVER_PASSWORD": "fixture-host-password"}
            }}
        }),
    )
    .await
    .unwrap();

    let sessions = format!("/v1/projects/{}/cli-workbench/sessions", project.id);
    let foreign_sessions = format!("/v1/projects/{}/cli-workbench/sessions", other.id);
    let target = json!({"kind": "acp", "agent": "acp-claude"});
    let acp = json!({"model_source": "cli_local"});
    let (status, _) = request(
        &tenant,
        "POST",
        &sessions,
        json!({"target": target, "directory": foreign_root, "acp": acp}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    #[cfg(target_os = "linux")]
    {
        let (status, rejected) = request(
            &tenant,
            "POST",
            &sessions,
            json!({"target": target, "acp": {"model_source": "session_model"}}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{rejected}");
        assert_eq!(rejected["code"], "invalid_request");
        assert_eq!(rejected["message"], "ACP model source unavailable");
        assert!(!calls.exists());
    }
    for target in [json!({"kind": "shell"}), json!({"kind": "native_cli", "app_id": "claude"})] {
        let (status, body) = request(&tenant, "POST", &sessions, json!({"target": target})).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["code"], "unavailable");
    }
    let (status, session) =
        request(&tenant, "POST", &sessions, json!({"target": target, "acp": acp})).await;
    assert_eq!(status, StatusCode::CREATED, "{session}");
    let id = session["id"].as_str().unwrap();
    let route = format!("{sessions}/{id}");
    let send = format!("{route}/messages");
    let first = json!({"request_id": "first", "text": "first turn"});
    let second = json!({"request_id": "second", "text": "second turn"});
    let (status, _) =
        request(&tenant, "POST", &format!("{foreign_sessions}/{id}/messages"), first.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, rejected) = request(
        &tenant,
        "POST",
        &sessions,
        json!({"target": target, "acp": acp, "auto_resume": true}),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{rejected}");
    assert_eq!(rejected["code"], "unavailable");
    let (status, _) = request(
        &TenantScope::new("workbench-fixture", "foreign").unwrap(),
        "POST",
        &send,
        first.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, accepted) = request(&tenant, "POST", &send, first.clone()).await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    assert_eq!(accepted["state"], "accepted");
    assert_eq!(accepted["id"]["target_session_id"], id);
    assert_eq!(accepted["id"]["sender_user_id"], tenant.user_id().as_ref());
    let first_path = format!("{send}/first");
    let first_result =
        wait_for_state(&tenant, &first_path, |value| value["state"] == "completed").await;
    assert_eq!(first_result["turn_id"], accepted["turn_id"]);
    assert_eq!(first_result["output"], "first result");
    let (status, duplicate) = request(&tenant, "POST", &send, first).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(duplicate, first_result);
    let (status, conflict) =
        request(&tenant, "POST", &send, json!({"request_id": "first", "text": "changed"})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["code"], "request_conflict");

    let (status, accepted) = request(&tenant, "POST", &send, second.clone()).await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    let second_path = format!("{send}/second");
    let pending = wait_for_state(&tenant, &second_path, |value| {
        value["state"] == "waiting_for_approval"
            && value["transcript"].as_str().is_some_and(|transcript| {
                transcript.contains("\"toolCallId\":\"fixture-call\"")
                    && transcript.contains("\"status\":\"running\"")
            })
    })
    .await;
    assert_ne!(pending["turn_id"], first_result["turn_id"]);
    assert_eq!(pending["turn_id"], accepted["turn_id"]);
    assert_eq!(pending["output"], "");
    let (status, duplicate) = request(&tenant, "POST", &send, second).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(duplicate, pending);
    let (status, rejected) =
        request(&tenant, "POST", &send, json!({"request_id": "third", "text": "third turn"})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(rejected["code"], "awaiting_approval");
    let (status, listed) = request(&tenant, "GET", &sessions, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["recent_request_ids"], json!(["first", "second"]));
    let (_, foreign) = request(&tenant, "GET", &foreign_sessions, Value::Null).await;
    assert_eq!(foreign, json!([]));
    let permission = pending["approval_request_id"].as_str().unwrap();
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("directory", root.to_str().unwrap())
        .finish();
    let permission_path = format!("/v1/permission/{permission}/reply?{query}");
    let foreign_query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("directory", foreign_root.to_str().unwrap())
        .finish();
    let foreign_permission = format!("/v1/permission/{permission}/reply?{foreign_query}");
    let (status, reply) =
        request(&tenant, "POST", &foreign_permission, json!({"reply": "once"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{reply}");
    let (status, reply) =
        request(&tenant, "POST", &format!("{foreign_sessions}/{id}/stop"), Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{reply}");
    assert_eq!(request(&tenant, "GET", &second_path, Value::Null).await.1, pending);
    let (status, reply) =
        request(&tenant, "POST", &permission_path, json!({"reply": "once"})).await;
    assert_eq!(status, StatusCode::OK, "{reply}");

    let second_result =
        wait_for_state(&tenant, &second_path, |value| value["state"] == "completed").await;
    assert_eq!(second_result["turn_id"], pending["turn_id"]);
    assert_ne!(second_result["assistant_message_id"], first_result["assistant_message_id"]);
    assert_eq!(second_result["output"], "second result");
    let transcript = second_result["transcript"].as_str().unwrap();
    assert!(transcript.contains("\"status\":\"completed\""));
    assert!(transcript.ends_with("second result"));
    assert_eq!(second_result["approval_history"], json!([permission]));
    assert_eq!(request(&tenant, "GET", &first_path, Value::Null).await.1, first_result);
    let (status, projects) =
        request(&tenant, "GET", "/v1/cli-workbench/projects", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let entry = projects["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == project.id.as_str())
        .unwrap();
    assert_eq!(entry["sessions"][0]["recent_request_ids"], json!(["first", "second"]));
    assert_eq!(std::fs::read_to_string(&calls).unwrap(), "first turn\nsecond turn\n");

    let (status, third) =
        request(&tenant, "POST", &send, json!({"request_id": "third", "text": "second turn"}))
            .await;
    assert_eq!(status, StatusCode::OK, "{third}");
    let third_path = format!("{send}/third");
    let pending =
        wait_for_state(&tenant, &third_path, |value| value["state"] == "waiting_for_approval")
            .await;
    let cancelled_permission = pending["approval_request_id"].as_str().unwrap();
    assert_ne!(cancelled_permission, permission);

    let foreign_calls = foreign_root.join("prompts.txt");
    crate::config::update_project_for_tenant(
        &tenant,
        &foreign_root,
        json!({"acp": {"claude": {"command": "python3", "args": [script, foreign_calls]}}}),
    )
    .await
    .unwrap();
    let (status, foreign_session) =
        request(&tenant, "POST", &foreign_sessions, json!({"target": target, "acp": acp})).await;
    assert_eq!(status, StatusCode::CREATED, "{foreign_session}");
    let foreign_id = foreign_session["id"].as_str().unwrap();
    let foreign_route = format!("{foreign_sessions}/{foreign_id}");

    let (status, _) = request(&tenant, "POST", &format!("{route}/stop"), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let cancelled = wait_for_state(&tenant, &third_path, |value| value["state"] == "failed").await;
    assert_eq!(cancelled["turn_id"], third["turn_id"]);
    assert_eq!(cancelled["error"], "cancelled");
    assert!(cancelled["approval_request_id"].is_null());
    let expired = format!("/v1/permission/{cancelled_permission}/reply?{query}");
    let (status, reply) = request(&tenant, "POST", &expired, json!({"reply": "once"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{reply}");
    let (status, closed) =
        request(&tenant, "POST", &send, json!({"request_id": "fourth", "text": "fourth turn"}))
            .await;
    assert_eq!(status, StatusCode::GONE);
    assert_eq!(closed["code"], "closed");
    for (path, expected_id) in [(&sessions, id), (&foreign_sessions, foreign_id)] {
        let (status, list) = request(&tenant, "GET", path, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["id"], expected_id);
        // The stopped session may still be closing. Compare stable snapshots below.
    }
    let foreign_send = format!("{foreign_route}/messages");
    let (status, reply) = request(
        &tenant,
        "POST",
        &foreign_send,
        json!({"request_id": "first", "text": "first turn"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let foreign_first = wait_for_state(&tenant, &format!("{foreign_send}/first"), |value| {
        value["state"] == "completed"
    })
    .await;
    assert_eq!(foreign_first["id"]["target_session_id"], foreign_id);
    assert_eq!(foreign_first["output"], "first result");
    assert_eq!(std::fs::read_to_string(foreign_calls).unwrap(), "first turn\n");
    let (status, reply) =
        request(&tenant, "POST", &format!("{foreign_route}/stop"), Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let (_, list) = request(&tenant, "GET", &sessions, Value::Null).await;
            let (_, foreign_list) = request(&tenant, "GET", &foreign_sessions, Value::Null).await;
            if list[0]["state"] == "exited" && foreign_list[0]["state"] == "exited" {
                let (status, catalog) =
                    request(&tenant, "GET", "/v1/cli-workbench/projects", Value::Null).await;
                assert_eq!(status, StatusCode::OK);
                assert_acp_projection(&catalog, project.id.as_str(), &list);
                assert_acp_projection(&catalog, other.id.as_str(), &foreign_list);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("ACP process did not exit");
    assert_eq!(std::fs::read_to_string(calls).unwrap(), "first turn\nsecond turn\nsecond turn\n");
}

// Compare the entire sorted list, including visibility and request history.
// A second catalog read models a client reattaching without sending a prompt.
pub(super) fn assert_acp_projection(catalog: &Value, project: &str, list: &Value) {
    let mut matches =
        catalog["projects"].as_array().unwrap().iter().filter(|row| row["id"] == project);
    assert_eq!(&matches.next().unwrap()["sessions"], list);
    assert!(matches.next().is_none());
    for session in list.as_array().unwrap() {
        assert_eq!(session["project_id"], project);
        assert_eq!(session["target"]["kind"], "acp");
        assert!(session["agent_activity"].is_null());
        for other in catalog["projects"].as_array().unwrap().iter().filter(|p| p["id"] != project) {
            assert!(other["sessions"].as_array().unwrap().iter().all(|s| s["id"] != session["id"]));
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn cli_workbench_acp_activity_snapshot_all_profiles() {
    let keys = acp_agent_registry::agent_registry::built_in_agent_labels()
        .map(|(key, _)| key)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(keys.len(), 43);
    assert!(keys.contains(acp_agent_registry::EMPLOYEE_ACP_BACKEND));

    // Each fixture owns process-wide config and a fresh gateway. Require one
    // successful test per exact filter, including the two-project wire peer.
    let handlers = module_path!().rsplit_once("::").unwrap().0;
    for test in [
        "cli_workbench::acp_activity_tests::cli_workbench_acp_external_activity_by_backend",
        "cli_workbench::employee::employee_activity_tests::cli_workbench_employee_activity_is_scoped_between_turns",
        "cli_workbench_tests::cli_workbench_acp_routes_isolate_projects_and_correlate_approved_turns",
    ] {
        assert!(run_isolated_acp_peer_test(&format!("{handlers}::{test}")).await);
    }
}
