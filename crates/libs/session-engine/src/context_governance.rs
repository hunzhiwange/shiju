use crate::session_memory::{Role, Session};
use model_types::ModelLimit;
use serde_json::Value;
use tool_types::ToolSpec;

pub const RECENT_TOOL_RESULTS_TO_KEEP: usize = 8;
pub const STALE_TOOL_RESULT_PLACEHOLDER: &str =
    "[Earlier tool result cleared to preserve conversation context]";

const ESTIMATED_CHARS_PER_TOKEN: u64 = 4;
const ESTIMATED_IMAGE_TOKENS: u64 = 4_096;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContextCompactionResult {
    pub before_tokens: u64,
    pub after_tokens: u64,
    pub needs_internal_compaction: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContextCompactionDecision {
    pub input_tokens: u64,
    pub needs_internal_compaction: bool,
}

#[cfg(test)]
pub use crate::compaction_budget::summary_output_budget;
pub use crate::compaction_budget::{effective_input_window, should_compact};

pub fn provider_input_window(limit: &ModelLimit) -> u64 {
    if limit.context > 0 {
        effective_input_window(limit).min(limit.context.saturating_sub(limit.output))
    } else if limit.input.is_some_and(|input| input > 0) {
        effective_input_window(limit)
    } else {
        model_state::DEFAULT_MODEL_CONTEXT_LIMIT.saturating_sub(if limit.output > 0 {
            limit.output
        } else {
            model_state::DEFAULT_MODEL_OUTPUT_LIMIT
        })
    }
}

struct CountingWriter(usize);

impl std::io::Write for CountingWriter {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        Ok(buf.len())
    }

    #[inline]
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn serialized_json_bytes<T: serde::Serialize + ?Sized>(value: &T) -> Option<usize> {
    let mut writer = CountingWriter(0);
    serde_json::to_writer(&mut writer, value).ok()?;
    Some(writer.0)
}

struct MessageWithEstimatedContent<'a> {
    map: &'a serde_json::Map<String, Value>,
    content: &'a str,
}

