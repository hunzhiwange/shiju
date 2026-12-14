use serde_json::Value;
use std::collections::HashSet;

use super::options::AcpReplayStrategy;

pub fn build_request_prompt(
    chat_messages: &Value,
    force_new_session: bool,
    replay_strategy: AcpReplayStrategy,
    replay_recent_count: usize,
) -> String {
    if force_new_session {
        build_replay_prompt(chat_messages, replay_strategy, replay_recent_count)
    } else {
        build_current_prompt(chat_messages)
    }
}

pub(super) fn employee_text(messages: &Value) -> Result<String, crate::Error> {
    let invalid = || super::acp_option_error("Employee ACP requires a non-empty text message");
    let message = messages
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .rfind(|item| item["role"] == "user" && item["_vw_source"]["kind"] != "context")
        })
        .ok_or_else(invalid)?;
    let content = &message["content"];
    let text = if let Some(text) = content.as_str() {
        text.to_owned()
    } else {
        let blocks = content.as_array().ok_or_else(invalid)?;
        let mut text = String::new();
        for block in blocks {
            if block["type"] != "text" {
                return Err(invalid());
            }
            text.push_str(block["text"].as_str().ok_or_else(invalid)?);
        }
        text
    };
    if text.trim().is_empty() || !agent_multimodal::parse_image_markers(&text).1.is_empty() {
        return Err(invalid());
    }
    Ok(text)
}

fn build_current_prompt(chat_messages: &Value) -> String {
    let Some(items) = chat_messages.as_array() else {
        return extract_prompt(chat_messages);
    };

    let mut protocol_messages = Vec::new();
    let mut seen_protocol_messages = HashSet::new();
    let mut latest_user = String::new();
    for item in items {
        let role = item.get("role").and_then(Value::as_str).unwrap_or_default();
        let content = content_to_text(&item.get("content").cloned().unwrap_or(Value::Null));
        if content.is_empty() {
            continue;
        }
        if role == "system" || is_protocol_meta_message(role, &content) {
            if seen_protocol_messages.insert(content.clone()) {
                protocol_messages.push(content);
            }
        } else if role == "user" {
            latest_user = content;
        }
    }

    if protocol_messages.is_empty() {
        return latest_user;
    }
    if latest_user.is_empty() {
        return extract_prompt(chat_messages);
    }

    format!(
        "<protocol_context>\n{}\n</protocol_context>\n\n<current_user_request>\n{}\n</current_user_request>",
        protocol_messages.join("\n\n"),
        latest_user
    )
}

