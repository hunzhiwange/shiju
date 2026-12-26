use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use axum::{
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::Request,
};
use tower::ServiceExt;
use vw_agent_apps::apps::launch::workbench_pty::{PtySize, WorkbenchPty};
use vw_api_transport::UserId;

use super::*;
use crate::gateway::api::handlers::cli_workbench::recovery_store::NativeSessionRef;

const ROUTE: &str = "/cli-workbench/recovery?project=project";

struct Fixture {
    _root: tempfile::TempDir,
    runtime: PathBuf,
    directory: String,
    scope: ProjectScope,
    id: String,
    reference: NativeSessionRef,
    launches: AtomicUsize,
    initial_output: &'static str,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().canonicalize().unwrap();
        let workspace = runtime.join("project");
        fs::create_dir(&workspace).unwrap();
        let tenant = TenantScope::new("recovery-fixture", Uuid::new_v4().to_string()).unwrap();
        Self {
            _root: root,
            runtime,
            directory: workspace.to_str().unwrap().to_owned(),
            scope: ProjectScope::new(tenant, "project".into()).unwrap(),
            id: Uuid::new_v4().to_string(),
            reference: NativeSessionRef::Codex {
                id: Uuid::new_v4(),
                installation_id: "fixture-codex".into(),
            },
            launches: AtomicUsize::new(0),
            initial_output: "",
        }
    }

    fn gateway(&self, boot_id: Uuid) -> Arc<Supervisor> {
        Arc::new(Supervisor {
            identity: OnceLock::from(Some(HostIdentity {
                host: "fixture-host".into(),
                owner: AttemptOwner {
                    boot_id,
                    gateway: process_identity(std::process::id()).unwrap(),
                },
                round: Uuid::new_v4(),
            })),
            journal: tokio::sync::OnceCell::new_with(Some(Arc::new(
                RecoveryStore::open(&self.runtime).unwrap(),
            ))),
            ..Supervisor::default()
        })
    }

    fn seed(&self, supervisor: &Supervisor) -> RecoveryRecord {
        supervisor
            .journal
            .get()
            .unwrap()
            .create(
                &self.scope,
                &self.id,
                RecoveryLaunch {
                    host_id: "fixture-host".into(),
                    directory: self.directory.clone(),
                    target: RecoveryTarget::NativeCodex,
                },
                true,
                supervisor.identity().unwrap().owner,
            )
            .unwrap()
    }

    fn record(&self, supervisor: &Supervisor) -> RecoveryRecord {
        supervisor.journal.get().unwrap().get(&self.scope, &self.id).unwrap()
    }

    fn directories(&self) -> HashSet<String> {
        [self.directory.clone()].into_iter().collect()
    }

    fn status(&self, supervisor: &Supervisor) -> (Status, Option<Reason>) {
        let identity = supervisor.identity().unwrap();
        status(
            &self.scope,
            &self.record(supervisor),
            Some((&identity.host, identity.owner.boot_id)),
            &self.directories(),
        )
    }

    async fn launch(
        &self,
        supervisor: &Arc<Supervisor>,
        store: Arc<RecoveryStore>,
        record: RecoveryRecord,
    ) -> Result<Arc<Pty>, WorkbenchError> {
        let attempt = record.attempt.unwrap();
        assert!(
            self.runtime.join("pty-spawn").is_dir()
                || fs::create_dir(self.runtime.join("pty-spawn")).is_ok()
        );
        self.launches.fetch_add(1, Ordering::SeqCst);
        let mut command = if attempt.generation == 1 && !self.initial_output.is_empty() {
            let mut command = Command::new("/bin/sh");
            command.args([
                "-c",
                r#"printf '%s' "$1"; exec /bin/cat"#,
                "fixture",
                self.initial_output,
            ]);
            command
        } else {
            Command::new("/bin/cat")
        };
        command.current_dir(&self.directory);
        let process = WorkbenchPty::spawn(
            command,
            &self.runtime.join("pty-spawn"),
            PtySize { rows: 24, cols: 80 },
        )
        .unwrap();
        let child = process_identity(process.pid()).unwrap();
        store.record_process(&self.scope, &self.id, attempt.generation, child).unwrap();
        let tracked =
            TrackedAttempt::new(self.scope.clone(), self.id.clone(), store.clone(), attempt);
        let pty = terminal::recovery_fixture_pty(process, tracked.clone());
        let (_, Json(info)) = publish(
            &tracked,
            self.directory.clone(),
            codex(),
            pty.clone(),
            None,
            &Authority::recovery_fixture(supervisor.clone()),
        )?;
        assert_eq!(info.id, self.id);
        let pending_status =
            if attempt.generation == 1 { Status::Attached } else { Status::Starting };
        assert_eq!(self.status(supervisor), (pending_status, None));
        store
            .confirm_native_start(
                &self.scope,
                &self.id,
                attempt.generation,
                child,
                self.reference.clone(),
            )
            .unwrap();
        Ok(pty)
    }

    async fn dispatch(
        &self,
        supervisor: &Arc<Supervisor>,
        request: RecoveryRequest,
        directories: HashSet<String>,
    ) {
        supervisor
            .dispatch(&self.scope, &self.id, &directories, request, |store, record| async move {
                self.launch(supervisor, store, record).await.map(|_| ())
            })
            .await
            .unwrap();
    }

    async fn terminal_request(&self, method: &str, body: Body) -> Response {
        let app = router::<()>()
            .layer(Extension(self.scope.tenant_scope().clone()))
            .layer(Extension(LocalWorkbenchGateway::default()));
        let uri = format!("/projects/project/cli-workbench/sessions/{}/terminal", self.id);
        app.oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .extension(ConnectInfo("127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap()))
                .header("content-type", "application/json")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap()
    }

    async fn terminal_bytes(&self) -> Vec<u8> {
        let response = self.terminal_request("GET", Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 16384).await.unwrap();
        serde_json::from_slice::<vw_api_types::cli_workbench::CliWorkbenchTerminalOutput>(&body)
            .unwrap()
            .bytes
    }

    async fn detach(&self, shutdown: bool) {
        let session = WORKBENCH.lock().sessions.remove(&self.id);
        if let Some(pty) = session.and_then(|session| session.terminal) {
            tokio::task::spawn_blocking(move || terminal::stop_recovery_pty(&pty, shutdown))
                .await
                .unwrap();
        }
    }

    fn initial_ended(&self, gateway: &Supervisor) {
        let starting = self.seed(gateway);
        let generation = starting.attempt.unwrap().generation;
        let journal = gateway.journal.get().unwrap();
        journal
            .record_reference(&self.scope, &self.id, generation, self.reference.clone())
            .unwrap();
        journal.finish(&self.scope, &self.id, generation, AttemptOutcome::Exited).unwrap();
    }
}

#[tokio::test]
async fn workbench_recovery_gateway_attaches_then_reopens_same_id_without_replay() {
    let fixture = Fixture::new();
    let boot = Uuid::new_v4();
    let first = fixture.gateway(boot);
    let record = fixture.seed(&first);
    let pty = fixture.launch(&first, first.journal().await.unwrap(), record).await.unwrap();
    let old_pid = pty.pid();
    let request = RecoveryRequest::Automatic { round: first.identity().unwrap().round };
    fixture.dispatch(&first, request, fixture.directories()).await;
    assert_eq!(fixture.status(&first), (Status::Attached, None));
    assert_eq!(live_pty(&fixture.scope, &fixture.record(&first)).unwrap().pid(), old_pid);
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);

    let old_input = b"original pending work\n";
    let response = fixture
        .terminal_request("POST", Body::from(json!({"bytes": old_input.to_vec()}).to_string()))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    tokio::time::timeout(Duration::from_secs(2), async {
        while !fixture
            .terminal_bytes()
            .await
            .windows(old_input.len() - 1)
            .any(|bytes| bytes == &old_input[..old_input.len() - 1])
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    let active = fixture.record(&first).attempt.unwrap();
    first
        .journal()
        .await
        .unwrap()
        .observe_activity(&fixture.scope, &fixture.id, active.generation, Activity::NeedsInput)
        .unwrap();
    fixture.detach(true).await;
    assert!(pty.exit_status().unwrap().is_some());
    assert_eq!(fixture.status(&first), (Status::Ready, None));

    let replacement = fixture.gateway(boot);
    let request = RecoveryRequest::Automatic { round: replacement.identity().unwrap().round };
    tokio::join!(
        fixture.dispatch(&replacement, request, fixture.directories()),
        fixture.dispatch(&replacement, request, fixture.directories()),
    );
    let reopened = fixture.record(&replacement);
    assert_eq!(reopened.session_id, fixture.id);
    assert_eq!(reopened.reference, Some(fixture.reference.clone()));
    let new_pid = live_pty(&fixture.scope, &reopened).unwrap().pid();
    assert_ne!(new_pid, old_pid);
    assert!(fixture.terminal_bytes().await.is_empty());
    eprintln!(
        "PTY initially attached as PID {old_pid} and reopened under the same session ID as PID {new_pid}"
    );
    assert_eq!(fixture.status(&replacement), (Status::Reopened, None));
    assert!(reopened.previous_turn_interrupted);
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 2);
    let workbench = WORKBENCH.lock();
    assert!(workbench.sessions[&fixture.id].info.recent_request_ids.is_empty());
    assert!(workbench.sessions[&fixture.id].turn.is_none());
    assert!(!workbench.deliveries.keys().any(|(scope, _)| scope == &fixture.scope));
    drop(workbench);
    fixture.detach(true).await;
}

#[tokio::test]
async fn workbench_recovery_gateway_uncertain_same_boot_attempt_waits() {
    let fixture = Fixture::new();
    let boot = Uuid::new_v4();
    let old = fixture.gateway(boot);
    let record = fixture.seed(&old);
    old.journal()
        .await
        .unwrap()
        .record_reference(
            &fixture.scope,
            &fixture.id,
            record.attempt.unwrap().generation,
            fixture.reference.clone(),
        )
        .unwrap();
    let gateway = fixture.gateway(boot);
    fixture.dispatch(&gateway, RecoveryRequest::Manual, fixture.directories()).await;
    assert_eq!(fixture.status(&gateway), (Status::WaitingForProcess, None));
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 0);

    let restarted = fixture.gateway(Uuid::new_v4());
    fixture.dispatch(&restarted, RecoveryRequest::Manual, fixture.directories()).await;
    assert_eq!(fixture.status(&restarted), (Status::Reopened, None));
    assert!(!fixture.record(&restarted).previous_turn_interrupted);
    fixture.detach(true).await;
}

