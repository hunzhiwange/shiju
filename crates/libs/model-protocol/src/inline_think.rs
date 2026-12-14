use axum::http::StatusCode;
use serde_json::Value;

pub fn normalize(
    splitter: &mut InlineThinkSplitter,
    chunk: &mut Value,
) -> Result<(), StatusCode> {
    let choices = chunk["choices"].as_array_mut().ok_or(StatusCode::BAD_GATEWAY)?;
    if choices.len() > 1 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    for choice in choices {
        if choice["index"] != 0 {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let boundary = !choice["finish_reason"].is_null();
        let delta = choice["delta"].as_object_mut().ok_or(StatusCode::BAD_GATEWAY)?;
        let content = match delta.get("content") {
            Some(Value::String(text)) => text.as_str(),
            None | Some(Value::Null) => "",
            _ => return Err(StatusCode::BAD_GATEWAY),
        };
        let (thought, text) = splitter.push(content);
        let mut thought = thought.unwrap_or_default();
        let mut text = text.unwrap_or_default();
        if boundary || delta.get("tool_calls").is_some_and(|v| !v.is_null()) {
            let (tail_thought, tail_text) = splitter.flush();
            thought.push_str(&tail_thought.unwrap_or_default());
            text.push_str(&tail_text.unwrap_or_default());
        }
        if !thought.is_empty() {
            let existing = match delta.get("reasoning_content") {
                Some(Value::String(value)) => value.as_str(),
                None | Some(Value::Null) => "",
                _ => return Err(StatusCode::BAD_GATEWAY),
            };
            delta.insert("reasoning_content".into(), format!("{existing}{thought}").into());
        }
        if delta.contains_key("content") || !text.is_empty() {
            delta.insert("content".into(), text.into());
        }
    }
    Ok(())
}

const INLINE_THINK_TAG_PAIRS: [(&str, &str); 2] =
    [("<think>", "</think>"), ("<thinking>", "</thinking>")];

const THINK_SEPARATORS: [char; 2] = ['\r', '\n'];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum InlineThinkMode {
    #[default]
    Detecting,
    Reasoning,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThinkPrefixDecision {
    NeedMore,
    Reasoning,
    Text,
}

fn leading_think_prefix_decision(buffer: &str) -> ThinkPrefixDecision {
    let trimmed = buffer.trim_start();
    if trimmed.is_empty() {
        return ThinkPrefixDecision::NeedMore;
    }

    if INLINE_THINK_TAG_PAIRS.iter().any(|(open_tag, _)| trimmed.starts_with(open_tag)) {
        return ThinkPrefixDecision::Reasoning;
    }

    if INLINE_THINK_TAG_PAIRS.iter().any(|(open_tag, _)| open_tag.starts_with(trimmed)) {
        return ThinkPrefixDecision::NeedMore;
    }

    ThinkPrefixDecision::Text
}

fn strip_leading_think_open_tag(text: &str) -> Option<&str> {
    let after_ws = text.trim_start();
    INLINE_THINK_TAG_PAIRS.iter().find_map(|(open_tag, _)| after_ws.strip_prefix(open_tag))
}

fn find_think_close_tag(text: &str) -> Option<(usize, &'static str)> {
    INLINE_THINK_TAG_PAIRS
        .iter()
        .filter_map(|(_, close_tag)| text.find(close_tag).map(|index| (index, *close_tag)))
        .min_by_key(|(index, _)| *index)
}

fn reasoning_holdback_len(buffer: &str) -> usize {
    let partial_close_tag = INLINE_THINK_TAG_PAIRS
        .iter()
        .filter_map(|(_, close_tag)| {
            (1..close_tag.len()).rev().find(|len| buffer.ends_with(&close_tag[..*len]))
        })
        .max()
        .unwrap_or(0);
    let body = &buffer[..buffer.len() - partial_close_tag];
    buffer.len() - body.trim_end_matches(THINK_SEPARATORS).len()
}

fn non_empty(text: &str) -> Option<String> {
    if text.is_empty() { None } else { Some(text.to_string()) }
}

#[derive(Debug, Default)]
pub struct InlineThinkSplitter {
    mode: InlineThinkMode,
    buffer: String,
    strip_separator: bool,
}

impl InlineThinkSplitter {
    pub fn push(&mut self, delta: &str) -> (Option<String>, Option<String>) {
        match self.mode {
            InlineThinkMode::Text => (None, self.push_text(delta)),
            InlineThinkMode::Detecting => {
                self.buffer.push_str(delta);
                match leading_think_prefix_decision(&self.buffer) {
                    ThinkPrefixDecision::NeedMore => (None, None),
                    ThinkPrefixDecision::Reasoning => {
                        self.mode = InlineThinkMode::Reasoning;
                        self.strip_separator = true;
                        let rest = strip_leading_think_open_tag(&self.buffer)
                            .unwrap_or_default()
                            .to_string();
                        self.buffer = rest;
                        self.drain_reasoning()
                    }
                    ThinkPrefixDecision::Text => {
                        self.mode = InlineThinkMode::Text;
                        let text = std::mem::take(&mut self.buffer);
                        (None, non_empty(&text))
                    }
                }
            }
            InlineThinkMode::Reasoning => {
                self.buffer.push_str(delta);
                self.drain_reasoning()
            }
        }
    }

    fn push_text(&mut self, delta: &str) -> Option<String> {
        if !self.strip_separator {
            return non_empty(delta);
        }
        let rest = delta.trim_start_matches(THINK_SEPARATORS);
        if rest.is_empty() {
            return None;
        }
        self.strip_separator = false;
        Some(rest.to_string())
    }

    fn drain_reasoning(&mut self) -> (Option<String>, Option<String>) {
        if self.strip_separator {
            let separators =
                self.buffer.len() - self.buffer.trim_start_matches(THINK_SEPARATORS).len();
            self.buffer.drain(..separators);
            if self.buffer.is_empty() {
                return (None, None);
            }
            self.strip_separator = false;
        }

        if let Some((close_start, close_tag)) = find_think_close_tag(&self.buffer) {
            let buffered = std::mem::take(&mut self.buffer);
            self.mode = InlineThinkMode::Text;
            self.strip_separator = true;
            let thinking = non_empty(buffered[..close_start].trim_end_matches(THINK_SEPARATORS));
            let text = self.push_text(&buffered[close_start + close_tag.len()..]);
            (thinking, text)
        } else {
            let holdback = reasoning_holdback_len(&self.buffer);
            let split_at = self.buffer.len() - holdback;
            let thinking: String = self.buffer.drain(..split_at).collect();
            (non_empty(&thinking), None)
        }
    }

    pub fn flush(&mut self) -> (Option<String>, Option<String>) {
        let buffered = std::mem::take(&mut self.buffer);
        let was_reasoning = self.mode == InlineThinkMode::Reasoning;
        self.mode = InlineThinkMode::Text;
        self.strip_separator = false;
        if was_reasoning {
            (non_empty(&buffered), None)
        } else {
            (None, non_empty(&buffered))
        }
    }

    pub fn has_pending_content(&self) -> bool {
        !self.buffer.is_empty()
    }
}
