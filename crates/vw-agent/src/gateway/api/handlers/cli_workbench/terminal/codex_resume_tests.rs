use super::*;
use crate::gateway::api::handlers::cli_workbench::recovery_store::{
    AttemptOutcome, AttemptOwner, RecoveryLaunch, RecoveryRequest, RecoveryState, RecoveryTarget,
};
use std::{fs, path::Path};
use vw_api_transport::{TenantScope, id::UserId};

use super::super::{PtySize, WorkbenchPty};

struct Fixture {
    _root: tempfile::TempDir,
    workspace: PathBuf,
    history: PathBuf,
    runtime: PathBuf,
    scope: ProjectScope,
    store: Arc<RecoveryStore>,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().canonicalize().unwrap();
        let workspace = path.join("workspace");
        let history = path.join(".codex");
        let runtime = path.join("state");
        for directory in [&workspace, &history.join("sessions"), &runtime] {
            fs::create_dir_all(directory).unwrap();
        }
        let tenant = TenantScope::new("platform", "company")
            .unwrap()
            .with_user_id(UserId::new("alice").unwrap());
        let scope = ProjectScope::new(tenant, "project".into()).unwrap();
        let store = Arc::new(RecoveryStore::open(&runtime).unwrap());
        Self { _root: root, workspace, history, runtime, scope, store }
    }

    fn owner(&self) -> AttemptOwner {
        AttemptOwner {
            boot_id: Uuid::new_v4(),
            gateway: process_identity(std::process::id()).unwrap(),
        }
    }

    fn seed(&self, session_id: &str) {
        self.store
            .create(
                &self.scope,
                session_id,
                RecoveryLaunch {
                    host_id: "desktop-local".into(),
                    directory: self.workspace.to_str().unwrap().into(),
                    target: RecoveryTarget::NativeCodex,
                },
                true,
                self.owner(),
            )
            .unwrap();
    }

    fn log(&self, id: Uuid, source: serde_json::Value, directory: &Path) -> PathBuf {
        let path = self.history.join("sessions").join(format!("rollout-test-{id}.jsonl"));
        fs::write(
            &path,
            format!(
                "{}\n",
                serde_json::json!({
                    "type": "session_meta",
                    "payload": { "id": id, "source": source, "cwd": directory },
                })
            ),
        )
        .unwrap();
        path
    }

    fn binding(&self, session_id: &str, expected: Option<Uuid>) -> Binding {
        let record = self.store.get(&self.scope, session_id).unwrap();
        Binding {
            scope: self.scope.clone(),
            session_id: session_id.into(),
            generation: record.attempt.unwrap().generation,
            store: self.store.clone(),
            directory: self.workspace.clone(),
            history_root: self.history.clone(),
            installation_id: "fixture-codex".into(),
            expected,
        }
    }

    fn event(&self, id: Uuid, log: &Path, source: &str) -> serde_json::Value {
        serde_json::json!({
            "hook_event_name": "SessionStart",
            "source": source,
            "session_id": id,
            "transcript_path": log,
            "cwd": self.workspace,
            "model": "ignored",
        })
    }

    fn command(&self, name: &str, event: &serde_json::Value) -> Command {
        let script = self.runtime.join(name);
        let data = self.runtime.join(format!("{name}.json"));
        fs::write(&data, event.to_string()).unwrap();
        // The shell stands in for the Codex root and forks a real hook process.
        let hook = hook_command().replace(
            "sysread($socket, my $ack, 1);",
            "STDOUT->autoflush(1); print STDOUT \"shiju-report-sent\\n\"; sysread($socket, my $ack, 1);",
        );
        fs::write(
            &script,
            format!(
                "#!/bin/sh\n{} < \"$1\" &\nwait\n/bin/sleep 1\n",
                hook.strip_prefix("exec ").unwrap(),
            ),
        )
        .unwrap();
        let mut command = Command::new("/bin/sh");
        command.args([script, data]).current_dir(&self.workspace).env_clear();
        command
    }

    fn pty(&self, command: Command) -> WorkbenchPty {
        WorkbenchPty::spawn(command, &self.runtime, PtySize { rows: 24, cols: 80 }).unwrap()
    }

    fn register(&self, name: &str, capture: &Capture, pty: &WorkbenchPty) {
        let process = process_identity(pty.pid()).unwrap();
        let attempt = self.store.get(&self.scope, name).unwrap().attempt.unwrap();
        self.store.record_process(&self.scope, name, attempt.generation, process).unwrap();
        capture.register(process);
    }

    fn assert_reference(&self, name: &str, id: Uuid) {
        let record = self.store.get(&self.scope, name).unwrap();
        assert_eq!(
            record.reference,
            Some(NativeSessionRef::Codex { id, installation_id: "fixture-codex".into() })
        );
        assert_eq!(record.state, RecoveryState::Running);
    }
}

