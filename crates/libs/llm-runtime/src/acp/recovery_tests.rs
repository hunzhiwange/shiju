use super::*;
use model_transport::RelayIdentity;

#[test]
fn missing_anchor_recovers_only_the_latest_matching_managed_generation() {
    let launch = RelayIdentity {
        tenant: vw_api_transport::TenantScope::default(),
        project: "project".into(),
        session: ":claude".into(),
        provider: "deepseek".into(),
        model: "deepseek-flash".into(),
        generation: 0,
    };
    let entry = |generation, directory: &str, provider: &str, closed| {
        let scoped = format!("local-session:acp-source-{generation}:tenant-and-directory");
        let mut identity = launch.clone();
        identity.session = format!("{scoped}:claude");
        identity.provider = provider.into();
        acp_storage::SessionIndexEntry {
            file: format!("record-{generation}.json"),
            vwacp_record_id: format!("record-{generation}"),
            acp_session_id: format!("acp-{generation}"),
            agent_command: launch_reference(&identity).unwrap(),
            cwd: directory.into(),
            name: Some(format!("vw-session:{scoped}")),
            closed,
            last_used_at: String::new(),
        }
    };
    let mut entries = vec![
        entry(3, "/workspace", "other-provider", false),
        entry(2, "/other", "deepseek", false),
        entry(1, "/workspace", "deepseek", true),
    ];
    let recover = |entries: &[acp_storage::SessionIndexEntry]| {
        recover_from_index(
            entries,
            "local-session",
            "tenant-and-directory",
            "/workspace",
            3,
            &Launch::Managed(launch.clone()),
        )
        .map(|result| result.map(|(generation, _)| generation))
    };
    assert!(recover(&entries[..]).is_err());
    entries.push(entry(0, "/workspace", "deepseek", false));
    assert_eq!(recover(&entries[..]).unwrap(), Some(0));
    entries.push(entry(3, "/workspace", "deepseek", false));
    assert_eq!(recover(&entries[..]).unwrap(), Some(3));
}

#[test]
fn local_recovery_rejects_unverified_or_ambiguous_history() {
    let config = AcpAgentConfig { command: "local-agent".into(), ..Default::default() };
    let launch = Launch::Local { agent: "local-agent", config: &config };
    let record = SessionIndexEntry {
        file: "original.json".into(),
        vwacp_record_id: "original".into(),
        acp_session_id: "native".into(),
        agent_command: "local-agent".into(),
        cwd: "/workspace".into(),
        name: Some("vw-session:chat:acp-source-0:scope".into()),
        closed: false,
        last_used_at: String::new(),
    };
    let find = |entries: &[SessionIndexEntry]| {
        recover_from_index(entries, "chat", "scope", "/workspace", 0, &launch)
            .map(|found| found.map(|(_, entry)| entry.vwacp_record_id.clone()))
    };
    assert_eq!(find(std::slice::from_ref(&record)).unwrap().as_deref(), Some("original"));
    let mut foreign = record.clone();
    foreign.name = Some("vw-session:chat:acp-source-0:other-scope".into());
    assert_eq!(find(&[foreign]).unwrap(), None);
    let mut invalid = record.clone();
    invalid.acp_session_id = " ".into();
    assert!(find(&[invalid]).is_err());
    let mut duplicate = record.clone();
    duplicate.vwacp_record_id = "duplicate".into();
    assert!(find(&[record, duplicate]).is_err());
}

#[test]
fn workbench_recovery_rejects_changed_model_or_source() {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpSessionModelSelection};

    let saved = super::super::lifecycle::Selection {
        agent: "codex".into(),
        model: AcpSessionModelSelection {
            source: AcpModelSource::SessionModel,
            provider_id: Some("provider".into()),
            model: Some("original".into()),
        },
        generation: 0,
        record_id: "record".into(),
    };
    assert_eq!(
        validate_workbench_model(&saved, AcpModelSource::SessionModel, Some("provider/original")),
        Ok(())
    );
    assert_eq!(
        validate_workbench_model(&saved, AcpModelSource::SessionModel, Some("provider/changed")),
        Err(ReopenError::HistoryMismatch)
    );
    assert_eq!(
        validate_workbench_model(&saved, AcpModelSource::CliLocal, None),
        Err(ReopenError::HistoryMismatch)
    );
}

#[cfg(unix)]
#[tokio::test]
async fn workbench_recovery_loads_history_and_denies_replayed_tool_request() {
    workbench_recovery_replay("python3", &[]).await;
}

#[cfg(windows)]
#[tokio::test]
async fn windows_acp_recovery_replays_history_without_running_saved_tool_requests() {
    workbench_recovery_replay("py", &["-3"]).await;
}