#[tokio::test]
async fn workbench_recovery_gateway_recovers_after_verified_same_boot_process_exit() {
    let fixture = Fixture::new();
    let boot = Uuid::new_v4();
    let gateway = fixture.gateway(boot);
    let mut owner = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    let identity = process_identity(owner.id()).unwrap();
    let store = gateway.journal().await.unwrap();
    let record = store
        .create(
            &fixture.scope,
            &fixture.id,
            RecoveryLaunch {
                host_id: gateway.identity().unwrap().host.clone(),
                directory: fixture.directory.clone(),
                target: RecoveryTarget::NativeCodex,
            },
            true,
            AttemptOwner { boot_id: boot, gateway: identity },
        )
        .unwrap();
    let mut command = Command::new("/bin/cat");
    command.current_dir(&fixture.directory);
    let pty =
        WorkbenchPty::spawn(command, &fixture.runtime, PtySize { rows: 24, cols: 80 }).unwrap();
    let child = process_identity(pty.pid()).unwrap();
    let generation = record.attempt.unwrap().generation;
    store.record_process(&fixture.scope, &fixture.id, generation, child).unwrap();
    store
        .confirm_native_start(
            &fixture.scope,
            &fixture.id,
            generation,
            child,
            fixture.reference.clone(),
        )
        .unwrap();
    owner.kill().unwrap();
    owner.wait().unwrap();
    fixture.dispatch(&gateway, RecoveryRequest::Manual, fixture.directories()).await;
    assert_eq!(fixture.status(&gateway), (Status::WaitingForProcess, None));
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 0);

    tokio::task::spawn_blocking(move || pty.stop()).await.unwrap().unwrap();
    assert!(attempt_ended(fixture.record(&gateway).attempt.unwrap(), boot));
    fixture.dispatch(&gateway, RecoveryRequest::Manual, fixture.directories()).await;
    assert_ne!(live_pty(&fixture.scope, &fixture.record(&gateway)).unwrap().pid(), child.pid.get());
    assert_eq!(fixture.status(&gateway), (Status::Reopened, None));
    fixture.detach(true).await;
}

