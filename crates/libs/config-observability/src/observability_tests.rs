#[test]
fn observability_defaults_are_stable() {
    let config = super::ObservabilityConfig::default();
    assert_eq!(config.backend, "none");
    assert_eq!(config.runtime_trace_mode, "none");
    assert_eq!(config.runtime_trace_path, "state/runtime-trace.jsonl");
    assert_eq!(config.runtime_trace_max_entries, 200);
}

#[test]
fn observability_deserializes_backend_with_trace_defaults() {
    let parsed: super::ObservabilityConfig =
        serde_json::from_str(r#"{"backend":"prometheus"}"#).unwrap();
    assert_eq!(parsed.backend, "prometheus");
    assert_eq!(parsed.runtime_trace_mode, "none");
}