fn extract_prompt(chat_messages: &Value) -> String {
    let Some(items) = chat_messages.as_array() else {
        return String::new();
    };
    for item in items.iter().rev() {
        let role = item.get("role").and_then(Value::as_str).unwrap_or_default();
        if role != "user" {
            continue;
        }
        let content = item.get("content").cloned().unwrap_or(Value::Null);
        if let Some(text) = content.as_str() {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Some(blocks) = content.as_array() {
            let mut out = String::new();
            for block in blocks {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    out.push_str(text);
                }
            }
            let trimmed = out.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn content_to_text(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.trim().to_string();
    }
    let Some(blocks) = content.as_array() else {
        return String::new();
    };
    let mut out = String::new();
    for block in blocks {
        if let Some(text) = block.get("text").and_then(Value::as_str) {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(text.trim());
        }
    }
    out.trim().to_string()
}

fn is_protocol_meta_message(role: &str, content: &str) -> bool {
    (role == "user" || role == "system")
        && content.starts_with("<system-reminder>")
        && content.ends_with("</system-reminder>")
}

fn preview_line(text: &str, max_chars: usize) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = compact.chars().take(max_chars).collect::<String>();
    if compact.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

fn render_bullets(lines: &[String]) -> String {
    lines.iter().map(|line| format!("- {line}")).collect::<Vec<_>>().join("\n")
}

fn render_turn_digest(messages: &[(String, String)], limit: usize) -> String {
    messages
        .iter()
        .rev()
        .take(limit)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .enumerate()
        .map(|(idx, (role, content))| {
            format!("Turn {} | {} | {}", idx + 1, role, preview_line(&content, 220))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn parse_replay_strategy(options: &Value) -> AcpReplayStrategy {
    match options
        .get("acp_history_strategy")
        .and_then(Value::as_str)
        .unwrap_or("discard")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "discard" => AcpReplayStrategy::Discard,
        "full" => AcpReplayStrategy::Full,
        "recent" => AcpReplayStrategy::Recent,
        "summary" => AcpReplayStrategy::Summary,
        _ => AcpReplayStrategy::Discard,
    }
}

pub fn parse_recent_count(options: &Value) -> usize {
    options
        .get("acp_history_recent_count")
        .and_then(Value::as_u64)
        .map(|value| value.clamp(1, 20) as usize)
        .unwrap_or(3)
}

pub fn build_replay_prompt(
    chat_messages: &Value,
    strategy: AcpReplayStrategy,
    recent_count: usize,
) -> String {
    let Some(items) = chat_messages.as_array() else {
        return extract_prompt(chat_messages);
    };

    let mut system_messages = Vec::new();
    let mut protocol_messages = Vec::new();
    let mut seen_protocol_messages = HashSet::new();
    let mut non_system_messages = Vec::<(String, String)>::new();
    for item in items {
        let role = item.get("role").and_then(Value::as_str).unwrap_or_default();
        let mut content = content_to_text(&item.get("content").cloned().unwrap_or(Value::Null));
        if strategy == AcpReplayStrategy::Full {
            if role == "assistant"
                && let Some(calls) = item.get("tool_calls").and_then(Value::as_array)
                && !calls.is_empty()
            {
                if !content.is_empty() {
                    content.push('\n');
                }
                content.push_str(&format!(
                    "Historical tool calls (already executed): {}",
                    Value::Array(calls.clone())
                ));
            }
            if role == "tool"
                && let Some(id) = item.get("tool_call_id").and_then(Value::as_str)
            {
                content = format!(
                    "Historical tool result for {}:\n{content}",
                    serde_json::to_string(id).expect("serializable tool call ID")
                );
            }
        }
        if content.is_empty() {
            continue;
        }
        if is_protocol_meta_message(role, &content) {
            if seen_protocol_messages.insert(content.clone()) {
                protocol_messages.push(content);
            }
            continue;
        }
        if role == "system" {
            if !system_messages.contains(&content) {
                system_messages.push(content);
            }
        } else {
            non_system_messages.push((role.to_string(), content));
        }
    }

    let Some(current_index) = non_system_messages.iter().rposition(|(role, _)| role == "user")
    else {
        return extract_prompt(chat_messages);
    };
    let latest_user = &non_system_messages[current_index].1;
    let older_messages = non_system_messages[..current_index].to_vec();

    let mut sections = Vec::new();
    sections.push(
        "You are continuing a local conversation in a newly created ACP session. Use the reconstructed context below and continue naturally."
            .to_string(),
    );

    if !system_messages.is_empty() {
        sections.push(format!("<system>\n{}\n</system>", system_messages.join("\n\n")));
    }
    if !protocol_messages.is_empty() {
        sections.push(format!(
            "<protocol_context>\n{}\n</protocol_context>",
            protocol_messages.join("\n\n")
        ));
    }

    match strategy {
        AcpReplayStrategy::Discard => {}
        AcpReplayStrategy::Full => {
            if !older_messages.is_empty() {
                let transcript = older_messages
                    .iter()
                    .map(|(role, content)| format!("[{role}]\n{content}"))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                sections
                    .push(format!("<conversation_history>\n{transcript}\n</conversation_history>"));
            }
        }
        AcpReplayStrategy::Recent => {
            let recent = older_messages
                .iter()
                .rev()
                .take(recent_count)
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|(role, content)| format!("[{role}]\n{content}"))
                .collect::<Vec<_>>()
                .join("\n\n");
            if !recent.is_empty() {
                sections.push(format!("<recent_messages>\n{recent}\n</recent_messages>"));
            }
        }
        AcpReplayStrategy::Summary => {
            if !older_messages.is_empty() {
                let system_constraints = system_messages
                    .iter()
                    .take(4)
                    .map(|text| preview_line(text, 180))
                    .collect::<Vec<_>>();
                let recent_user_goals = older_messages
                    .iter()
                    .filter(|(role, _)| role == "user")
                    .rev()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|(_, content)| preview_line(&content, 180))
                    .collect::<Vec<_>>();
                let assistant_progress = older_messages
                    .iter()
                    .filter(|(role, _)| role == "assistant")
                    .rev()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|(_, content)| preview_line(&content, 180))
                    .collect::<Vec<_>>();
                let digest = render_turn_digest(&older_messages, 8);

                let mut summary_sections = Vec::new();
                summary_sections.push("Session Snapshot v2".to_string());
                summary_sections
                    .push(format!("Messages in local history: {}", non_system_messages.len()));
                if !system_constraints.is_empty() {
                    summary_sections.push(format!(
                        "<system_constraints>\n{}\n</system_constraints>",
                        render_bullets(&system_constraints)
                    ));
                }
                if !recent_user_goals.is_empty() {
                    summary_sections.push(format!(
                        "<recent_user_goals>\n{}\n</recent_user_goals>",
                        render_bullets(&recent_user_goals)
                    ));
                }
                if !assistant_progress.is_empty() {
                    summary_sections.push(format!(
                        "<assistant_progress>\n{}\n</assistant_progress>",
                        render_bullets(&assistant_progress)
                    ));
                }
                if !digest.is_empty() {
                    summary_sections.push(format!("<turn_digest>\n{digest}\n</turn_digest>"));
                }
                let summary = summary_sections.join("\n\n");
                if !summary.trim().is_empty() {
                    sections.push(format!(
                        "<conversation_summary>\n{summary}\n</conversation_summary>"
                    ));
                }
                let recent = older_messages
                    .iter()
                    .rev()
                    .take(recent_count.max(2))
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|(role, content)| format!("[{role}]\n{content}"))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !recent.is_empty() {
                    sections.push(format!("<recent_messages>\n{recent}\n</recent_messages>"));
                }
            }
        }
    }

    sections.push(format!("<current_user_request>\n{latest_user}\n</current_user_request>"));
    sections.join("\n\n")
}
#[cfg(test)]
#[path = "replay_tests.rs"]
mod replay_tests;
