use runtime_flags as flag;
use serde_json::{Map, Value};

pub const OUTPUT_TOKEN_MAX_DEFAULT: u64 = 32_000;

fn output_token_max() -> u64 {
    flag::VIBEWINDOW_EXPERIMENTAL_OUTPUT_TOKEN_MAX.unwrap_or(OUTPUT_TOKEN_MAX_DEFAULT)
}

fn is_empty_string(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.is_empty())
}

fn remap_provider_options(opts: &Value, from: &str, to: &str) -> Value {
    let Some(obj) = opts.as_object() else {
        return opts.clone();
    };
    if !obj.contains_key(from) {
        return opts.clone();
    };
    let mut out = obj.clone();
    if let Some(v) = out.remove(from) {
        out.insert(to.to_string(), v);
    }
    Value::Object(out)
}

pub fn normalize_messages(
    mut msgs: Vec<Value>,
    model_adapter: &str,
    model_api_id: &str,
) -> Vec<Value> {
    let adapter = normalize_adapter(model_adapter);

    if adapter == "anthropic" || adapter.ends_with("/anthropic") {
        msgs = msgs
            .into_iter()
            .filter_map(|mut msg| {
                if let Some(content) = msg.get("content") {
                    if is_empty_string(content) {
                        return None;
                    }
                    if let Some(arr) = content.as_array() {
                        let filtered = arr
                            .iter()
                            .filter(|part| {
                                if part
                                    .get("type")
                                    .and_then(Value::as_str)
                                    .is_some_and(|t| t == "text" || t == "reasoning")
                                {
                                    return part
                                        .get("text")
                                        .and_then(Value::as_str)
                                        .is_some_and(|s| !s.is_empty());
                                }
                                true
                            })
                            .cloned()
                            .collect::<Vec<_>>();
                        if filtered.is_empty() {
                            return None;
                        }
                        if let Some(obj) = msg.as_object_mut() {
                            obj.insert("content".to_string(), Value::Array(filtered));
                        }
                    }
                }
                Some(msg)
            })
            .collect();
    }

    if model_api_id.contains("claude") {
        for msg in &mut msgs {
            let Some(obj) = msg.as_object_mut() else { continue };
            let role = obj.get("role").and_then(Value::as_str).unwrap_or_default();
            if role != "assistant" && role != "tool" {
                continue;
            }
            let Some(arr) = obj.get_mut("content").and_then(Value::as_array_mut) else { continue };
            for part in arr.iter_mut() {
                let Some(p) = part.as_object_mut() else { continue };
                let ty = p.get("type").and_then(Value::as_str).unwrap_or_default();
                if (ty == "tool-call" || ty == "tool-result") && p.contains_key("toolCallId")
                    && let Some(id) = p.get("toolCallId").and_then(Value::as_str) {
                        let normalized = id
                            .chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                                    c
                                } else {
                                    '_'
                                }
                            })
                            .collect::<String>();
                        p.insert("toolCallId".to_string(), Value::String(normalized));
                    }
            }
        }
    }

    msgs
}

pub fn apply_provider_options_key_remap(
    msgs: Vec<Value>,
    model_provider_id: &str,
    model_adapter: &str,
) -> Vec<Value> {
    let key = adapter_key(model_adapter);
    let Some(key) = key else {
        return msgs;
    };
    if key == model_provider_id || normalize_adapter(model_adapter) == "azure" {
        return msgs;
    }
    msgs.into_iter()
        .map(|mut msg| {
            if let Some(obj) = msg.as_object_mut() {
                if let Some(opts) = obj.get("providerOptions") {
                    let remapped = remap_provider_options(opts, model_provider_id, key);
                    obj.insert("providerOptions".to_string(), remapped);
                }
                if let Some(arr) = obj.get_mut("content").and_then(Value::as_array_mut) {
                    for part in arr.iter_mut() {
                        let Some(p) = part.as_object_mut() else { continue };
                        if let Some(opts) = p.get("providerOptions") {
                            let remapped = remap_provider_options(opts, model_provider_id, key);
                            p.insert("providerOptions".to_string(), remapped);
                        }
                    }
                }
            }
            msg
        })
        .collect()
}

pub fn max_output_tokens(model_limit_output: u64) -> u64 {
    let max = output_token_max();
    let v = model_limit_output.min(max);
    if v == 0 { max } else { v }
}

fn normalize_adapter(s: &str) -> &str {
    match s.trim() {
        "acp" | "agent-client-protocol" | "agent_client_protocol" => "openai-compatible",
        other => other,
    }
}

fn adapter_key(adapter: &str) -> Option<&'static str> {
    match normalize_adapter(adapter) {
        "github-copilot" => Some("copilot"),
        "openai"
        | "openai-compatible"
        | "azure"
        | "acp"
        | "agent-client-protocol"
        | "agent_client_protocol" => Some("openai"),
        "anthropic" | "google-vertex/anthropic" => Some("anthropic"),
        "google-vertex" | "google" => Some("google"),
        "gateway" => Some("gateway"),
        "openrouter" => Some("openrouter"),
        _ => None,
    }
}

pub fn provider_options(model_provider_id: &str, model_adapter: &str, options: Value) -> Value {
    let key = adapter_key(model_adapter).unwrap_or(model_provider_id);
    if options.as_object().is_some_and(|object| object.contains_key(key)) {
        return options;
    }
    let mut out = Map::new();
    out.insert(key.to_string(), options);
    Value::Object(out)
}

#[cfg(test)]
#[path = "transform_tests.rs"]
mod transform_tests;
