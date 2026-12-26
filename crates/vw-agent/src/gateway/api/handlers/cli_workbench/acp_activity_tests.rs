use super::super::cli_workbench_tests::{assert_acp_projection, request};
use super::*;
use std::collections::BTreeSet;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

// Only replace the gateway stream producer for sessions owned by this test.
static STREAMS: LazyLock<Mutex<HashMap<String, UnboundedReceiver<Value>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn take_stream(session: &str) -> Option<UnboundedReceiver<Value>> {
    STREAMS.lock().remove(session)
}

struct Peer<'a> {
    tenant: &'a TenantScope,
    sessions: &'a str,
    id: &'a str,
}

impl Peer<'_> {
    async fn listed(&self, state: &str) {
        let (status, list) = request(self.tenant, "GET", self.sessions, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        let session = list.as_array().unwrap().iter().find(|s| s["id"] == self.id).unwrap();
        assert_eq!(session["state"], state);
        let project = session["project_id"].as_str().unwrap();
        for _ in 0..2 {
            let (status, catalog) =
                request(self.tenant, "GET", "/v1/cli-workbench/projects", Value::Null).await;
            assert_eq!(status, StatusCode::OK);
            assert_acp_projection(&catalog, project, &list);
        }
    }

    async fn begin(&self) -> (CliWorkbenchMessage, UnboundedSender<Value>) {
        let (tx, rx) = mpsc::unbounded_channel();
        assert!(STREAMS.lock().insert(self.id.into(), rx).is_none());
        let path = format!("{}/{}/messages", self.sessions, self.id);
        let key = uuid::Uuid::new_v4().to_string();
        let (status, body) =
            request(self.tenant, "POST", &path, json!({"request_id": key, "text": "fixture"}))
                .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let mut accepted: CliWorkbenchMessage = serde_json::from_value(body).unwrap();
        assert_eq!(accepted.id.request_id, key);
        assert_eq!(accepted.id.target_session_id, self.id);
        assert_eq!(accepted.id.sender_user_id.as_str(), self.tenant.user_id().as_ref());
        assert_eq!(accepted.state, MessageState::Accepted);
        self.message(&accepted, MessageState::Submitted).await;
        let assistant = uuid::Uuid::new_v4().to_string();
        bind_assistant_message(self.tenant, self.id, &accepted.turn_id, &assistant);
        // The accepted response predates binding. Expect the new identity on subsequent reads.
        accepted.assistant_message_id = Some(assistant.clone());
        let bound = self.message(&accepted, MessageState::Submitted).await;
        assert_eq!(bound.assistant_message_id.as_deref(), Some(assistant.as_str()));
        self.listed("running").await;
        (bound, tx)
    }

    async fn message(
        &self,
        sent: &CliWorkbenchMessage,
        expected: MessageState,
    ) -> CliWorkbenchMessage {
        let mut updates = {
            let workbench = WORKBENCH.lock();
            let scope = &workbench.sessions[self.id].scope;
            workbench.deliveries[&(scope.clone(), sent.id.request_id.clone())].updates.clone()
        };
        tokio::time::timeout(
            Duration::from_secs(10),
            updates.wait_for(|m| m.state == expected || m.state.is_terminal()),
        )
        .await
        .unwrap()
        .unwrap();
        let path = format!("{}/{}/messages/{}", self.sessions, self.id, sent.id.request_id);
        let (status, body) = request(self.tenant, "GET", &path, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        #[cfg(unix)]
        {
            let event =
                super::super::cli_workbench_tests::wait_for_state(self.tenant, &path, |value| {
                    value["state"] == body["state"]
                })
                .await;
            assert_eq!(event, body);
        }
        let message: CliWorkbenchMessage = serde_json::from_value(body).unwrap();
        assert_eq!(message.id, sent.id);
        assert_eq!(message.turn_id, sent.turn_id);
        assert_eq!(message.assistant_message_id, sent.assistant_message_id);
        assert_eq!(message.state, expected);
        message
    }

    fn approval(&self, sent: &CliWorkbenchMessage, id: &str, pending: bool) {
        approval_changed(self.tenant, self.id, sent.assistant_message_id.as_deref(), id, pending);
    }

    async fn replay(&self) {
        self.listed("ready").await;
        let (first, tx) = self.begin().await;
        self.approval(&first, "one", true);
        self.approval(&first, "two", true);
        self.listed("waiting_for_approval").await;
        let waiting = MessageState::WaitingForApproval;
        assert_eq!(self.message(&first, waiting).await.approval_request_id.as_deref(), Some("one"));
        self.approval(&first, "one", false);
        self.listed("waiting_for_approval").await;
        assert_eq!(self.message(&first, waiting).await.approval_request_id.as_deref(), Some("two"));
        self.approval(&first, "two", false);
        self.listed("running").await;
        assert!(self.message(&first, MessageState::Submitted).await.approval_request_id.is_none());
        tx.send(json!({"type":"chat.delta","session_id":self.id,"delta":"ok"})).unwrap();
        complete(tx, &first, "stop");
        let done = self.message(&first, MessageState::Completed).await;
        assert_eq!(done.output, "ok");
        assert_eq!(done.approval_history, ["one", "two"]);
        self.listed("ready").await;

        let (denied, tx) = self.begin().await;
        assert_ne!(denied.turn_id, first.turn_id);
        self.approval(&denied, "deny", true);
        self.approval(&first, "expired", true);
        finish_turn(self.id, &first.turn_id, Err(ErrorCode::Disconnected));
        self.listed("waiting_for_approval").await;
        assert_eq!(self.message(&denied, waiting).await.approval_history, ["deny"]);
        self.approval(&denied, "deny", false);
        // The ACP peer returns a cancelled finish reason after rejection.
        complete(tx, &denied, "cancelled");
        let failed = self.message(&denied, MessageState::Failed).await;
        assert_eq!(failed.error, Some(ErrorCode::Cancelled));
        assert!(failed.approval_request_id.is_none());
        self.listed("ready").await;

        let (lost, tx) = self.begin().await;
        drop(tx);
        let failed = self.message(&lost, MessageState::Failed).await;
        assert_eq!(failed.error, Some(ErrorCode::Disconnected));
        self.listed("disconnected").await;
        finish_turn(self.id, &lost.turn_id, Ok(lost.assistant_message_id.clone().unwrap()));
        self.listed("disconnected").await;
        assert_eq!(self.message(&first, MessageState::Completed).await.revision, done.revision);

        assert_eq!(self.message(&lost, MessageState::Failed).await.revision, failed.revision);
    }

    async fn cancel_pending(&self) {
        self.listed("ready").await;
        let (pending, tx) = self.begin().await;
        self.approval(&pending, "cancel", true);
        self.listed("waiting_for_approval").await;
        let (status, stopped) = request(
            self.tenant,
            "POST",
            &format!("{}/{}/stop", self.sessions, self.id),
            Value::Null,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(stopped["state"], "stopping");
        // Hold the channel open until the stop has won the race with the peer.
        self.approval(&pending, "late", true);
        self.approval(&pending, "cancel", false);
        self.listed("stopping").await;
        drop(tx);
        let failed = self.message(&pending, MessageState::Failed).await;
        assert_eq!(failed.error, Some(ErrorCode::Cancelled));
        assert!(failed.approval_request_id.is_none());
        assert_eq!(failed.approval_history, ["cancel"]);
        tokio::time::timeout(Duration::from_secs(10), async {
            while WORKBENCH.lock().sessions[self.id].info.state == ProcessState::Stopping {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        self.approval(&pending, "late", true);
        finish_turn(self.id, &pending.turn_id, Err(ErrorCode::Disconnected));
        self.listed("exited").await;
        assert_eq!(self.message(&pending, MessageState::Failed).await.revision, failed.revision);
    }

    fn cleanup(&self) {
        let mut workbench = WORKBENCH.lock();
        let session = workbench.sessions.remove(self.id).unwrap();
        for key in session.info.recent_request_ids {
            workbench.deliveries.remove(&(session.scope.clone(), key));
        }
    }
}

fn complete(tx: UnboundedSender<Value>, message: &CliWorkbenchMessage, reason: &str) {
    tx.send(json!({"type":"chat.step_finish","finish_reason":reason})).unwrap();
    tx.send(json!({"type":"chat.done","message_id":message.assistant_message_id})).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_workbench_acp_external_activity_by_backend() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "external-activity").unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path().canonicalize().unwrap();
    let (project, _) = crate::project::from_directory(&tenant, &root).await.unwrap();
    let sessions = format!("/v1/projects/{}/cli-workbench/sessions", project.id);
    let keys = acp_agent_registry::agent_registry::built_in_agent_labels()
        .map(|(key, _)| key)
        .filter(|key| *key != acp_agent_registry::EMPLOYEE_ACP_BACKEND)
        .collect::<Vec<_>>();
    let expected = keys.iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(expected.len(), 42);
    let agents = keys
        .iter()
        .map(|key| (format!("acp-{key}"), json!({"enabled":true,"defaults":{"full_access":false}})))
        .collect::<serde_json::Map<_, _>>();
    crate::config::update_global_for_tenant(&tenant, json!({"agents": agents})).await.unwrap();

    let mut replayed = 0;
    let mut covered = BTreeSet::new();
    let mut unavailable = Vec::new();
    eprintln!("platform | backend | source | gateway replay (no vendor CLI)");
    for key in keys {
        let capabilities = llm_runtime::acp::model_source::drivers::capabilities(key);
        let mut positive = false;
        for source in [AcpModelSource::CliLocal, AcpModelSource::SessionModel] {
            let target = json!({"kind":"acp","agent":format!("acp-{key}")});
            let (status, body) = request(
                &tenant,
                "POST",
                &sessions,
                json!({"target":target,"acp":{"model_source":source}}),
            )
            .await;
            let row = format!("{} | {key} | {source:?}", std::env::consts::OS);
            if capabilities.contains(&AcpModelSourceCapability::Supported { source }) {
                assert_eq!(status, StatusCode::CREATED, "{row}: {body}");
                assert_eq!(body["target"], target);
                assert_eq!(body["acp_model_source"], json!(source));
                let id = body["id"].as_str().unwrap();
                let peer = Peer { tenant: &tenant, sessions: &sessions, id };
                peer.replay().await;
                peer.cleanup();

                let (status, next) = request(
                    &tenant,
                    "POST",
                    &sessions,
                    json!({"target":target,"acp":{"model_source":source}}),
                )
                .await;
                assert_eq!(status, StatusCode::CREATED, "{row}");
                assert_eq!(next["target"], target);
                assert_eq!(next["acp_model_source"], json!(source));
                let next_id = next["id"].as_str().unwrap();
                assert_ne!(next_id, id);
                let peer = Peer { tenant: &tenant, sessions: &sessions, id: next_id };
                peer.cancel_pending().await;
                peer.cleanup();
                positive = true;
                replayed += 1;
                eprintln!("ACP snapshot | {row} | replayed");
            } else {
                assert_eq!(status, StatusCode::BAD_REQUEST, "{row}");
                assert_eq!(body["code"], "invalid_request", "{row}");
                assert_eq!(body["message"], "ACP model source unavailable", "{row}");
                eprintln!("ACP snapshot | {row} | rejected");
            }
        }
        if !positive {
            unavailable.push(key);
        }
        assert!(covered.insert(key));
    }
    assert_eq!(covered, expected);
    eprintln!(
        "ACP snapshot | external | ready/running/waiting={} completed/disconnected/exited={replayed} each | no positive replay={unavailable:?}",
        replayed * 2
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn acp_native_15_tab_routes_keep_project_directory_and_selection_together() {
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _fixture = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-fixture", "native-tabs").unwrap();
    crate::config::update_global_for_tenant(
        &tenant,
        json!({
            "agents":{"acp-claude":{"defaults":{"full_access":false}}}
        }),
    )
    .await
    .unwrap();
    let roots = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let mut tabs = Vec::new();
    for (index, root) in roots.iter().enumerate() {
        let directory = root.path().canonicalize().unwrap();
        let (project, _) = crate::project::from_directory(&tenant, &directory).await.unwrap();
        let sessions = format!("/v1/projects/{}/cli-workbench/sessions", project.id);
        let selection = json!({"backend":"claude","values":[
            {"address":"model","value":format!("组织/模型 {index}")}
        ]});
        let (status, body) = request(
            &tenant,
            "POST",
            &sessions,
            json!({
                "target":{"kind":"acp","agent":"acp-claude"},
                "acp":{"model_source":"cli_local","acp_native_selection":selection}
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["acp_native_selection"], selection);
        tabs.push((sessions, body["id"].as_str().unwrap().to_owned(), directory, selection));
    }
    for (index, (sessions, id, directory, selection)) in tabs.iter().enumerate() {
        let path = format!("{sessions}/{}/acp-native-options", tabs[1 - index].1);
        assert_eq!(request(&tenant, "PUT", &path, json!("clear")).await.0, StatusCode::NOT_FOUND);
        let path = format!("{sessions}/{id}/acp-native-options");
        let (_, reply) = request(&tenant, "GET", &path, Value::Null).await;
        assert_eq!(reply, json!({"failed":"connection_required"}));
        let workbench = WORKBENCH.lock();
        let session = &workbench.sessions[id];
        let options =
            turn_options(&session.acp.as_ref().unwrap().options, &session.info.directory, "turn");
        assert_eq!(options["cwd"], json!(directory));
        assert_eq!(options["acp_native_selection"], *selection);
        assert_eq!(options[TURN_OPTION], "turn");
    }
    for (sessions, id, _, _) in &tabs {
        Peer { tenant: &tenant, sessions, id }.cleanup();
    }
}
