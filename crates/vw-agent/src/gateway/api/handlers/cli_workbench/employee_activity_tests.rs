use super::*;
use crate::gateway::api::handlers::cli_workbench_tests::{
    assert_acp_projection, run_isolated_acp_peer_test,
};
use crate::session::llm::employee_context::TEST_EXECUTABLE;
use acp_agent_registry::EMPLOYEE_ACP_PROFILE;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use std::{fs, os::unix::fs::PermissionsExt};
use tower::ServiceExt;

const OWNER: Option<&str> = Some("fixture-owner");
const OTHER: Option<&str> = Some("fixture-other");

// The host release supplies shiju employee-acp. Only the external control uses
// a configurable command. Keep each prompt open until the gateway assertions finish.
const PEER: &str = r#"#!/usr/bin/env python3
import json, pathlib, sys, time
root = pathlib.Path(__file__).parent
employee = len(sys.argv) > 1 and sys.argv[1] == 'employee-acp'
if employee:
    assert sys.argv[2:6] == ['--employee-id', 'worker-1', '--employee-kind', 'private']
    with (root / 'launches').open('a') as log:
        log.write('start\n')
def send(**frame):
    print(json.dumps(dict(jsonrpc='2.0', **frame)), flush=True)
def wait(name):
    for _ in range(1500):
        if (root / name).exists():
            return
        time.sleep(.02)
    raise TimeoutError()
for line in sys.stdin:
    req = json.loads(line)
    if 'id' not in req:
        continue
    method = req.get('method')
    result = {}
    if method == 'initialize':
        result = dict(protocolVersion=1, agentCapabilities=dict(loadSession=True), authMethods=[])
    elif method == 'session/new':
        result = dict(sessionId='worker-session' if employee else 'control-session')
    elif method == 'session/prompt':
        params = req['params']
        turn = params['prompt'][0]['text']
        assert turn in ('first', 'second', 'control')
        (root / (turn + '.pending')).touch()
        wait(turn + '.resume')
        send(method='session/update', params=dict(sessionId=params['sessionId'],
            update=dict(sessionUpdate='agent_message_chunk', content=dict(type='text', text=turn))))
        result = dict(stopReason='end_turn')
    send(id=req['id'], result=result)
    if method == 'session/prompt' and not employee:
        wait('close')
        break
"#;

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: Value,
    expected: StatusCode,
) -> Value {
    let mut req =
        Request::builder().method(method).uri(path).header("content-type", "application/json");
    if let Some(key) = key {
        req = req.header(SHIJU_CREDENTIAL_HEADER, key);
    }
    let response =
        app.clone().oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), expected, "{method} {path}");
    let bytes = to_bytes(response.into_body(), 131_072).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn state(app: &Router, sessions: &str, id: &str, key: Option<&str>) -> Value {
    let list = call(app, "GET", sessions, key, Value::Null, StatusCode::OK).await;
    list.as_array().unwrap().iter().find(|s| s["id"] == id).unwrap()["state"].clone()
}