#[test]
fn workbench_recovery_gateway_host_identity_is_stable_and_start_defaults_to_disabled() {
    let first = HostIdentity::current().unwrap();
    let second = HostIdentity::current().unwrap();
    assert_eq!(first.host, second.host);
    assert_eq!(first.owner, second.owner);
    assert_ne!(first.round, second.round);

    let legacy = json!({"target": {"kind": "native_cli", "app_id": "codex"}, "directory": null});
    let request: StartCliWorkbenchSession = serde_json::from_value(legacy.clone()).unwrap();
    assert!(!request.auto_resume);
    assert_eq!(serde_json::to_value(&request).unwrap(), legacy);
}

#[tokio::test]
async fn workbench_recovery_gateway_stop_persists_before_exit_and_isolates_accounts() {
    let fixture = Fixture::new();
    let gateway = fixture.gateway(Uuid::new_v4());
    let record = fixture.seed(&gateway);
    let pty = fixture.launch(&gateway, gateway.journal().await.unwrap(), record).await.unwrap();
    let other = ProjectScope::new(
        fixture.scope.tenant_scope().clone().with_user_id(UserId::new("other").unwrap()),
        "project".into(),
    )
    .unwrap();
    let authority = Authority::recovery_fixture(gateway.clone());
    assert!(stop(&authority, &other, &fixture.id).await.unwrap().is_none());
    assert!(gateway.records(&other).await.unwrap().is_empty());
    assert!(pty.exit_status().unwrap().is_none());
    assert!(stop(&authority, &fixture.scope, &fixture.id).await.unwrap().is_some());
    assert_eq!(fixture.status(&gateway), (Status::Stopped, None));
    fixture.detach(true).await;
    let restarted = fixture.gateway(Uuid::new_v4());
    fixture.dispatch(&restarted, RecoveryRequest::Manual, fixture.directories()).await;
    assert_eq!(fixture.status(&restarted), (Status::Stopped, None));
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn workbench_recovery_gateway_missing_directory_can_retry_but_automatic_runs_once() {
    let fixture = Fixture::new();
    let gateway = fixture.gateway(Uuid::new_v4());
    fixture.initial_ended(&gateway);
    let request = RecoveryRequest::Automatic { round: gateway.identity().unwrap().round };
    fixture.dispatch(&gateway, request, HashSet::new()).await;
    assert_eq!(fixture.status(&gateway), (Status::Unavailable, Some(Reason::DirectoryUnavailable)));
    fixture.dispatch(&gateway, request, fixture.directories()).await;
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 0);
    fixture.dispatch(&gateway, RecoveryRequest::Manual, fixture.directories()).await;
    assert_eq!(fixture.status(&gateway), (Status::Reopened, None));
    assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);
    fixture.detach(true).await;
}

