use super::*;
use std::time::Duration;

fn test_observer() -> OtelObserver {
    OtelObserver::new(Some("http://127.0.0.1:19999"), Some("vibewindow-test"))
        .expect("observer creation should not fail with valid endpoint format")
}

#[test]
fn otel_observer_name() {
    let obs = test_observer();
    assert_eq!(obs.name(), "otel");
}

#[test]
fn records_all_events_without_panic() {
    let obs = test_observer();
    obs.record_event(&ObserverEvent::AgentStart {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
    });
    obs.record_event(&ObserverEvent::LlmRequest {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        messages_count: 2,
    });
    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::from_millis(250),
        success: true,
        error_message: None,
        input_tokens: Some(100),
        output_tokens: Some(50),
        cached_tokens: Some(25),
        reasoning_tokens: Some(12),
    });
    obs.record_event(&ObserverEvent::AgentEnd {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::from_millis(500),
        tokens_used: Some(100),
        cost_usd: Some(0.0015),
    });
    obs.record_event(&ObserverEvent::AgentEnd {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::ZERO,
        tokens_used: None,
        cost_usd: None,
    });
    obs.record_event(&ObserverEvent::ToolCallStart { tool: "shell".into() });
    obs.record_event(&ObserverEvent::ToolCall {
        tool: "shell".into(),
        duration: Duration::from_millis(10),
        success: true,
    });
    obs.record_event(&ObserverEvent::ToolCall {
        tool: "file_read".into(),
        duration: Duration::from_millis(5),
        success: false,
    });
    obs.record_event(&ObserverEvent::TurnComplete);
    obs.record_event(&ObserverEvent::ChannelMessage {
        channel: "telegram".into(),
        direction: "inbound".into(),
    });
    obs.record_event(&ObserverEvent::Error {
        component: "provider".into(),
        message: "timeout".into(),
    });
}

#[test]
fn records_all_metrics_without_panic() {
    let obs = test_observer();
    obs.record_metric(&ObserverMetric::RequestLatency(Duration::from_secs(2)));
    obs.record_metric(&ObserverMetric::TokensUsed(500));
    obs.record_metric(&ObserverMetric::TokensUsed(0));
    obs.record_metric(&ObserverMetric::ActiveSessions(3));
    obs.record_metric(&ObserverMetric::QueueDepth(42));
}

#[test]
fn flush_does_not_panic() {
    let obs = test_observer();
    obs.record_event(&ObserverEvent::Error {
        component: "fixture".into(),
        message: "fixture error".into(),
    });
    obs.flush();
}

#[test]
fn otel_records_error_event_without_panic() {
    let obs = test_observer();
    obs.record_event(&ObserverEvent::Error {
        component: "provider".into(),
        message: "connection refused to model endpoint".into(),
    });
}

#[test]
fn otel_records_llm_failure_without_panic() {
    let obs = test_observer();
    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "openrouter".into(),
        model: "missing-model".into(),
        duration: Duration::from_millis(0),
        success: false,
        error_message: Some("404 Not Found".into()),
        input_tokens: None,
        output_tokens: None,
        cached_tokens: None,
        reasoning_tokens: None,
    });
}

#[test]
fn otel_flush_idempotent_with_unreachable_endpoint() {
    let obs = test_observer();
    obs.flush();
    obs.flush();
    obs.flush();
}

#[test]
fn otel_records_zero_duration_metrics() {
    let obs = test_observer();
    obs.record_metric(&ObserverMetric::RequestLatency(Duration::ZERO));
    obs.record_metric(&ObserverMetric::TokensUsed(0));
    obs.record_metric(&ObserverMetric::ActiveSessions(0));
    obs.record_metric(&ObserverMetric::QueueDepth(0));
}

#[test]
fn otel_observer_creation_with_valid_endpoint_succeeds() {
    let result = OtelObserver::new(Some("http://127.0.0.1:12345"), Some("vibewindow-test"));
    assert!(result.is_ok(), "observer creation must succeed even with unreachable endpoint");
}

#[test]
fn otel_observer_defaults_and_downcast_are_available() {
    let obs =
        OtelObserver::new(None, None).expect("default observer configuration should be valid");

    assert_eq!(obs.name(), "otel");
    assert!(obs.as_any().downcast_ref::<OtelObserver>().is_some());
}

#[test]
fn otel_extreme_durations_use_safe_start_time_fallbacks() {
    let obs = test_observer();

    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::MAX,
        success: true,
        error_message: None,
        input_tokens: None,
        output_tokens: None,
        cached_tokens: None,
        reasoning_tokens: None,
    });
    obs.record_event(&ObserverEvent::AgentEnd {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::MAX,
        tokens_used: None,
        cost_usd: None,
    });
    obs.record_event(&ObserverEvent::ToolCall {
        tool: "shell".into(),
        duration: Duration::MAX,
        success: false,
    });
}
