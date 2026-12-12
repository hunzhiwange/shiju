use super::*;
use std::time::Duration;

#[test]
fn prometheus_observer_name() {
    assert_eq!(PrometheusObserver::new().name(), "prometheus");
}

#[test]
fn records_all_events_without_panic() {
    let obs = PrometheusObserver::new();

    obs.record_event(&ObserverEvent::AgentStart {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
    });

    obs.record_event(&ObserverEvent::AgentEnd {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::from_millis(500),
        tokens_used: Some(100),
        cost_usd: None,
    });

    obs.record_event(&ObserverEvent::AgentEnd {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::ZERO,
        tokens_used: None,
        cost_usd: None,
    });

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
    let obs = PrometheusObserver::new();

    obs.record_metric(&ObserverMetric::RequestLatency(Duration::from_secs(2)));

    obs.record_metric(&ObserverMetric::TokensUsed(500));

    obs.record_metric(&ObserverMetric::TokensUsed(0));

    obs.record_metric(&ObserverMetric::ActiveSessions(3));

    obs.record_metric(&ObserverMetric::QueueDepth(42));
}

#[test]
fn encode_produces_prometheus_text_format() {
    let obs = PrometheusObserver::new();

    obs.record_event(&ObserverEvent::AgentStart {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
    });
    obs.record_event(&ObserverEvent::ToolCall {
        tool: "shell".into(),
        duration: Duration::from_millis(100),
        success: true,
    });
    obs.record_event(&ObserverEvent::ChannelMessage {
        channel: "cli".into(),
        direction: "inbound".into(),
    });
    obs.record_metric(&ObserverMetric::RequestLatency(Duration::from_millis(250)));

    let output = obs.encode();
    assert!(output.contains("vibewindow_agent_starts_total"));
    assert!(output.contains("vibewindow_tool_calls_total"));
    assert!(output.contains("vibewindow_channel_messages_total"));
    assert!(output.contains("vibewindow_request_latency_seconds"));
}

#[test]
fn counters_increment_correctly() {
    let obs = PrometheusObserver::new();

    for _ in 0..3 {
        obs.record_event(&ObserverEvent::ChannelMessage {
            channel: "cli".into(),
            direction: "inbound".into(),
        });
    }

    let output = obs.encode();
    assert!(output.contains(r#"vibewindow_channel_messages_total{channel="cli",direction="inbound"} 3"#));
}

#[test]
fn tool_calls_track_success_and_failure_separately() {
    let obs = PrometheusObserver::new();

    obs.record_event(&ObserverEvent::ToolCall {
        tool: "shell".into(),
        duration: Duration::from_millis(10),
        success: true,
    });
    obs.record_event(&ObserverEvent::ToolCall {
        tool: "shell".into(),
        duration: Duration::from_millis(10),
        success: true,
    });

    obs.record_event(&ObserverEvent::ToolCall {
        tool: "shell".into(),
        duration: Duration::from_millis(10),
        success: false,
    });

    let output = obs.encode();
    assert!(output.contains(r#"vibewindow_tool_calls_total{success="true",tool="shell"} 2"#));
    assert!(output.contains(r#"vibewindow_tool_calls_total{success="false",tool="shell"} 1"#));
}

#[test]
fn errors_track_by_component() {
    let obs = PrometheusObserver::new();

    obs.record_event(&ObserverEvent::Error {
        component: "provider".into(),
        message: "timeout".into(),
    });
    obs.record_event(&ObserverEvent::Error {
        component: "provider".into(),
        message: "rate limit".into(),
    });

    obs.record_event(&ObserverEvent::Error {
        component: "channels".into(),
        message: "disconnected".into(),
    });

    let output = obs.encode();
    assert!(output.contains(r#"vibewindow_errors_total{component="provider"} 2"#));
    assert!(output.contains(r#"vibewindow_errors_total{component="channels"} 1"#));
}

#[test]
fn gauge_reflects_latest_value() {
    let obs = PrometheusObserver::new();

    obs.record_metric(&ObserverMetric::TokensUsed(100));

    obs.record_metric(&ObserverMetric::TokensUsed(200));

    let output = obs.encode();
    assert!(output.contains("vibewindow_tokens_used_last 200"));
}

#[test]
fn llm_response_tracks_request_count_and_tokens() {
    let obs = PrometheusObserver::new();

    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::from_millis(200),
        success: true,
        error_message: None,
        input_tokens: Some(100),
        output_tokens: Some(50),
        cached_tokens: Some(30),
        reasoning_tokens: Some(15),
    });

    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "openrouter".into(),
        model: "claude-sonnet".into(),
        duration: Duration::from_millis(300),
        success: true,
        error_message: None,
        input_tokens: Some(200),
        output_tokens: Some(80),
        cached_tokens: Some(40),
        reasoning_tokens: Some(20),
    });

    let output = obs.encode();
    assert!(output.contains(
        r#"vibewindow_llm_requests_total{model="claude-sonnet",provider="openrouter",success="true"} 2"#
    ));
    assert!(output.contains(
        r#"vibewindow_tokens_input_total{model="claude-sonnet",provider="openrouter"} 300"#
    ));
    assert!(output.contains(
        r#"vibewindow_tokens_output_total{model="claude-sonnet",provider="openrouter"} 130"#
    ));
}

#[test]
fn llm_response_without_tokens_increments_request_only() {
    let obs = PrometheusObserver::new();

    obs.record_event(&ObserverEvent::LlmResponse {
        provider: "ollama".into(),
        model: "llama3".into(),
        duration: Duration::from_millis(100),
        success: false,
        error_message: Some("timeout".into()),
        input_tokens: None,
        output_tokens: None,
        cached_tokens: None,
        reasoning_tokens: None,
    });

    let output = obs.encode();
    assert!(output.contains(
        r#"vibewindow_llm_requests_total{model="llama3",provider="ollama",success="false"} 1"#
    ));
    assert!(!output.contains("vibewindow_tokens_input_total{"));
    assert!(!output.contains("vibewindow_tokens_output_total{"));
}

#[test]
fn prometheus_observer_supports_runtime_downcast() {
    let obs = PrometheusObserver::new();

    assert!(obs.as_any().downcast_ref::<PrometheusObserver>().is_some());
}