async fn wait_report_sent(pty: &WorkbenchPty) {
    let mut attachment = pty.attach(0).unwrap();
    let mut output = Vec::new();
    let marker = b"shiju-report-sent";
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            output.extend(pty.read(&mut attachment, Duration::ZERO).unwrap().bytes);
            if output.windows(marker.len()).any(|window| window == marker) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

async fn wait_confirmed(capture: &mut Capture) {
    tokio::time::timeout(
        Duration::from_secs(4),
        capture.confirmation.wait_for(|state| *state == Confirmation::Confirmed),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn workbench_recovery_native_codex_early_report_and_same_directory_are_bound_to_pty() {
    let fixture = Fixture::new();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let (mut first_capture, first_pty) = {
        fixture.seed("first");
        let log = fixture.log(first, serde_json::json!("cli"), &fixture.workspace);
        let mut command = fixture.command("first", &fixture.event(first, &log, "startup"));
        let capture = Capture::bind(&mut command, fixture.binding("first", None)).unwrap();
        let pty = fixture.pty(command);
        (capture, pty)
    };
    let (mut second_capture, second_pty) = {
        fixture.seed("second");
        let log = fixture.log(second, serde_json::json!("cli"), &fixture.workspace);
        let mut command = fixture.command("second", &fixture.event(second, &log, "startup"));
        let capture = Capture::bind(&mut command, fixture.binding("second", None)).unwrap();
        let pty = fixture.pty(command);
        (capture, pty)
    };
    tokio::join!(wait_report_sent(&first_pty), wait_report_sent(&second_pty));
    assert_eq!(first_capture.status(), Confirmation::Starting);
    assert_eq!(second_capture.status(), Confirmation::Starting);
    assert_ne!(first_pty.pid(), second_pty.pid());
    fixture.register("second", &second_capture, &second_pty);
    fixture.register("first", &first_capture, &first_pty);
    wait_confirmed(&mut first_capture).await;
    wait_confirmed(&mut second_capture).await;
    fixture.assert_reference("first", first);
    fixture.assert_reference("second", second);
}

#[tokio::test]
async fn workbench_recovery_native_codex_forged_peer_and_credential_are_denied() {
    let fixture = Fixture::new();
    let id = Uuid::new_v4();
    let log = fixture.log(id, serde_json::json!("cli"), &fixture.workspace);
    fixture.seed("session");
    let event = fixture.event(id, &log, "startup");
    let mut command = fixture.command("denied", &event);
    let capture = Capture::bind(&mut command, fixture.binding("session", None)).unwrap();
    let socket = command.get_envs().find(|(key, _)| *key == SOCKET_ENV).unwrap().1.unwrap();
    let token = command.get_envs().find(|(key, _)| *key == TOKEN_ENV).unwrap().1.unwrap();
    let mut report = event.clone();
    report.as_object_mut().unwrap().remove("model");
    report["credential"] = serde_json::json!(token.to_str().unwrap());
    let mut forged = tokio::net::UnixStream::connect(socket).await.unwrap();
    forged.write_all(format!("{report}\n").as_bytes()).await.unwrap();
    command.env(TOKEN_ENV, "invalid");
    let pty = fixture.pty(command);
    fixture.register("session", &capture, &pty);
    let mut ack = Vec::new();
    tokio::time::timeout(Duration::from_secs(2), forged.read_to_end(&mut ack))
        .await
        .unwrap()
        .unwrap();
    assert!(ack.is_empty());
    let _ = tokio::task::spawn_blocking(move || pty.stop()).await.unwrap();
    assert_eq!(capture.status(), Confirmation::Starting);
    assert_eq!(fixture.store.get(&fixture.scope, "session").unwrap().reference, None);
}

#[test]
fn workbench_recovery_native_codex_rejects_subagents_symlinks_and_other_directories() {
    let fixture = Fixture::new();
    let subagent = Uuid::new_v4();
    let path = fixture.log(subagent, serde_json::json!({"subagent":"review"}), &fixture.workspace);
    assert!(
        native_reference::verify(&fixture.history, &path, subagent, &fixture.workspace).is_err()
    );
    let id = Uuid::new_v4();
    let path = fixture.log(id, serde_json::json!("cli"), &fixture.runtime);
    assert!(native_reference::verify(&fixture.history, &path, id, &fixture.workspace).is_err());
    let outside = fixture.runtime.join(path.file_name().unwrap());
    fs::rename(&path, &outside).unwrap();
    fs::write(
        &outside,
        format!(
            "{}\n",
            serde_json::json!({
                "type":"session_meta", "payload": {"id":id, "source":"cli", "cwd":fixture.workspace}
            })
        ),
    )
    .unwrap();
    std::os::unix::fs::symlink(&outside, &path).unwrap();
    assert!(native_reference::verify(&fixture.history, &outside, id, &fixture.workspace).is_err());
    assert!(native_reference::verify(&fixture.history, &path, id, &fixture.workspace).is_err());
    assert!(native_reference::find(&fixture.history, id, &fixture.workspace).is_err());
}

#[tokio::test]
async fn workbench_recovery_native_codex_resume_needs_matching_report_and_current_generation() {
    let fixture = Fixture::new();
    fixture.seed("session");
    let id = Uuid::new_v4();
    let log = fixture.log(id, serde_json::json!("cli"), &fixture.workspace);
    let reference = NativeSessionRef::Codex { id, installation_id: "fixture-codex".into() };
    fixture.store.record_reference(&fixture.scope, "session", 1, reference).unwrap();
    fixture.store.finish(&fixture.scope, "session", 1, AttemptOutcome::Interrupted).unwrap();
    fixture
        .store
        .claim(&fixture.scope, "session", "desktop-local", RecoveryRequest::Manual, fixture.owner())
        .unwrap();

    let other = Uuid::new_v4();
    let foreign = fixture.log(other, serde_json::json!("cli"), &fixture.workspace);
    let data = fixture.event(other, &foreign, "resume");
    let mut command = fixture.command("unexpected", &data);
    let capture = Capture::bind(&mut command, fixture.binding("session", Some(id))).unwrap();
    let pty = fixture.pty(command);
    fixture.register("session", &capture, &pty);
    wait_report_sent(&pty).await;
    assert_eq!(capture.status(), Confirmation::Starting);
    assert_eq!(
        fixture.store.get(&fixture.scope, "session").unwrap().state,
        RecoveryState::Starting
    );

    let mut binding = fixture.binding("session", Some(id));
    let process =
        fixture.store.get(&fixture.scope, "session").unwrap().attempt.unwrap().child.unwrap();
    let mut event = fixture.event(id, &log, "resume");
    event.as_object_mut().unwrap().remove("model");
    event["credential"] = serde_json::json!("authenticated by capture");
    binding.generation -= 1;
    assert!(binding.confirm(serde_json::from_value(event.clone()).unwrap(), process).is_err());
    assert_eq!(
        fixture.store.get(&fixture.scope, "session").unwrap().state,
        RecoveryState::Starting
    );
    binding.generation += 1;
    fixture.store.stop(&fixture.scope, "session").unwrap();
    assert!(binding.confirm(serde_json::from_value(event).unwrap(), process).is_err());
    assert_eq!(fixture.store.get(&fixture.scope, "session").unwrap().state, RecoveryState::Stopped);
}

#[tokio::test]
async fn workbench_recovery_native_codex_rechecks_local_authority_before_launch() {
    let fixture = Fixture::new();
    fixture.seed("revoked");
    let record = fixture.store.get(&fixture.scope, "revoked").unwrap();
    let result = super::super::start_codex_recovery(
        fixture.scope.clone(),
        fixture.store.clone(),
        record.clone(),
        "desktop-local",
        super::super::super::Authority(None),
    )
    .await;
    assert!(result.is_err());
    assert_eq!(fixture.store.get(&fixture.scope, "revoked").unwrap(), record);
    assert!(!super::super::WORKBENCH.lock().sessions.contains_key("revoked"));
}

#[tokio::test]
async fn workbench_recovery_native_codex_exact_resume_argv_confirms_original_id() {
    use vw_agent_apps::sessions::{
        resume::{ResumeContext, build_resume_plan},
        source::SourceRegistry,
    };
    use vw_api_app_identity::{
        AppId, AppInstallation, AppInstallationEnvironment, AppInstallationId,
        AppInstallationRuntimeStatus, AppInstallationSource,
    };
    use vw_api_external_session::{
        ExternalSessionId, ExternalSessionIdentity, SessionCapabilities, SessionMeta,
        SessionProvider, SessionSource,
    };

    let fixture = Fixture::new();
    let id = Uuid::new_v4();
    let log = fixture.log(id, serde_json::json!("cli"), &fixture.workspace);
    fixture.seed("resume");
    fixture
        .store
        .record_reference(
            &fixture.scope,
            "resume",
            1,
            NativeSessionRef::Codex { id, installation_id: "fixture-codex".into() },
        )
        .unwrap();
    fixture.store.finish(&fixture.scope, "resume", 1, AttemptOutcome::Interrupted).unwrap();
    fixture
        .store
        .claim(&fixture.scope, "resume", "desktop-local", RecoveryRequest::Manual, fixture.owner())
        .unwrap();

    let executable = fixture.runtime.join("codex");
    let payload = fixture.runtime.join("report.json");
    fs::write(&payload, fixture.event(id, &log, "resume").to_string()).unwrap();
    fs::write(&executable, format!(
        "#!/bin/sh\n[ \"$1\" = resume ] && [ \"$2\" = {id} ] && [ \"$3\" = -c ] || exit 5\n{} < '{}' &\nwait\n",
        hook_command().strip_prefix("exec ").unwrap(), payload.display(),
    )).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();

    let identity = ExternalSessionIdentity {
        scope: fixture.scope.clone(),
        target_host: "desktop-local".into(),
        instance_id: "default".into(),
        provider: SessionProvider::Codex,
        session_id: ExternalSessionId(id.to_string()),
        source: SessionSource::File {
            relative_path: log.strip_prefix(&fixture.history).unwrap().to_str().unwrap().into(),
        },
    };
    let mut registry = SourceRegistry::new(
        fixture.scope.clone(),
        "desktop-local".into(),
        "default".into(),
        SessionProvider::Codex,
        vec![fixture.history.clone()],
    )
    .unwrap();
    registry
        .register(
            &SessionMeta {
                identity: identity.clone(),
                capabilities: SessionCapabilities {
                    read: true,
                    resume: true,
                    export_markdown: false,
                    delete: false,
                },
                title: None,
                summary: None,
                created_at: None,
                last_active_at: None,
                source_path: None,
                project_dir: Some(fixture.workspace.to_str().unwrap().into()),
            },
            native_reference::find(&fixture.history, id, &fixture.workspace).unwrap(),
        )
        .unwrap();

    let executable = executable.to_str().unwrap().to_owned();
    let installation = AppInstallation {
        id: AppInstallationId("fixture-codex".into()),
        app_id: AppId::Codex,
        target_host_id: "desktop-local".into(),
        path: executable.clone(),
        real_path: Some(executable),
        environment: AppInstallationEnvironment::Macos,
        runtime_status: AppInstallationRuntimeStatus::Runnable,
        source: AppInstallationSource::Native,
        is_path_default: true,
        version: None,
    };
    let root = fixture.workspace.parent().unwrap();
    let plan = build_resume_plan(
        &registry,
        &identity,
        &installation,
        &ResumeContext {
            execution_home: root,
            search_paths: &[],
            data_dir: &fixture.history,
            authorized_project_roots: &[fixture.workspace.clone()],
            omp: None,
            pi_config_dir: None,
            xdg_state_home: None,
            xdg_cache_home: None,
        },
    )
    .unwrap();
    assert_eq!(plan.args(), ["resume".to_owned(), id.to_string()]);
    let mut command =
        plan.command_with_credentials(|_, _| panic!("Codex uses native credentials")).unwrap();
    let mut capture = Capture::bind(&mut command, fixture.binding("resume", Some(id))).unwrap();
    let pty = fixture.pty(command);
    fixture.register("resume", &capture, &pty);
    wait_confirmed(&mut capture).await;
    fixture.assert_reference("resume", id);
}
