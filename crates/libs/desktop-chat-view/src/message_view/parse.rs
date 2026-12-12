use std::collections::HashMap;

use serde_json::{Map, Value};


use super::ParsedChatBlock;
use desktop_chat_tools::tools::tool_parse::is_acp_tool_payload;

pub enum RenderBlock<'a> {
    Think { content: &'a str, open: bool },

    Tool { raw: &'a str },

    Text { content: &'a str },
}

#[derive(Clone, Copy)]
enum SpecialBlockKind {
    ThinkTag,
    ReasoningMarker,
    Tool,
}

pub fn hash_chat_content(raw: &str) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    raw.hash(&mut hasher);
    hasher.finish()
}

pub fn owned_blocks_from_raw(raw: &str) -> Vec<ParsedChatBlock> {
    let mut blocks = Vec::new();
    let mut acp_tools = HashMap::new();
    for block in parse_blocks(raw) {
        match block {
            RenderBlock::Think { content, open } => {
                blocks.push(ParsedChatBlock::Think { content: content.to_string(), open });
            }
            RenderBlock::Tool { raw } => {
                let index = blocks.len();
                if let Some((header, payload)) = acp_tool_block(raw)
                    && let Some(call_id) = payload.get("toolCallId").and_then(Value::as_str)
                {
                    let first_index = *acp_tools.entry(call_id.to_owned()).or_insert(index);
                    if let Some(ParsedChatBlock::Tool { raw: previous }) =
                        blocks.get_mut(first_index)
                    {
                        merge_acp_tool_block(previous, header, payload);
                        continue;
                    }
                }
                blocks.push(ParsedChatBlock::Tool { raw: raw.to_string() });
            }
            RenderBlock::Text { content } => {
                let content = strip_orphan_think_close_tags(content);
                if !content.is_empty() {
                    blocks.push(ParsedChatBlock::Text { content });
                }
            }
        }
    }
    blocks
}

fn acp_tool_block(raw: &str) -> Option<(&str, Map<String, Value>)> {
    let (header, body) = raw.split_once('\n')?;
    if !body.contains("\"toolCallId\"") {
        return None;
    }
    let value = serde_json::from_str::<Value>(body).ok()?;
    if !is_acp_tool_payload(&value) {
        return None;
    }
    let Value::Object(payload) = value else { return None };
    Some((header, payload))
}

fn merge_acp_tool_block(previous: &mut String, header: &str, mut update: Map<String, Value>) {
    let Some((previous_header, mut payload)) = acp_tool_block(previous) else {
        return;
    };
    let name = header.trim().strip_prefix("tool ").unwrap_or_default();
    if update.get("title").and_then(Value::as_str) == Some(name) {
        update.remove("title");
    }
    update.retain(|key, value| match key.as_str() {
        "input" => value.as_str().is_some_and(|input| !matches!(input.trim(), "" | "{}")),
        "metadata" => value.as_object().is_some_and(|metadata| !metadata.is_empty()),
        "output" => value.as_str().is_some_and(|output| !output.is_empty()),
        "summary" | "renderHint" | "result" => !value.is_null(),
        _ => true,
    });
    payload.extend(update);
    let header = if name == "tool_call" { previous_header } else { header };
    *previous = format!("{header}\n{}\n", Value::Object(payload));
}

pub fn borrowed_blocks(
    blocks: &[ParsedChatBlock],
) -> impl Iterator<Item = RenderBlock<'_>> + '_ {
    blocks.iter().map(|block| match block {
        ParsedChatBlock::Think { content, open } => {
            RenderBlock::Think { content: content.as_str(), open: *open }
        }
        ParsedChatBlock::Tool { raw } => RenderBlock::Tool { raw: raw.as_str() },
        ParsedChatBlock::Text { content } => RenderBlock::Text { content: content.as_str() },
    })
}

fn is_think_tag_remainder(remainder: &str) -> bool {
    if remainder.is_empty() || remainder.chars().next().is_some_and(char::is_whitespace) {
        return true;
    }
    remainder.strip_prefix("ing").is_some_and(|after| {
        after.is_empty() || after.chars().next().is_some_and(char::is_whitespace)
    })
}

fn find_think_open_tag(s: &str) -> Option<(usize, usize)> {
    let mut search_from = 0usize;
    while let Some(pos_rel) = s[search_from..].find("<think") {
        let pos = search_from + pos_rel;

        if s[pos..].starts_with("</think") {
            search_from = pos + 1;
            continue;
        }

        let tag_end_rel = s[pos..].find('>')?;
        let tag_end = pos + tag_end_rel;

        let tag = &s[pos + "<think".len()..tag_end];
        if is_think_tag_remainder(tag) {
            return Some((pos, tag_end_rel + 1));
        }
        search_from = pos + 1;
    }
    None
}

fn find_think_close_tag(s: &str) -> Option<(usize, usize)> {
    let mut search_from = 0usize;
    while let Some(pos_rel) = s[search_from..].find("</think") {
        let pos = search_from + pos_rel;

        let tag_end_rel = s[pos..].find('>')?;
        let tag_end = pos + tag_end_rel;

        let tag = &s[pos + "</think".len()..tag_end];
        if is_think_tag_remainder(tag) {
            return Some((pos, tag_end_rel + 1));
        }
        search_from = pos + 1;
    }
    None
}

fn strip_orphan_think_close_tags(mut s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    while let Some((pos, tag_len)) = find_think_close_tag(s) {
        out.push_str(&s[..pos]);
        s = &s[pos + tag_len..];
    }
    out.push_str(s);
    out
}

fn find_reasoning_marker(s: &str) -> Option<(usize, usize)> {
    for (pos, _) in s.match_indices("[reasoning]") {
        if pos > 0 && !s[..pos].ends_with('\n') {
            continue;
        }

        let suffix = &s[pos + "[reasoning]".len()..];
        let marker_len = if suffix.starts_with("\r\n") {
            "[reasoning]".len() + 2
        } else if suffix.starts_with('\n') {
            "[reasoning]".len() + 1
        } else if suffix.is_empty() {
            "[reasoning]".len()
        } else {
            continue;
        };
        return Some((pos, marker_len));
    }
    None
}

fn find_tool_start(s: &str) -> Option<usize> {
    for (idx, _) in s.match_indices("tool ") {
        let boundary_ok = if idx == 0 || s[..idx].ends_with('\n') {
            true
        } else {
            let prefix = s[..idx].trim_end_matches([' ', '\t']);
            prefix.ends_with(':') || prefix.ends_with('：')
        };

        if parse_tool_block(&s[idx..], !boundary_ok).is_some() {
            return Some(idx);
        }
    }
    None
}

fn parse_tool_block(s: &str, inline: bool) -> Option<usize> {
    if !s.starts_with("tool ") {
        return None;
    }

    let line_end = s.find('\n')?;
    if inline
        && (s["tool ".len()..line_end].trim().is_empty()
            || !s[line_end + 1..].trim_start().starts_with('{'))
    {
        return None;
    }

    let mut idx = line_end + 1;
    let mut buf = String::new();

    for _ in 0..64 {
        if idx >= s.len() {
            break;
        }

        let next_end = s[idx..].find('\n').map(|offset| idx + offset).unwrap_or(s.len());
        let line = &s[idx..next_end];

        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(line);

        if let Ok(value) = serde_json::from_str::<Value>(buf.trim()) {
            let end = if next_end < s.len() { next_end + 1 } else { next_end };
            return (!inline || is_acp_tool_payload(&value)).then_some(end);
        }

        if next_end >= s.len() {
            break;
        }
        idx = next_end + 1;
    }
    None
}

fn push_tool_and_text_blocks<'a>(out: &mut Vec<RenderBlock<'a>>, mut s: &'a str) {
    loop {
        let Some(pos) = find_tool_start(s) else {
            if !s.is_empty() {
                out.push(RenderBlock::Text { content: s });
            }
            break;
        };

        if pos > 0 {
            out.push(RenderBlock::Text { content: &s[..pos] });
        }

        let rest = &s[pos..];
        let Some(consumed) = parse_tool_block(rest, false) else {
            out.push(RenderBlock::Text { content: rest });
            break;
        };

        out.push(RenderBlock::Tool { raw: &rest[..consumed] });
        s = &rest[consumed..];
    }
}

