use model_types as provider;
use agent_provider::transform as provider_transform;
use serde_json::{Value, json};

use super::logging::LOGGER;
use super::types::StreamInput;

pub fn build_system_messages(input: &StreamInput) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();

    if let Some(p) = input.agent.prompt.as_ref() {
        parts.push(p.clone());
    }

    LOGGER
        .clone_logger()
        .tag("providerID", &input.model.provider_id)
        .tag("modelID", &input.model.api.id)
        .debug("build_system_messages: before provider prompt", None);

    let unified_already_rendered = input
        .system
        .iter()
        .any(|part| part.contains(crate::host::get().unified_prompt_marker));
    let provider_prompts = if unified_already_rendered {
        Vec::new()
    } else {
        let tool_ids = input.tools.keys().cloned().collect::<Vec<_>>();
        (crate::host::get().system_prompt)(&input.model, &tool_ids)
    };

    LOGGER
        .clone_logger()
        .tag("providerID", &input.model.provider_id)
        .tag("modelID", &input.model.api.id)
        .tag("count", &provider_prompts.len().to_string())
        .debug("build_system_messages: provider prompts", None);

    parts.extend(provider_prompts.into_iter().map(|s| s.to_string()));

    parts.extend(input.system.iter().filter(|&s| !s.trim().is_empty()).cloned());

    if let Some(s) = input.user.system.as_ref()
        && !s.trim().is_empty() {
            parts.push(s.clone());
        }

    let joined = parts.into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n");

    LOGGER
        .clone_logger()
        .tag("providerID", &input.model.provider_id)
        .tag("modelID", &input.model.api.id)
        .tag("joined_len", &joined.len().to_string())
        .debug("build_system_messages: final joined", None);

    if joined.is_empty() { Vec::new() } else { vec![joined] }
}

pub fn build_chat_messages(system: &[String], msgs: &[Value], model: &provider::Model) -> Value {
    let mut out: Vec<Value> = Vec::new();

    for s in system {
        out.push(json!({ "role": "system", "content": s }));
    }

    out.extend(msgs.iter().cloned());

    let out = provider_transform::normalize_messages(out, &model.api.adapter, &model.api.id);

    let mut out = provider_transform::apply_provider_options_key_remap(
        out,
        &model.provider_id,
        &model.api.adapter,
    );

    ensure_openai_tool_call_sequence(&mut out);

    let allow_reasoning_content = matches!(
        &model.capabilities.interleaved,
        provider::InterleavedCapability::Field { field } if field == "reasoning_content"
    ) || model.api.id.contains("deepseek-reasoner")
        || model.provider_id.to_ascii_lowercase().contains("deepseek");

    if !allow_reasoning_content {
        for msg in &mut out {
            if let Some(obj) = msg.as_object_mut() {
                obj.remove("reasoning_content");
            }
        }
    }

    Value::Array(out)
}

pub fn ensure_openai_tool_call_sequence(msgs: &mut Vec<Value>) {
    let mut i = 0usize;

    while i < msgs.len() {
        let (role, ids, has_content) = {
            let Some(obj) = msgs[i].as_object() else {
                i += 1;
                continue;
            };

            let role = obj.get("role").and_then(Value::as_str).unwrap_or_default().to_string();

            if role != "assistant" {
                (role, Vec::new(), true)
            } else {
                let ids = obj
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|tc| tc.get("id").and_then(Value::as_str))
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                (role, ids, obj.contains_key("content"))
            }
        };

        if role != "assistant" || ids.is_empty() {
            i += 1;
            continue;
        }

        if !has_content
            && let Some(obj) = msgs[i].as_object_mut() {
                obj.insert("content".to_string(), Value::String(" ".to_string()));
            }

        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut j = i + 1;

        while j < msgs.len() {
            let Some(next_obj) = msgs[j].as_object() else { break };
            let next_role = next_obj.get("role").and_then(Value::as_str).unwrap_or_default();

            if next_role != "tool" {
                break;
            }

            if let Some(tool_call_id) = next_obj.get("tool_call_id").and_then(Value::as_str)
                && ids.iter().any(|id| id == tool_call_id) {
                    seen.insert(tool_call_id.to_string());
                }
            j += 1;
        }

        let missing: Vec<_> = ids.iter().filter(|id| !seen.contains(*id)).collect();
        if !missing.is_empty() {
            let mut pending: std::collections::HashSet<&str> =
                missing.iter().map(|id| id.as_str()).collect();
            let mut end = j;
            while !pending.is_empty()
                && let Some(message) = msgs.get(end)
            {
                match message["role"].as_str() {
                    Some("user" | "system" | "developer") => {}
                    Some("tool")
                        if message["tool_call_id"]
                            .as_str()
                            .is_some_and(|id| pending.remove(id)) => {}
                    _ => break,
                }
                end += 1;
            }
            if pending.is_empty() {
                msgs[j..end].sort_by_key(|message| message["role"] != "tool");
                i = end;
                continue;
            }

            for (k, id) in missing.into_iter().enumerate() {
                let content = format!(
                    "<terminal_metadata>\nmissing_tool_result: true\ntool_call_id: {id}\n原因: 历史消息中存在 tool_calls 但缺少对应 tool 结果；为保持工具调用序列合法而自动补齐。\n建议: 不要重复执行同一命令；请以终端实际输出为准，或重新执行并确保工具结果被记录。\n</terminal_metadata>"
                );
                msgs.insert(
                    j + k,
                    json!({ "role": "tool", "tool_call_id": id, "content": content }),
                );
            }
        }
        i += 1;
    }
}

pub fn resolve_tools(
    tools: &std::collections::HashMap<String, tool_types::ToolSpec>,
    permission: &permission_runtime::next::Ruleset,
    user: &message_types::UserInfo,
) -> std::collections::HashMap<String, tool_types::ToolSpec> {
    let mut out = tools.clone();

    let tool_names = out.keys().cloned().collect::<Vec<_>>();

    let disabled = permission_runtime::next::disabled(&tool_names, permission);

    for name in tool_names {
        if user.tools.as_ref().and_then(|m| m.get(&name)).copied() == Some(false) {
            out.remove(&name);
            continue;
        }
        if disabled.contains(&name) {
            out.remove(&name);
        }
    }

    out
}

pub fn has_tool_calls(messages: &[Value]) -> bool {
    for msg in messages {
        if msg.get("tool_calls").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
            return true;
        }

        if msg.get("role").and_then(Value::as_str) == Some("tool")
            && msg.get("tool_call_id").and_then(Value::as_str).is_some()
        {
            return true;
        }

        let Some(content) = msg.get("content") else { continue };
        let Some(arr) = content.as_array() else { continue };

        for part in arr {
            let Some(ty) = part.get("type").and_then(Value::as_str) else { continue };
            if ty == "tool-call" || ty == "tool-result" {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "messages_chat_tests.rs"]
mod messages_chat_tests;
