use super::super::recovery_store::NativeSessionRef;
use super::*;

#[test]
fn workbench_recovery_acp_original_id_is_eligible_after_gateway_restart() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().canonicalize().unwrap().into_os_string().into_string().unwrap();
    let scope =
        ProjectScope::new(TenantScope::new("fixture", "account").unwrap(), "project".into())
            .unwrap();
    let store = RecoveryStore::open(root.path()).unwrap();
    let owner = AttemptOwner {
        boot_id: Uuid::new_v4(),
        gateway: process_identity(std::process::id()).unwrap(),
    };
    let logical_id = "ses_original";
    let launch = RecoveryLaunch {
        host_id: "host".into(),
        directory: directory.clone(),
        target: RecoveryTarget::Acp {
            agent: "codex".into(),
            options: CliWorkbenchAcpOptions {
                acp_native_selection: None,
                model_source: AcpModelSource::CliLocal,
                model: None,
                reasoning_effort: None,
                employee_target: None,
            },
        },
    };
    let generation =
        store.create(&scope, logical_id, launch, true, owner).unwrap().attempt.unwrap().generation;
    store
        .record_reference(
            &scope,
            logical_id,
            generation,
            NativeSessionRef::Acp {
                id: "original-acp-id".into(),
                backend: "codex".into(),
                installation_id: "installation".into(),
            },
        )
        .unwrap();
    let record = store.get(&scope, logical_id).unwrap();
    assert_eq!(record.session_id, logical_id);
    let directories = HashSet::from([directory]);
    assert_eq!(
        status(&scope, &record, Some(("host", owner.boot_id)), &directories),
        (Status::WaitingForProcess, None)
    );
    assert_eq!(
        status(&scope, &record, Some(("host", Uuid::new_v4())), &directories),
        (Status::Ready, None)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workbench_recovery_acp_loads_original_without_replaying_a_turn() {
    use crate::gateway::api::handlers::cli_workbench_tests::run_isolated_acp_peer_test;

    if run_isolated_acp_peer_test(concat!(
        module_path!(),
        "::workbench_recovery_acp_loads_original_without_replaying_a_turn"
    ))
    .await
    {
        return;
    }

    exercise_reopen(false).await;
}

#[cfg(test)]
mod acp_native_19_workbench {
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn acp_native_15_reopen_uses_confirmed_model_without_resubmitting() {
        use crate::gateway::api::handlers::cli_workbench_tests::run_isolated_acp_peer_test;
        if !run_isolated_acp_peer_test(concat!(
            module_path!(),
            "::acp_native_15_reopen_uses_confirmed_model_without_resubmitting"
        ))
        .await
        {
            super::exercise_reopen(true).await;
        }
    }
}

async fn exercise_reopen(with_model: bool) {
    use crate::gateway::api::handlers::cli_workbench_tests::{ACP_PEER, request, wait_for_state};
    use vw_api_acp_model::native_options::{AcpNativeResponse, AcpNativeSessionUpdate};
    let _guard = crate::test_support::global_async_env_lock().lock().await;
    let _config = crate::session::llm::recovery_test_support::RecoveryConfig::new(
        "https://example.test/v1",
        None,
    )
    .await;
    let tenant = TenantScope::new("workbench-recovery-acp", Uuid::new_v4().to_string()).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path().canonicalize().unwrap();
    let directory = root.to_str().unwrap().to_owned();
    let (project, _) = crate::project::from_directory(&tenant, &root).await.unwrap();
    let scope = project_scope(tenant.clone(), project.id.clone()).unwrap();
    let script = root.join("peer.py");
    let prompts = root.join("prompts.txt");
    let rpc = root.join("rpc.txt");
    let peer = if with_model {
        ACP_PEER.replace("out.write(marker +", "out.write(current +").replace(
            "    if method == 'session/prompt':",
            r#"    if method in ('session/new', 'session/load', 'session/set_config_option'):
        choices = ['default', 'first']
        if not os.path.exists(os.path.join(os.path.dirname(__file__), 'removed')):
            choices.append('second')
        if method == 'session/set_config_option':
            current = req['params']['value']
            assert current in choices
        else:
            current = 'default'
        result['configOptions'] = [dict(id='model', name='Model', category='model',
            type='select', currentValue=current, options=[dict(value=v, name=v) for v in choices])]
    if method == 'session/prompt':
        assert current == ('first' if not os.path.exists(sys.argv[1]) else 'second')"#,
        )
    } else {
        ACP_PEER.to_owned()
    };
    std::fs::write(&script, peer).unwrap();
    let selection = |value: &str| {
        json!({"backend":"claude","values":[
            {"address":{"config":"model"},"value":value}
        ]})
    };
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
            "acp": {"claude": {"command": "python3", "args": [script, prompts, rpc]}}
        }),
    )
    .await
    .unwrap();

    let storage = tempfile::tempdir().unwrap();
    let gateway = || {
        Arc::new(Supervisor {
            identity: OnceLock::from(Some(HostIdentity {
                host: "fixture-host".into(),
                owner: AttemptOwner {
                    boot_id: Uuid::new_v4(),
                    gateway: process_identity(std::process::id()).unwrap(),
                },
                round: Uuid::new_v4(),
            })),
            journal: tokio::sync::OnceCell::new_with(Some(Arc::new(
                RecoveryStore::open(storage.path()).unwrap(),
            ))),
            ..Supervisor::default()
        })
    };
    let first = gateway();
    let first_authority = Authority::recovery_fixture(first.clone());
    let (_, Json(session)) = super::super::start(
        Extension(tenant.clone()),
        Path(project.id.clone()),
        first_authority.clone(),
        Default::default(),
        Json(
            serde_json::from_value(json!({
                "target": {"kind": "acp", "agent": "acp-claude"},
                "acp": {"model_source": "cli_local",
                    "acp_native_selection": with_model.then(|| selection("first"))},
                "auto_resume": true,
            }))
            .unwrap(),
        ),
    )
    .await
    .unwrap();
    let id = session.id;
    let messages = format!("/v1/projects/{}/cli-workbench/sessions/{id}/messages", project.id);
    let original = json!({"request_id": "original", "text": "first turn"});
    assert_eq!(request(&tenant, "POST", &messages, original.clone()).await.0, StatusCode::OK);
    wait_for_state(&tenant, &format!("{messages}/original"), |value| value["state"] == "completed")
        .await;
    if with_model {
        let update = AcpNativeSessionUpdate::Set {
            acp_native_selection: serde_json::from_value(selection("second")).unwrap(),
        };
        let Json(reply) = native_options::access(
            scope.clone(),
            id.clone(),
            first_authority.clone(),
            Some(update),
        )
        .await
        .unwrap();
        assert!(matches!(reply, AcpNativeResponse::Catalog(_)), "{reply:?}");
    }
    let (_, accepted) =
        request(&tenant, "POST", &messages, json!({"request_id":"pending","text":"second turn"}))
            .await;
    let pending = wait_for_state(&tenant, &format!("{messages}/pending"), |value| {
        value["state"] == "waiting_for_approval"
    })
    .await;
    let approvals = pending["approval_request_id"].as_str().unwrap();
    let directories = HashSet::from([directory.clone()]);
    let attached = snapshot(&first, &scope, directories.clone()).await.unwrap();
    assert_eq!(attached.sessions[0].status, Status::Attached);
    if with_model {
        assert_eq!(json!(attached.sessions[0].acp_native_selection), selection("second"));
        let Json(reply) = native_options::access(
            scope.clone(),
            id.clone(),
            first_authority.clone(),
            Some(AcpNativeSessionUpdate::Clear),
        )
        .await
        .unwrap();
        assert_eq!(json!(reply), json!({"failed":"busy"}));
    }
    assert_eq!(pending["turn_id"], accepted["turn_id"]);
    assert_eq!(
        request(&tenant, "GET", &format!("{messages}/pending"), Value::Null).await.1,
        pending
    );

    let journal = first.journal().await.unwrap();
    let before = journal.get(&scope, &id).unwrap();
    let Some(NativeSessionRef::Acp { id: native, .. }) = before.reference else {
        panic!("native session ID was not journaled");
    };
    {
        let mut workbench = WORKBENCH.lock();
        workbench.acp_recovery.remove(&id);
        workbench.sessions[&id].turn.as_ref().unwrap().cancel.cancel();
    }
    wait_for_state(&tenant, &format!("{messages}/pending"), |value| value["state"] == "failed")
        .await;
    llm_runtime::acp::session::close_logical_session(&tenant, &id, &directory).await.unwrap();
    {
        let mut workbench = WORKBENCH.lock();
        workbench.sessions.remove(&id);
        workbench.deliveries.retain(|(project, _), _| project != &scope);
    }

    if with_model {
        // Simulate interruption between the runtime commit and journal refresh.
        let attempt = before.attempt.unwrap();
        let old = serde_json::from_value(selection("first")).unwrap();
        assert!(
            journal
                .update_acp_native(&scope, &id, attempt.generation + 1, attempt.owner, None,)
                .is_err()
        );
        journal
            .update_acp_native(&scope, &id, attempt.generation, attempt.owner, Some(old))
            .unwrap();
    }
    let restarted = gateway();
    let status_before = snapshot(&restarted, &scope, directories.clone()).await.unwrap();
    assert!(status_before.sessions[0].previous_turn_interrupted);
    let recover = |gateway: Arc<Supervisor>, action| {
        let scope = scope.clone();
        async move {
            let authority = Authority::recovery_fixture(gateway.clone());
            let Json(mut recovery) = apply(
                Extension(scope.tenant_scope().clone()),
                Query(ProjectQuery { project: scope.project_id().as_ref().to_owned() }),
                authority,
                Json(action),
            )
            .await
            .unwrap();
            assert_eq!(recovery.sessions.len(), 1);
            recovery.sessions.remove(0)
        }
    };
    let restored = recover(restarted.clone(), Action::Automatic).await;
    assert_eq!(restored.id, id);
    if with_model {
        assert_eq!(json!(restored.acp_native_selection), selection("second"));
    }
    assert_eq!(restored.status, Status::Reopened);
    assert!(restored.previous_turn_interrupted);
    let repeated = recover(restarted, Action::Automatic).await;
    assert_eq!(repeated.id, id);
    assert_eq!(repeated.status, Status::Reopened);
    let seen = std::fs::read_to_string(&rpc).unwrap();
    assert_eq!(seen.lines().filter(|line| line.starts_with("session/new:")).count(), 1);
    assert_eq!(
        seen.lines().filter(|line| line.starts_with("session/load:")).collect::<Vec<_>>(),
        [format!("session/load:{native}")]
    );
    assert_eq!(std::fs::read_to_string(&prompts).unwrap(), if with_model { "first\nsecond\n" } else { "first turn\nsecond turn\n" });

    let directory_query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("directory", &directory)
        .finish();
    let permission_path = format!("/v1/permission/{approvals}/reply?{directory_query}");
    let (approved, _) = request(&tenant, "POST", &permission_path, json!({"reply": "once"})).await;
    assert!(!approved.is_success());
    assert_eq!(request(&tenant, "POST", &messages, original).await.0, StatusCode::CONFLICT);
    assert_eq!(
        request(
            &tenant,
            "POST",
            &messages,
            json!({
                "request_id":"fresh","text":"first turn",
            })
        )
        .await
        .0,
        StatusCode::OK
    );
    wait_for_state(&tenant, &format!("{messages}/fresh"), |value| value["state"] == "completed")
        .await;
    assert_eq!(std::fs::read_to_string(&prompts).unwrap(), if with_model { "first\nsecond\nsecond\n" } else { "first turn\nsecond turn\nfirst turn\n" });
    llm_runtime::acp::session::close_logical_session(&tenant, &id, &directory).await.unwrap();
    {
        let mut workbench = WORKBENCH.lock();
        workbench.sessions.remove(&id);
        workbench.acp_recovery.remove(&id);
        workbench.deliveries.retain(|(project, _), _| project != &scope);
    }
    if with_model {
        std::fs::write(root.join("removed"), "").unwrap();
        let stale = recover(gateway(), Action::Retry { session_id: id.clone() }).await;
        assert_eq!(stale.status, Status::Unavailable);
        assert_eq!(stale.reason, Some(Reason::HistoryMismatch));
        assert_eq!(json!(stale.acp_native_selection), selection("second"));
    }
    std::fs::write(root.join("unsupported"), "").unwrap();
    let unsupported = recover(gateway(), Action::Retry { session_id: id.clone() }).await;
    assert_eq!(unsupported.status, Status::Unavailable);
    assert_eq!(unsupported.reason, Some(Reason::UnsupportedTarget));
    let seen = std::fs::read_to_string(&rpc).unwrap();
    assert_eq!(seen.lines().filter(|line| line.starts_with("session/new:")).count(), 1);
    assert_eq!(seen.lines().filter(|line| line.starts_with("session/prompt:")).count(), 3);
}