impl serde::Serialize for MessageWithEstimatedContent<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.map.len()))?;
        for (key, value) in self.map {
            if key == "content" {
                map.serialize_entry(key, self.content)?;
            } else {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

#[derive(serde::Serialize)]
struct BorrowedToolEstimate<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    name: &'a str,
    description: &'a str,
    parameters: &'a Value,
    strict: bool,
}

fn estimate_bytes_as_tokens(bytes: usize) -> u64 {
    (bytes as u64).saturating_add(ESTIMATED_CHARS_PER_TOKEN - 1) / ESTIMATED_CHARS_PER_TOKEN
}

fn estimate_value_tokens(value: &Value) -> u64 {
    if let Value::Object(map) = value
        && let Some(content) = map.get("content").and_then(Value::as_str)
        && content.contains("[IMAGE:")
    {
        let (cleaned, image_refs) = agent_multimodal::parse_image_markers(content);
        let image_count =
            image_refs.iter().filter(|image_ref| is_data_image_uri(image_ref)).count();
        if image_count > 0 {
            let mut estimated_content = cleaned;
            for image_ref in image_refs {
                if is_data_image_uri(&image_ref) {
                    estimated_content.push_str("\n[image attachment]");
                } else {
                    estimated_content.push_str("\n[IMAGE:");
                    estimated_content.push_str(&image_ref);
                    estimated_content.push(']');
                }
            }
            let view = MessageWithEstimatedContent { map, content: &estimated_content };
            return serialized_json_bytes(&view)
                .map(estimate_bytes_as_tokens)
                .unwrap_or(u64::MAX)
                .saturating_add(ESTIMATED_IMAGE_TOKENS.saturating_mul(image_count as u64));
        }
    }

    serialized_json_bytes(value).map(estimate_bytes_as_tokens).unwrap_or(u64::MAX)
}

fn is_data_image_uri(value: &str) -> bool {
    value
        .get(.."data:image/".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:image/"))
}

// Token estimates intentionally discount image data. The local relay instead
// limits the uncompressed JSON body, including base64 added by the provider adapter.
pub(crate) fn estimated_relay_bytes(
    messages: &[Value],
    system: &[String],
    tools: &[ToolSpec],
) -> u64 {
    let overhead =
        estimate_context_tokens(&[], system, tools).saturating_mul(ESTIMATED_CHARS_PER_TOKEN);
    messages.iter().fold(overhead, |bytes, message| {
        let bytes = bytes.saturating_add(serialized_json_bytes(message).unwrap_or(0) as u64);
        let Some(text) = message["content"].as_str() else { return bytes };
        if message["role"] != "user" || !text.contains("[IMAGE:") {
            return bytes;
        }
        let (_, images) = agent_multimodal::parse_image_markers(text);
        images.iter().fold(bytes, |bytes, image| {
            // Inline data is already counted. Never fetch remote images for sizing.
            if image.starts_with("data:") || image.contains("://") {
                return bytes;
            }
            let Ok(metadata) = std::fs::metadata(image) else { return bytes };
            if !metadata.is_file() {
                return bytes;
            }
            let encoded = metadata.len().div_ceil(3).saturating_mul(4);
            bytes.saturating_add(encoded.saturating_sub(image.len() as u64))
        })
    })
}

pub(crate) fn relay_needs_compaction(bytes: u64) -> bool {
    let limit = llm_runtime::stream::RELAY_REQUEST_BODY_LIMIT as u64;
    bytes >= (limit * crate::compaction_budget::AUTO_COMPACTION_THRESHOLD_PERCENT).div_ceil(100)
}

fn estimate_context_tokens(messages: &[Value], system: &[String], tools: &[ToolSpec]) -> u64 {
    let message_tokens = messages
        .iter()
        .fold(0_u64, |total, message| total.saturating_add(estimate_value_tokens(message)));
    let system_tokens = system
        .iter()
        .fold(0_u64, |total, prompt| total.saturating_add(estimate_bytes_as_tokens(prompt.len())));
    let tool_tokens = tools.iter().fold(0_u64, |total, tool| {
        let estimate = BorrowedToolEstimate {
            kind: "function",
            name: &tool.id,
            description: &tool.description,
            parameters: &tool.input_schema,
            strict: tool.strict,
        };
        total.saturating_add(
            serialized_json_bytes(&estimate).map(estimate_bytes_as_tokens).unwrap_or(u64::MAX),
        )
    });

    message_tokens.saturating_add(system_tokens).saturating_add(tool_tokens)
}

pub fn context_usage_tokens(
    messages: &[Value],
    system: &[String],
    tools: &[ToolSpec],
    observed_input_tokens: Option<i64>,
) -> u64 {
    let estimated = estimate_context_tokens(messages, system, tools);
    observed_input_tokens
        .filter(|tokens| *tokens > 0)
        .map(|tokens| tokens as u64)
        .map_or(estimated, |observed| observed.max(estimated))
}

pub fn context_governance_decision(
    messages: &[Value],
    system: &[String],
    tools: &[ToolSpec],
    limit: &ModelLimit,
    observed_input_tokens: Option<i64>,
) -> ContextCompactionDecision {
    let input_tokens = context_usage_tokens(messages, system, tools, observed_input_tokens);
    ContextCompactionDecision {
        input_tokens,
        needs_internal_compaction: should_compact(input_tokens, limit),
    }
}

#[cfg(test)]
pub use crate::invoked_skill_context::restore_invoked_skill_context;

pub fn compact_context_for_next_request(
    messages: &mut [Value],
    system: &[String],
    tools: &[ToolSpec],
    limit: &ModelLimit,
    observed_input_tokens: Option<i64>,
) -> Result<ContextCompactionResult, String> {
    let decision =
        context_governance_decision(messages, system, tools, limit, observed_input_tokens);
    Ok(ContextCompactionResult {
        before_tokens: decision.input_tokens,
        after_tokens: decision.input_tokens,
        needs_internal_compaction: decision.needs_internal_compaction,
    })
}

pub fn trim_session_history(session: &mut Session, max_non_system_messages: usize) -> usize {
    let non_system_count = session
        .messages
        .iter()
        .filter(|message| !matches!(message.role, Role::System | Role::Developer))
        .count();
    let removed = non_system_count.saturating_sub(max_non_system_messages);
    if removed == 0 {
        return 0;
    }

    let mut remaining = removed;
    session.messages.retain(|message| {
        if matches!(message.role, Role::System | Role::Developer) {
            return true;
        }
        if remaining == 0 {
            return true;
        }
        remaining = remaining.saturating_sub(1);
        false
    });
    removed
}

pub fn clear_stale_tool_results(messages: &mut [Value], keep_recent: usize) -> usize {
    let tool_result_count = messages
        .iter()
        .filter(|message| message.get("role").and_then(Value::as_str) == Some("tool"))
        .count();
    let mut remaining_to_clear = tool_result_count.saturating_sub(keep_recent);
    let mut cleared = 0;

    for message in messages {
        if remaining_to_clear == 0 {
            break;
        }
        let Some(object) = message.as_object_mut() else {
            continue;
        };
        if object.get("role").and_then(Value::as_str) != Some("tool") {
            continue;
        }

        remaining_to_clear = remaining_to_clear.saturating_sub(1);
        let content = object.entry("content").or_insert(Value::Null);
        if content.as_str() == Some(STALE_TOOL_RESULT_PLACEHOLDER) {
            continue;
        }
        *content = Value::String(STALE_TOOL_RESULT_PLACEHOLDER.to_string());
        cleared += 1;
    }

    cleared
}

#[cfg(test)]
#[path = "context_governance_tests.rs"]
mod context_governance_tests;
