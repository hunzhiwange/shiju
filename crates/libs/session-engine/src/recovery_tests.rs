use super::*;

#[test]
fn model_retry_defaults_allow_five_retries_with_exponential_backoff() {
    let budget = RetryBudget::default();
    assert_eq!(budget.max_attempts, 6);
    assert_eq!(
        [0, 1, 2, 3, 4].map(|i| provider_retry_backoff_ms(budget.backoff_ms, i)),
        [500, 1_000, 2_000, 4_000, 5_000],
    );
}

#[test]
fn bad_gateway_recovers_on_sixth_attempt_without_retry_after() {
    let mut budget = RetryBudget { backoff_ms: 0, ..RetryBudget::default() };
    let error = serde_json::to_string(&AssistantError::APIError {
        message: "bad gateway".into(),
        status_code: Some(502),
        is_retryable: true,
        response_headers: Some(Box::new(std::collections::HashMap::from([(
            "content-type".into(),
            "application/json".into(),
        )]))),
        response_body: None,
        metadata: None,
    })
    .unwrap();
    let mut attempts = 0;
    let result = budget.run(
        false,
        None,
        &mut |event| {
            if let StreamEvent::ModelRecovery(recovery) = event
                && matches!(recovery.phase, RecoveryPhase::Waiting)
            {
                assert_eq!(recovery.wait_ms, 0);
            }
            true
        },
        |_| {
            attempts += 1;
            if attempts < 6 { Err(error.clone()) } else { Ok(()) }
        },
    );
    assert!(result.is_ok());
    assert_eq!(attempts, 6);
}

fn connection_error(status_code: Option<i64>) -> String {
    serde_json::to_string(&AssistantError::APIError {
        message: "connection refused".into(),
        status_code,
        is_retryable: true,
        response_headers: None,
        response_body: None,
        metadata: Some(Box::new(std::collections::HashMap::from([(
            "connection_failure".into(),
            "true".into(),
        )]))),
    })
    .unwrap()
}

#[test]
fn connection_failure_waits_even_without_service_retry_budget_and_can_cancel() {
    let cancellation = CancellationToken::new();
    let mut phases = Vec::new();
    let result = RetryBudget::new(0, 0).run(
        false,
        Some(&cancellation),
        &mut |event| {
            if let StreamEvent::ModelRecovery(recovery) = event {
                if matches!(recovery.phase, RecoveryPhase::Waiting) {
                    assert_eq!((recovery.attempt, recovery.max_attempts), (1, 0));
                    assert_eq!(recovery.wait_ms, 5_000);
                    cancellation.cancel();
                }
                phases.push(recovery.phase);
            }
            true
        },
        |_| Err::<(), _>(connection_error(Some(502))),
    );
    assert_eq!(result.unwrap_err(), "执行已取消");
    assert!(phases.iter().any(|phase| matches!(phase, RecoveryPhase::Waiting)));
    assert!(matches!(phases.last(), Some(RecoveryPhase::Cancelled)));
}

#[test]
fn connection_failure_recovers_after_service_budget_is_exhausted() {
    let mut attempts = 0;
    let result = RetryBudget::new(0, 0).run(false, None, &mut |_| true, |_| {
        attempts += 1;
        if attempts == 1 { Err(connection_error(None)) } else { Ok(()) }
    });
    assert!(result.is_ok());
    assert_eq!(attempts, 2);
}

#[test]
fn connection_failure_does_not_replay_visible_output() {
    let mut attempts = 0;
    let result = RetryBudget::new(0, 0).run(false, None, &mut |_| true, |sink| {
        attempts += 1;
        sink(StreamEvent::Delta("partial".into()));
        Err::<(), _>(connection_error(Some(502)))
    });
    assert!(result.is_err());
    assert_eq!(attempts, 1);
}

#[test]
fn service_retry_respects_retry_after_and_remains_cancellable() {
    let cancellation = CancellationToken::new();
    let error = serde_json::to_string(&AssistantError::APIError {
        message: "overloaded".into(),
        status_code: Some(503),
        is_retryable: true,
        response_headers: Some(Box::new(std::collections::HashMap::from([(
            "Retry-After".into(),
            "12".into(),
        )]))),
        response_body: None,
        metadata: None,
    })
    .unwrap();
    let mut waiting = false;
    let result = RetryBudget::new(1, 0).run(
        false,
        Some(&cancellation),
        &mut |event| {
            if let StreamEvent::ModelRecovery(recovery) = event
                && matches!(recovery.phase, RecoveryPhase::Waiting) {
                    assert_eq!(recovery.wait_ms, 12_000);
                    waiting = true;
                    cancellation.cancel();
                }
            true
        },
        |_| Err::<(), _>(error.clone()),
    );
    assert!(waiting);
    assert_eq!(result.unwrap_err(), "执行已取消");
}

#[test]
fn connection_failure_cannot_replay_announced_tool_calls() {
    let mut attempts = 0;
    let result = RetryBudget::default().run(false, None, &mut |_| true, |sink| {
        attempts += 1;
        sink(StreamEvent::ModelToolCalls(vec![crate::processor_events::ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "call".into(),
            name: "write".into(),
            arguments: "{}".into(),
        }]));
        Err::<(), _>(connection_error(Some(502)))
    });
    assert!(!retry_allowed(&result.unwrap_err(), false));
    assert_eq!(attempts, 1);
}