#[tokio::test]
async fn workbench_recovery_gateway_deduplicates_native_reference_across_records() {
    let fixture = Fixture::new();
    let gateway = fixture.gateway(Uuid::new_v4());
    fixture.initial_ended(&gateway);
    let other = Fixture {
        _root: tempfile::tempdir().unwrap(),
        runtime: fixture.runtime.clone(),
        directory: fixture.directory.clone(),
        scope: fixture.scope.clone(),
        id: Uuid::new_v4().to_string(),
        reference: fixture.reference.clone(),
        launches: AtomicUsize::new(0),
    };
    other.initial_ended(&gateway);
    fixture.dispatch(&gateway, RecoveryRequest::Manual, fixture.directories()).await;
    let result = gateway
        .dispatch(
            &other.scope,
            &other.id,
            &other.directories(),
            RecoveryRequest::Manual,
            |_, _| async { panic!("an occupied native reference cannot spawn another PTY") },
        )
        .await;
    assert!(matches!(result, Err(WorkbenchError(StatusCode::CONFLICT, _))));
    assert!(other.record(&gateway).attempt.is_none());
    fixture.detach(true).await;
    other.dispatch(&gateway, RecoveryRequest::Manual, other.directories()).await;
    assert_eq!(other.status(&gateway), (Status::Reopened, None));
    other.detach(true).await;
}