async fn employee_snapshot(app: &Router, sessions: &str, id: &str, expected: &str) {
    let list = call(app, "GET", sessions, OWNER, Value::Null, StatusCode::OK).await;
    let row = list.as_array().unwrap().iter().find(|s| s["id"] == id).unwrap();
    assert_eq!(row["state"], expected);
    assert_eq!(row["target"]["agent"], EMPLOYEE_ACP_PROFILE);
    assert_eq!(row["acp_model_source"], "cli_local");
    for _ in 0..2 {
        let catalog =
            call(app, "GET", "/cli-workbench/projects", OWNER, Value::Null, StatusCode::OK).await;
        assert_acp_projection(&catalog, row["project_id"].as_str().unwrap(), &list);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_workbench_employee_activity_is_scoped_between_turns() {
    if run_isolated_acp_peer_test(concat!(
        module_path!(),
        "::cli_workbench_employee_activity_is_scoped_between_turns"
    ))
    .await
    {
        return;
    }
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _config = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("employee-workbench", "local-company").unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let foreign = tempfile::tempdir().unwrap();
    let root = workspace.path().canonicalize().unwrap();
    let (project, _) = crate::project::from_directory(&tenant, &root).await.unwrap();
    let (other, _) =
        crate::project::from_directory(&tenant, foreign.path().canonicalize().unwrap())
            .await
            .unwrap();
    assert_ne!(project.id, other.id);
    let peer = root.join("peer.py");
    fs::write(&peer, PEER).unwrap();
    fs::set_permissions(&peer, fs::Permissions::from_mode(0o700)).unwrap();
    let mut profile = agent_config::catalog::merged_agent_catalog(&Default::default())
        .remove(EMPLOYEE_ACP_PROFILE)
        .unwrap();
    profile.enabled = true;
    crate::config::update_global_for_tenant(
        &tenant,
        json!({
            "agents": {(EMPLOYEE_ACP_PROFILE):profile}
        }),
    )
    .await
    .unwrap();
    crate::config::update_project_for_tenant(
        &tenant,
        &root,
        json!({
            "acp":{"claude":{"command":"python3","args":[peer]}}
        }),
    )
    .await
    .unwrap();
    *TEST_EXECUTABLE.lock() = Some((tenant.clone(), peer));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let upstream = Router::new().route(
        "/iam/api/v1/me",
        get(|headers: HeaderMap| async move {
            let user = match headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
                OWNER => "101",
                OTHER => "102",
                _ => return (StatusCode::UNAUTHORIZED, Json(json!({}))),
            };
            (
                StatusCode::OK,
                Json(json!({"code":200,"message":"","data":{
                    "user_id":user,"company_id":"42","account_id":user,"account_name":"fixture",
                    "name":"fixture","source_type":"manual","external_user_id":"",
                    "allow_console_login":true,"status":"enabled"
                }})),
            )
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client = shiju_client::account::ShijuAccountClient::with_base_urls(&base, &base).unwrap();
    let app = router::<()>()
        .layer(Extension(tenant.clone()))
        .layer(Extension(employee_account::LocalEmployeeGateway))
        .layer(Extension(ConnectInfo("127.0.0.1:12345".parse::<SocketAddr>().unwrap())));
    let sessions = format!("/projects/{}/cli-workbench/sessions", project.id);
    let other_sessions = format!("/projects/{}/cli-workbench/sessions", other.id);
    employee_account::TEST_CLIENT
        .scope(client, async {
            exercise(&app, &tenant, &root, &sessions, &other_sessions).await;
        })
        .await;
    server.abort();
    TEST_EXECUTABLE.lock().take();
}

async fn exercise(app: &Router, tenant: &TenantScope, root: &FsPath, sessions: &str, other: &str) {
    use StatusCode as Code;
    let employee = json!({
        "target":{"kind":"acp","agent":EMPLOYEE_ACP_PROFILE},
        "acp":{"model_source":"cli_local","employee_target":{"employee_id":"worker-1","kind":"private"}}
    });
    let external =
        json!({"target":{"kind":"acp","agent":"acp-claude"},"acp":{"model_source":"cli_local"}});
    let mut missing = employee.clone();
    missing["acp"] = external["acp"].clone();
    let mut mismatch = employee.clone();
    mismatch["target"] = external["target"].clone();
    let mut wrong_source = employee.clone();
    wrong_source["acp"]["model_source"] = json!("session_model");
    for invalid in [missing, mismatch, wrong_source] {
        call(app, "POST", sessions, OWNER, invalid, Code::BAD_REQUEST).await;
    }
    for key in [None, Some("fixture-invalid")] {
        call(app, "POST", sessions, key, employee.clone(), Code::UNAUTHORIZED).await;
    }
    let created = call(app, "POST", sessions, OWNER, employee.clone(), Code::CREATED).await;
    let id = created["id"].as_str().unwrap();
    employee_snapshot(app, sessions, id, "ready").await;
    let mut changed = employee["acp"].clone();
    changed["employee_target"]["kind"] = json!("shared");
    let options: CliWorkbenchAcpOptions = serde_json::from_value(changed).unwrap();
    let mut parts = Request::builder()
        .extension(employee_account::LocalEmployeeGateway)
        .extension(ConnectInfo("127.0.0.1:12345".parse::<SocketAddr>().unwrap()))
        .header(SHIJU_CREDENTIAL_HEADER, OWNER.unwrap())
        .body(())
        .unwrap()
        .into_parts()
        .0;
    let owner = EmployeeRequest::from_request_parts(&mut parts, &()).await.unwrap();
    let project = created["project_id"].as_str().unwrap().to_owned();
    let session = id.to_owned();
    let workspace = root.to_owned();
    let account = tenant.clone();
    let denied =
        Host::with_tenant_instance(tenant.clone(), root.to_str().unwrap().into(), move || {
            Box::pin(async move {
                Ok(validate_acp_start(
                    &project,
                    &session,
                    EMPLOYEE_ACP_PROFILE,
                    &options,
                    &workspace,
                    false,
                    &account,
                    &owner,
                )
                .await)
            })
        })
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(denied.0, Code::BAD_REQUEST);

    let send = format!("{sessions}/{id}/messages");
    let mut previous: Option<(Value, String)> = None;
    for turn in ["first", "second"] {
        let body = json!({"request_id":turn,"text":turn});
        // Verify the second identity before testing visibility with its active scope.
        call(app, "POST", &send, OTHER, body.clone(), Code::UNAUTHORIZED).await;
        let accepted = call(app, "POST", &send, OWNER, body, Code::OK).await;
        let read = format!("{send}/{turn}");
        wait_for_prompt(root, turn).await;
        let running = call(app, "GET", &read, OWNER, Value::Null, Code::OK).await;
        assert_eq!(running["turn_id"], accepted["turn_id"]);
        let assistant = running["assistant_message_id"].as_str().unwrap();
        if let Some((old_turn, old_assistant)) = previous.as_ref() {
            assert_ne!(old_turn, &accepted["turn_id"]);
            assert_ne!(old_assistant, assistant);
            approval_changed(tenant, id, Some(old_assistant), "stale", true);
        }
        employee_snapshot(app, sessions, id, "running").await;
        approval_changed(tenant, id, Some(assistant), "approval", true);
        employee_snapshot(app, sessions, id, "waiting_for_approval").await;
        let waiting = call(app, "GET", &read, OWNER, Value::Null, Code::OK).await;
        let events = format!("{read}/events?after_revision=0");
        let event = call(app, "GET", &events, OWNER, Value::Null, Code::OK).await;
        assert_eq!(event, waiting);
        assert_eq!(waiting["state"], "waiting_for_approval");
        assert_eq!(waiting["turn_id"], accepted["turn_id"]);
        assert_eq!(waiting["approval_request_id"], "approval");
        for (path, key) in [(sessions, OTHER), (sessions, None), (other, OWNER)] {
            let hidden = call(app, "GET", path, key, Value::Null, Code::OK).await;
            assert_eq!(hidden, json!([]));
            let catalog =
                call(app, "GET", "/cli-workbench/projects", key, Value::Null, Code::OK).await;
            let project_id = path.split('/').nth(2).unwrap();
            assert_acp_projection(&catalog, project_id, &hidden);
            if key != OWNER {
                assert!(catalog["projects"].as_array().unwrap().iter().all(|project| {
                    project["sessions"].as_array().unwrap().iter().all(|s| s["id"] != id)
                }));
            }
            call(
                app,
                "GET",
                &format!("{path}/{id}/messages/{turn}"),
                key,
                Value::Null,
                Code::NOT_FOUND,
            )
            .await;
            call(app, "POST", &format!("{path}/{id}/stop"), key, Value::Null, Code::NOT_FOUND)
                .await;
        }
        approval_changed(tenant, id, Some(assistant), "approval", false);
        employee_snapshot(app, sessions, id, "running").await;
        complete(app, root, &read, OWNER, turn, &accepted).await;
        employee_snapshot(app, sessions, id, "ready").await;
        previous = Some((accepted["turn_id"].clone(), assistant.to_owned()));
    }
    assert_eq!(fs::read_to_string(root.join("launches")).unwrap(), "start\nstart\n");

    let control = call(app, "POST", sessions, None, external, Code::CREATED).await;
    let control_id = control["id"].as_str().unwrap();
    let send = format!("{sessions}/{control_id}/messages");
    let body = json!({"request_id":"control","text":"control"});
    let accepted = call(app, "POST", &send, None, body, Code::OK).await;
    wait_for_prompt(root, "control").await;
    assert_eq!(state(app, sessions, control_id, OTHER).await, "running");
    complete(app, root, &format!("{send}/control"), None, "control", &accepted).await;
    fs::write(root.join("close"), "").unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while state(app, sessions, control_id, None).await != "exited" {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("external ACP exit");
    employee_snapshot(app, sessions, id, "ready").await;
    let stop = format!("{sessions}/{id}/stop");
    let stopped = call(app, "POST", &stop, OWNER, Value::Null, Code::OK).await;
    assert_eq!(stopped["state"], "stopping");
    tokio::time::timeout(Duration::from_secs(10), async {
        while state(app, sessions, id, OWNER).await != "exited" {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("employee ACP exit");
    let (_, assistant) = previous.unwrap();
    approval_changed(tenant, id, Some(&assistant), "late", true);
    employee_snapshot(app, sessions, id, "exited").await;
    eprintln!("ACP snapshot | employee-acp | running/waiting/completed/exited=1 session, 2 turns");
}

async fn wait_for_prompt(root: &FsPath, turn: &str) {
    let marker = root.join(format!("{turn}.pending"));
    tokio::time::timeout(Duration::from_secs(20), async {
        while !marker.exists() {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("ACP prompt");
}

async fn complete(
    app: &Router,
    root: &FsPath,
    read: &str,
    key: Option<&str>,
    turn: &str,
    accepted: &Value,
) {
    fs::write(root.join(format!("{turn}.resume")), "").unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let message = call(app, "GET", read, key, Value::Null, StatusCode::OK).await;
            assert_eq!(message["turn_id"], accepted["turn_id"]);
            assert_ne!(message["state"], "failed");
            if message["state"] == "completed" {
                assert_eq!(message["output"], turn);
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("ACP completion");
}
