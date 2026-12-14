use super::*;
use std::time::Duration;

#[test]
fn log_observer_name() {
    assert_eq!(LogObserver::new().name(), "log");
}

#[test]
fn log_observer_all_events_no_panic() {
    let obs = LogObserver::new();

    obs.record_event(&ObserverEvent::AgentStart {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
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

    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::from_millis(150),
        success: true,
        error_message: None,
        input_tokens: Some(100),
        output_tokens: Some(50),
        cached_tokens: Some(20),
        reasoning_tokens: Some(10),
    });

    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::from_millis(200),
        success: false,
        error_message: Some("rate limited".into()),
        input_tokens: None,
        output_tokens: None,
        cached_tokens: None,
        reasoning_tokens: None,
    });

    obs.record_event(&ObserverEvent::ToolCall {
        tool: "shell".into(),
        duration: Duration::from_millis(10),
        success: false,
    });

    obs.record_event(&ObserverEvent::ChannelMessage {
        channel: "telegram".into(),
        direction: "outbound".into(),
    });

    obs.record_event(&ObserverEvent::Error {
        component: "provider".into(),
        message: "timeout".into(),
    });
}

#[test]
fn log_observer_all_metrics_no_panic() {
    let obs = LogObserver::new();

    obs.record_metric(&ObserverMetric::RequestLatency(Duration::from_secs(2)));

    obs.record_metric(&ObserverMetric::TokensUsed(0));

    obs.record_metric(&ObserverMetric::TokensUsed(u64::MAX));

    obs.record_metric(&ObserverMetric::ActiveSessions(1));

    obs.record_metric(&ObserverMetric::QueueDepth(999));
}

#[test]
fn log_observer_records_placeholder_events_and_supports_downcast() {
    let obs = LogObserver::new();

    obs.record_event(&ObserverEvent::ToolCallStart { tool: "shell".into() });
    obs.record_event(&ObserverEvent::TurnComplete);
    obs.record_event(&ObserverEvent::LlmRequest {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        messages_count: 0,
    });

    assert!(obs.as_any().downcast_ref::<LogObserver>().is_some());
}

#[test]
fn log_observer_duration_overflow_falls_back_without_panicking() {
    let obs = LogObserver::new();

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
        success: true,
    });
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
    obs.record_metric(&ObserverMetric::RequestLatency(Duration::MAX));
}
