use super::*;

#[cfg(feature = "test-support")]
#[tokio::test]
async fn observation_survives_between_tool_runtimes() {
    use computer_control::{native::locked_session::LockState, policy::ControlFeature};
    use std::sync::atomic::Ordering;

    #[derive(Default)]
    struct Backend {
        observed: AtomicBool,
    }

    #[async_trait::async_trait]
    impl NativeBackend for Backend {
        async fn observe(&self, _: bool) -> NativeResult<ControlOutput> {
            self.observed.store(true, Ordering::SeqCst);
            Ok(ControlOutput::Observation { text: "fixture window".into(), screenshots: vec![] })
        }

        async fn input(&self, input: &NativeInput) -> NativeResult<()> {
            assert!(matches!(input, NativeInput::ClickElement { .. }));
            if !self.observed.swap(false, Ordering::SeqCst) {
                return Err(ControlErrorCode::TargetChanged.into());
            }
            Ok(())
        }

        fn resolve(&self, _: &ScreenshotReference) -> NativeResult<String> {
            unreachable!("the fixture observation has no screenshots")
        }
    }

    let mut policy = ComputerControlPolicy::new(Default::default());
    policy.set_enabled(&local_user(), ControlFeature::NativeApps, true).unwrap();
    let runtime = NativeControlRuntime::with_factory_and_lock_state(
        Arc::new(RwLock::new(policy)),
        Arc::new(|_, _, _, _, _, _| Ok(Arc::new(Backend::default()))),
        LockState::Unlocked,
    );
    let call_from_tool_runtime = |action| {
        let runtime = runtime.clone();
        tokio::task::spawn_blocking(move || {
            // Match the tool executor's lifetime: the reactor and its tasks are
            // dropped before the next model action creates a new executor.
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
                .block_on(async move {
                    let target = ComputerControlTarget::NativeApp {
                        bundle_id: "com.example.fixture".into(),
                        process_id: 42,
                    };
                    let owner = (TenantScope::default(), "fixture".into(), None);
                    let session = runtime.session(owner, &target).await.unwrap();
                    session.call(action).await.unwrap();
                    session.id.clone()
                })
        })
    };

    let observed = call_from_tool_runtime(ComputerControlAction::NativeObserve { screenshot: false })
        .await.unwrap();
    let clicked = call_from_tool_runtime(ComputerControlAction::NativeInput {
        input: NativeInput::ClickElement { observation_id: "fixture".into(), element_index: 9 },
    }).await.unwrap();
    assert_eq!(observed, clicked);
}

#[tokio::test]
async fn saved_application_approval_respects_master_switch_and_revocation() {
    use computer_control::policy::{ControlFeature, GrantScope};

    let user = local_user();
    let bundle_id = "com.example.fixture".to_owned();
    let target = ComputerControlTarget::NativeApp { bundle_id: bundle_id.clone(), process_id: 42 };
    let mut policy = ComputerControlPolicy::new(Default::default());
    policy.set_enabled(&user, ControlFeature::NativeApps, true).unwrap();
    policy.set_grant(&user, GrantScope::Application(bundle_id.clone()), Some(GrantDecision::Allow)).unwrap();
    let runtime = NativeControlRuntime::with_factory(Arc::new(RwLock::new(policy)), Arc::new(|_, _, _, _, _, _| unreachable!()));
    let cancel = CancellationToken::new();
    let version = runtime.control_policy().read().version();
    assert_eq!(runtime.approve_app(&target, &cancel).await.unwrap(), version);
    runtime.control_policy().write().set_enabled(&user, ControlFeature::NativeApps, false).unwrap();
    assert!(runtime.approve_app(&target, &cancel).await.is_err());

    let mut policy = runtime.control_policy().write();
    policy.set_enabled(&user, ControlFeature::NativeApps, true).unwrap();
    policy.set_grant(&user, GrantScope::Application(bundle_id), Some(GrantDecision::Deny)).unwrap();
    drop(policy);
    assert!(runtime.approve_app(&target, &cancel).await.is_err());
}

#[test]
fn service_action_reply_preserves_rejections_for_the_current_request() {
    use service_backend::action_reply;

    let expected = ControlRequestId("current".into());
    let completed = |request_id, outcome| HostReply::Completed { request_id, outcome };
    let rejected = ControlOutcome::Rejected { error: ControlErrorCode::InvalidRequest };
    assert_eq!(
        action_reply(completed(expected.clone(), rejected.clone()), &expected)
            .unwrap_err()
            .code(),
        ControlErrorCode::InvalidRequest,
    );
    for error in [ControlErrorCode::TargetNotFocused, ControlErrorCode::InputPermissionDenied] {
        assert_eq!(
            action_reply(HostReply::Rejected { error }, &expected).unwrap_err().code(),
            error,
        );
    }
    assert_eq!(
        action_reply(completed(ControlRequestId("other".into()), rejected), &expected)
            .unwrap_err()
            .code(),
        ControlErrorCode::BackendFailure,
    );
}

#[test]
fn cc_runtime_05_rejects_model_authority() {
    let request = json!({"target":{"kind":"native_app","bundle_id":"com.example.fixture","process_id":42},"action":{"action":"stop"}});
    assert!(parse(request.clone()).is_ok());
    for key in ["credential", "permission_version", "session_id"] {
        let mut forged = request.clone();
        forged[key] = json!("foreign");
        assert!(parse(forged).is_err(), "accepted {key}");
    }
}

#[tokio::test]
async fn cc_runtime_05_cancelled_service_cannot_launch_or_resolve() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let backend = service_backend::ServiceBackend::new(
        Default::default(),
        ComputerControlTarget::NativeApp {
            bundle_id: "com.example.fixture".into(),
            process_id: 42,
        },
        cancel,
    );
    assert_eq!(backend.observe(false).await.unwrap_err().code(), ControlErrorCode::Cancelled);
    let reference =
        ScreenshotReference::new("foreign".into(), ScreenshotMimeType::Png, 68, 1, 1).unwrap();
    assert_eq!(backend.resolve(&reference).unwrap_err().code(), ControlErrorCode::Cancelled);
}