fn parse_blocks(raw: &str) -> Vec<RenderBlock<'_>> {
    let mut out: Vec<RenderBlock<'_>> = Vec::new();
    let mut rest = raw;

    loop {
        let think_pos = find_think_open_tag(rest).map(|(pos, _)| pos);
        let reasoning_pos = find_reasoning_marker(rest).map(|(pos, _)| pos);
        let tool_pos = find_tool_start(rest);

        let next_pos = [
            think_pos.map(|pos| (pos, SpecialBlockKind::ThinkTag)),
            reasoning_pos.map(|pos| (pos, SpecialBlockKind::ReasoningMarker)),
            tool_pos.map(|pos| (pos, SpecialBlockKind::Tool)),
        ]
        .into_iter()
        .flatten()
        .min_by_key(|(pos, _)| *pos);

        let Some((pos, kind)) = next_pos else {
            if !rest.is_empty() {
                out.push(RenderBlock::Text { content: rest });
            }
            break;
        };

        if pos > 0 {
            out.push(RenderBlock::Text { content: &rest[..pos] });
        }
        rest = &rest[pos..];

        match kind {
            SpecialBlockKind::Tool => {
                let Some(consumed) = parse_tool_block(rest, false) else {
                    out.push(RenderBlock::Text { content: rest });
                    break;
                };
                out.push(RenderBlock::Tool { raw: &rest[..consumed] });
                rest = &rest[consumed..];
                continue;
            }
            SpecialBlockKind::ReasoningMarker => {
                let Some((_, marker_len)) = find_reasoning_marker(rest) else {
                    out.push(RenderBlock::Text { content: rest });
                    break;
                };
                rest = &rest[marker_len..];
                if let Some(tool_start) = find_tool_start(rest) {
                    out.push(RenderBlock::Think { content: &rest[..tool_start], open: false });
                    push_tool_and_text_blocks(&mut out, &rest[tool_start..]);
                } else {
                    out.push(RenderBlock::Think { content: rest, open: false });
                }
                break;
            }
            SpecialBlockKind::ThinkTag => {}
        }

        let Some((_, open_tag_len)) = find_think_open_tag(rest) else {
            out.push(RenderBlock::Text { content: rest });
            break;
        };
        rest = &rest[open_tag_len..];

        let Some((end, close_tag_len)) = find_think_close_tag(rest) else {
            if let Some(tool_start) = find_tool_start(rest) {
                if tool_start > 0 {
                    out.push(RenderBlock::Think { content: &rest[..tool_start], open: true });
                } else {
                    out.push(RenderBlock::Think { content: "", open: true });
                }
                push_tool_and_text_blocks(&mut out, &rest[tool_start..]);
            } else {
                out.push(RenderBlock::Think { content: rest, open: true });
            }
            break;
        };

        let think_chunk = &rest[..end];
        if let Some(tool_start) = find_tool_start(think_chunk) {
            if tool_start > 0 {
                out.push(RenderBlock::Think { content: &think_chunk[..tool_start], open: false });
            } else {
                out.push(RenderBlock::Think { content: "", open: false });
            }
            push_tool_and_text_blocks(&mut out, &think_chunk[tool_start..]);
        } else {
            out.push(RenderBlock::Think { content: think_chunk, open: false });
        }

        rest = &rest[end + close_tag_len..];
    }

    out
}

pub fn assistant_speech_text(raw: &str) -> String {
    use super::markdown::{MarkdownBlockKind, parse_markdown_blocks};
    let mut prose = Vec::new();
    for block in owned_blocks_from_raw(raw) {
        let ParsedChatBlock::Text { content } = block else { continue };
        for block in parse_markdown_blocks(&content) {
            if matches!(
                block.kind,
                MarkdownBlockKind::CodeBlock(_)
                    | MarkdownBlockKind::Table(_)
                    | MarkdownBlockKind::Rule
            ) {
                continue;
            }
            let text = if block.inline.is_empty() {
                block.text
            } else {
                block
                    .inline
                    .into_iter()
                    .filter(|span| !span.style.code)
                    .map(|span| span.text)
                    .collect::<String>()
            };
            if !text.trim().is_empty() {
                prose.push(text.trim().to_owned());
            }
        }
    }
    prose.join("\n")
}
