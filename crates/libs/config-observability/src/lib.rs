use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ObservabilityConfig {
    pub backend: String,

    #[serde(default)]
    pub otel_endpoint: Option<String>,

    #[serde(default)]
    pub otel_service_name: Option<String>,

    #[serde(default = "default_runtime_trace_mode")]
    pub runtime_trace_mode: String,

    #[serde(default = "default_runtime_trace_path")]
    pub runtime_trace_path: String,

    #[serde(default = "default_runtime_trace_max_entries")]
    pub runtime_trace_max_entries: usize,
}

impl Default for ObservabilityConfig {
    fn default() -> Self {
        Self {
            backend: "none".into(),
            otel_endpoint: None,
            otel_service_name: None,
            runtime_trace_mode: default_runtime_trace_mode(),
            runtime_trace_path: default_runtime_trace_path(),
            runtime_trace_max_entries: default_runtime_trace_max_entries(),
        }
    }
}

fn default_runtime_trace_mode() -> String {
    "none".to_string()
}

fn default_runtime_trace_path() -> String {
    "state/runtime-trace.jsonl".to_string()
}

fn default_runtime_trace_max_entries() -> usize {
    200
}
#[cfg(test)]
#[path = "observability_tests.rs"]
mod observability_tests;