#[tokio::test]
async fn workbench_recovery_gateway_forwarded_and_child_routes_cannot_launch() {
    let tenant = TenantScope::new("native-fixture", "recovery-forwarded").unwrap();
    let forwarded =
        router::<()>().layer(Extension(tenant)).layer(Extension(LocalWorkbenchGateway::default()));
    for (method, expected, body) in [
        ("GET", StatusCode::OK, ""),
        ("POST", StatusCode::SERVICE_UNAVAILABLE, r#"{"action":"automatic"}"#),
    ] {
        let response = forwarded
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(ROUTE)
                    .extension(ConnectInfo(
                        "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
                    ))
                    .header("forwarded", "for=127.0.0.1")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        if method == "GET" {
            let body = to_bytes(response.into_body(), 4096).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"supported_targets": [], "sessions": []})
            );
        }
    }
    let child = collaboration_routes::<()>()
        .oneshot(Request::get(ROUTE).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(child.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn workbench_recovery_screen_activity_never_controls_reopen() {
    const PANEL: &str = "\x1b[2J\x1b[1;1H▌ check workbench status fallback\n\
                         \x1b[3;1H• Working (2s • esc to interrupt)\n\
                         \x1b[5;1H› Ask Codex to do anything\n\
                         \x1b[7;1H  ? for shortcuts                                             94% context left";
    const TITLE: &str = "\x1b]2;Action Required\x07";

    // A plain PTY can display the same panel without enrolling in recovery.
    let plain = Fixture::new();
    let gateway = plain.gateway(Uuid::new_v4());
    let mut command = Command::new("/usr/bin/printf");
    command.current_dir(&plain.directory).args(["%s", PANEL]);
    let process =
        WorkbenchPty::spawn(command, &plain.runtime, PtySize { rows: 24, cols: 80 }).unwrap();
    let untracked = terminal::fixture_pty(process);
    tokio::time::timeout(Duration::from_secs(5), async {
        while untracked.agent_activity("codex") != Some(Activity::Working) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(untracked.recovery_generation(), None);
    assert_eq!(untracked.codex_confirmation(), None);
    assert!(gateway.records(&plain.scope).await.unwrap().is_empty());

    for (output, trusted) in [
        ("", None),
        ("Quoted example: Action Required, press enter to approve", None),
        (PANEL, None),
        (TITLE, Some(Activity::NeedsInput)),
    ] {
        for automatic in [true, false] {
            let mut fixture = Fixture::new();
            fixture.initial_output = output;
            let boot = Uuid::new_v4();
            let first = fixture.gateway(boot);
            let store = first.journal().await.unwrap();
            let seed = fixture.seed(&first);
            let pty = fixture.launch(&first, store.clone(), seed).await.unwrap();
            if !automatic {
                store.disable_auto_resume(&fixture.scope, &fixture.id).unwrap();
            }
            let mut expected = fixture.record(&first);
            let generation = expected.attempt.unwrap().generation;
            expected.activity = trusted;
            tokio::time::timeout(Duration::from_secs(5), async {
                if !output.is_empty() {
                    let tail = output.rsplit('\n').next().unwrap().as_bytes();
                    while !fixture.terminal_bytes().await.ends_with(tail) {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                }
                if output == PANEL {
                    assert_eq!(pty.agent_activity("codex"), Some(Activity::Working));
                }
                // Discard any pending notification and wait for a full observation cycle.
                pty.supervision_cycle.notified().await;
                pty.supervision_cycle.notified().await;
            })
            .await
            .unwrap();
            assert_eq!(fixture.record(&first), expected);
            assert_eq!(pty.codex_confirmation(), None);
            let request = RecoveryRequest::Automatic { round: first.identity().unwrap().round };
            fixture.dispatch(&first, request, fixture.directories()).await;
            assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);
            assert_eq!(fixture.status(&first), (Status::Attached, None));
            assert_eq!(fixture.record(&first), expected);

            // The supervisor deduplicates unchanged titles. Only the shutdown read
            // can restore this title after the persisted value changes.
            if trusted.is_some() {
                store
                    .observe_activity(&fixture.scope, &fixture.id, generation, Activity::Idle)
                    .unwrap();
            }
            fixture.detach(true).await;
            expected.state = RecoveryState::Interrupted;
            expected.attempt = None;
            assert_eq!(fixture.record(&first), expected);
            assert_eq!(expected.can_recover_automatically(), automatic);
            assert_eq!(pty.input_writes.load(Ordering::Relaxed), 0);

            let next = fixture.gateway(boot);
            let request = RecoveryRequest::Automatic { round: next.identity().unwrap().round };
            fixture.dispatch(&next, request, fixture.directories()).await;
            let reopened = fixture.record(&next);
            if !automatic {
                assert_eq!(reopened, expected);
                assert_eq!(fixture.launches.load(Ordering::SeqCst), 1);
                continue;
            }
            assert_eq!(fixture.status(&next), (Status::Reopened, None));
            assert_eq!(reopened.previous_turn_interrupted, trusted.is_some());
            assert_eq!(reopened.activity, None);
            assert_eq!(reopened.reference, expected.reference);
            assert!(matches!(
                store.observe_activity(&fixture.scope, &fixture.id, generation, Activity::Working),
                Err(RecoveryStoreError::StaleAttempt)
            ));
            assert_eq!(fixture.record(&next), reopened);
            let current = live_pty(&fixture.scope, &reopened).unwrap();
            assert!(fixture.terminal_bytes().await.is_empty());
            let authority = Authority::recovery_fixture(next.clone());
            assert!(stop(&authority, &fixture.scope, &fixture.id).await.unwrap().is_some());
            fixture.detach(true).await;
            assert_eq!(current.input_writes.load(Ordering::Relaxed), 0);
            fixture.dispatch(&next, RecoveryRequest::Manual, fixture.directories()).await;
            assert_eq!(fixture.status(&next), (Status::Stopped, None));
            assert_eq!(fixture.launches.load(Ordering::SeqCst), 2);
        }
    }
}

#[test]
fn acp_native_15_recovery_rejects_terminal_selection_updates() {
    let fixture = Fixture::new();
    let gateway = fixture.gateway(Uuid::new_v4());
    let before = fixture.seed(&gateway);
    let attempt = before.attempt.unwrap();
    let store = gateway.journal.get().unwrap();
    assert!(
        store
            .update_acp_native(&fixture.scope, &fixture.id, attempt.generation, attempt.owner, None)
            .is_err()
    );
    assert_eq!(fixture.record(&gateway).launch, before.launch);
}