#[cfg(any(unix, windows))]
async fn workbench_recovery_replay(command: &str, prefix: &[&str]) {
    use acp_types::{AcpAgentConfig, NonInteractivePermissionPolicy, PermissionMode};

    let workspace = tempfile::tempdir().unwrap();
    let cwd = workspace.path().join("项目 工作区");
    std::fs::create_dir(&cwd).unwrap();
    let cwd = cwd.canonicalize().unwrap();
    let peer = cwd.join("peer.py");
    let operations = cwd.join("operations");
    std::fs::write(&peer, r#"
import json, pathlib, sys

def send(**frame):
    print(json.dumps(dict(jsonrpc="2.0", **frame)), flush=True)

pending = None
for line in sys.stdin:
    frame = json.loads(line)
    method = frame.get("method")
    with open(sys.argv[1], "a") as log:
        log.write((method or "response") + "\n")
    if method == "initialize":
        send(id=frame["id"], result={"protocolVersion": 1, "agentCapabilities": {"loadSession": True}})
    elif method == "session/load":
        assert frame["params"]["sessionId"] == "original-native"
        assert frame["params"]["cwd"].endswith("项目 工作区"), frame
        assert frame["params"]["mcpServers"] == []
        pending = frame["id"]
        send(id="old-approval", method="session/request_permission", params={
            "sessionId": "original-native",
            "toolCall": {"toolCallId": "old-tool", "kind": "edit", "title": "Replay edit"},
            "options": [{"optionId": "allow", "kind": "allow_once", "name": "Allow"}],
        })
    elif method is None and frame["id"] == "old-approval":
        assert frame["result"]["outcome"]["outcome"] == "cancelled", frame
        send(id=pending, result={})
    else:
        raise AssertionError(frame)
"#).unwrap();
    let client = acp_client::AcpClient::new(
        "fixture",
        AcpAgentConfig {
            command: command.into(),
            args: prefix.iter().map(|arg| (*arg).to_owned()).chain([
                peer.to_string_lossy().into_owned(), operations.to_string_lossy().into_owned()
            ]).collect(),
            env: Default::default(),
        },
    )
    .with_desktop_workspace(Some(cwd.clone()))
    .with_permission_mode(PermissionMode::DenyAll)
    .with_non_interactive_permissions(Some(NonInteractivePermissionPolicy::Deny));

    let result = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        load_workbench_history(&client, "original-native", &cwd),
    )
    .await;
    client.close().await.unwrap();
    client.close().await.unwrap();
    assert_eq!(result.unwrap(), Ok(()));
    assert_eq!(
        std::fs::read_to_string(operations).unwrap().lines().collect::<Vec<_>>(),
        ["initialize", "session/load", "response"]
    );
}

#[cfg(windows)]
#[test]
fn windows_acp_recovery_rejects_foreign_owners_and_guards_the_workspace() {
    use vw_api_transport::TenantScope;
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("项目 工作区");
    std::fs::create_dir(&project).unwrap();
    let cwd = project.to_str().unwrap();
    let tenant = TenantScope::default();
    let foreign = TenantScope::new(tenant.platform_id().as_ref(), "foreign-company").unwrap();
    let owner = super::super::lifecycle::session_identity(&tenant, "chat", cwd);
    let foreign = super::super::lifecycle::session_identity(&foreign, "chat", cwd);
    let config = AcpAgentConfig { command: "local-agent".into(), ..Default::default() };
    let launch = Launch::Local { agent: "local-agent", config: &config };
    let records = [SessionIndexEntry {
        file: "record.json".into(),
        vwacp_record_id: "record".into(),
        acp_session_id: "native".into(),
        agent_command: build_acp_command_line(&config),
        cwd: cwd.into(),
        name: Some(format!("vw-session:chat:acp-source-0:{owner}")),
        closed: false,
        last_used_at: String::new(),
    }];
    assert!(recover_from_index(&records, "chat", &owner, cwd, 0, &launch).unwrap().is_some());
    assert!(recover_from_index(&records, "chat", &foreign, cwd, 0, &launch).unwrap().is_none());
    let guard = DirectoryGuard::open(&project).unwrap();
    let moved = root.path().join("moved");
    assert!(std::fs::rename(&project, &moved).is_err());
    drop(guard);
    std::fs::rename(&project, &moved).unwrap();
    assert!(DirectoryGuard::open(&project).is_err());
}

#[test]
fn workbench_recovery_reports_missing_and_unsupported_history() {
    use acp_types::AcpError;
    assert_eq!(
        classify_load_error(&AcpError::LoadSession("Session not found".into())),
        ReopenError::MissingHistory
    );
    assert_eq!(
        classify_load_error(&AcpError::ResumeSession("Method not found".into())),
        ReopenError::Unsupported
    );
    assert_eq!(
        classify_load_error(&AcpError::ResumeSession("Connection closed".into())),
        ReopenError::HistoryUnavailable
    );
}
