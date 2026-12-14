use std::sync::{Arc, Mutex};

use vw_acp::{
    OutputErrorOrigin, QueueControlFuture, QueueOwnerActiveSessionController,
    QueueOwnerTurnController, QueueOwnerTurnControllerOptions, QueueOwnerTurnState,
};

#[derive(Default)]
struct ActiveControllerState {
    has_active_prompt: bool,
    cancel_calls: usize,
    mode_calls: Vec<String>,
    model_calls: Vec<String>,
}

#[derive(Clone)]
struct TestActiveController {
    state: Arc<Mutex<ActiveControllerState>>,
}

impl QueueOwnerActiveSessionController for TestActiveController {
    fn has_active_prompt(&self) -> bool {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).has_active_prompt
    }

    fn request_cancel_active_prompt(&self) -> QueueControlFuture<bool> {
        let state = self.state.clone();
        Box::pin(async move {
            let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            state.cancel_calls += 1;
            Ok(true)
        })
    }

    fn set_session_mode(&self, mode_id: String) -> QueueControlFuture<()> {
        let state = self.state.clone();
        Box::pin(async move {
            state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).mode_calls.push(mode_id);
            Ok(())
        })
    }

    fn set_session_model(&self, model_id: String) -> QueueControlFuture<()> {
        let state = self.state.clone();
        Box::pin(async move {
            state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .model_calls
                .push(model_id);
            Ok(())
        })
    }

    fn set_session_config_option(
        &self,
        _config_id: String,
        _value: String,
    ) -> QueueControlFuture<agent_client_protocol::SetSessionConfigOptionResponse> {
        Box::pin(async move { unreachable!() })
    }
}

fn create_controller(
    timeouts: Arc<Mutex<Vec<Option<u64>>>>,
    fallback_mode_calls: Arc<Mutex<Vec<String>>>,
    fallback_model_calls: Arc<Mutex<Vec<String>>>,
) -> QueueOwnerTurnController {
    QueueOwnerTurnController::new(QueueOwnerTurnControllerOptions {
        with_timeout: Arc::new(move |future, timeout_ms| {
            let timeouts = timeouts.clone();
            Box::pin(async move {
                timeouts.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(timeout_ms);
                future.await
            })
        }),
        with_timeout_config_option: Arc::new(|future, _timeout_ms| future),
        set_session_mode_fallback: Arc::new(move |mode_id, _timeout_ms| {
            let fallback_mode_calls = fallback_mode_calls.clone();
            Box::pin(async move {
                fallback_mode_calls
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(mode_id);
                Ok(())
            })
        }),
        set_session_model_fallback: Arc::new(move |model_id, _timeout_ms| {
            let fallback_model_calls = fallback_model_calls.clone();
            Box::pin(async move {
                fallback_model_calls
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(model_id);
                Ok(())
            })
        }),
        set_session_config_option_fallback: Arc::new(|_, _, _| {
            Box::pin(async move { unreachable!() })
        }),
    })
}

#[tokio::test]
async fn queue_owner_turn_controller_defers_cancel_until_prompt_is_active() {
    let timeouts = Arc::new(Mutex::new(Vec::new()));
    let fallback_mode_calls = Arc::new(Mutex::new(Vec::new()));
    let fallback_model_calls = Arc::new(Mutex::new(Vec::new()));
    let mut controller = create_controller(timeouts, fallback_mode_calls, fallback_model_calls);

    controller.begin_turn();
    assert_eq!(controller.lifecycle_state(), QueueOwnerTurnState::Starting);
    assert!(controller.request_cancel().await.expect("cancel request should succeed"));
    assert!(controller.has_pending_cancel());

    let active_state = Arc::new(Mutex::new(ActiveControllerState {
        has_active_prompt: true,
        ..ActiveControllerState::default()
    }));
    controller
        .set_active_controller(Arc::new(TestActiveController { state: active_state.clone() }));
    controller.mark_prompt_active();

    assert!(controller.apply_pending_cancel().await.expect("deferred cancel should succeed"));
    assert_eq!(controller.lifecycle_state(), QueueOwnerTurnState::Active);
    assert!(!controller.has_pending_cancel());
    assert_eq!(
        active_state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).cancel_calls,
        1
    );
}

#[tokio::test]
async fn queue_owner_turn_controller_prefers_active_controller_and_falls_back_when_missing() {
    let timeouts = Arc::new(Mutex::new(Vec::new()));
    let fallback_mode_calls = Arc::new(Mutex::new(Vec::new()));
    let fallback_model_calls = Arc::new(Mutex::new(Vec::new()));
    let mut controller = create_controller(
        timeouts.clone(),
        fallback_mode_calls.clone(),
        fallback_model_calls.clone(),
    );

    let active_state = Arc::new(Mutex::new(ActiveControllerState {
        has_active_prompt: true,
        ..ActiveControllerState::default()
    }));
    controller
        .set_active_controller(Arc::new(TestActiveController { state: active_state.clone() }));

    controller
        .set_session_mode("mode-a", Some(25))
        .await
        .expect("active mode change should succeed");
    controller
        .set_session_model("model-a", Some(50))
        .await
        .expect("active model change should succeed");
    controller.clear_active_controller();
    controller
        .set_session_mode("mode-b", Some(75))
        .await
        .expect("fallback mode change should succeed");
    controller
        .set_session_model("model-b", None)
        .await
        .expect("fallback model change should succeed");

    let active_state = active_state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    assert_eq!(active_state.mode_calls, vec!["mode-a".to_string()]);
    assert_eq!(active_state.model_calls, vec!["model-a".to_string()]);
    assert_eq!(
        timeouts.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone(),
        vec![Some(25), Some(50)]
    );
    assert_eq!(
        fallback_mode_calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone(),
        vec!["mode-b".to_string()]
    );
    assert_eq!(
        fallback_model_calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone(),
        vec!["model-b".to_string()]
    );
}

#[tokio::test]
async fn queue_owner_turn_controller_rejects_control_requests_while_closing() {
    let timeouts = Arc::new(Mutex::new(Vec::new()));
    let fallback_mode_calls = Arc::new(Mutex::new(Vec::new()));
    let fallback_model_calls = Arc::new(Mutex::new(Vec::new()));
    let mut controller = create_controller(timeouts, fallback_mode_calls, fallback_model_calls);

    controller.begin_closing();
    let error = controller
        .set_session_mode("mode-a", Some(10))
        .await
        .expect_err("closing controller should reject control requests");

    assert_eq!(error.to_string(), "Queue owner is closing");
    assert_eq!(error.detail_code(), Some("QUEUE_OWNER_SHUTTING_DOWN"));
    assert_eq!(error.origin(), Some(OutputErrorOrigin::Queue));
    assert_eq!(error.retryable(), Some(true));
}
