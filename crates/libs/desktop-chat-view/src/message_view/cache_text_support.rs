use once_cell::sync::Lazy;

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

use desktop_chat_tools::tool_names::{is_compact_tool_call_trace, is_known_tool_name};

pub use crate::presentation::truncate_chars;

pub use desktop_chat_tools::card_style::single_line_preview;

pub use desktop_chat_tools::text_layout::truncate_lines_middle;

pub use crate::message_view::text_normalize::normalize_display_text;

fn fold_fullwidth_ascii(input: &str) -> String {
    input
        .chars()
        .map(|ch| {
            if ('\u{FF01}'..='\u{FF5E}').contains(&ch) {
                char::from_u32((ch as u32).saturating_sub(0xFEE0)).unwrap_or(ch)
            } else if ch == '\u{3000}' {
                ' '
            } else {
                ch
            }
        })
        .collect::<String>()
}

fn is_tool_trace_hint_line(line: &str) -> bool {
    let folded = fold_fullwidth_ascii(line);
    let t_lower = folded.trim().to_ascii_lowercase();

    t_lower == "tool"
        || t_lower.starts_with("tool ")
        || is_known_tool_name(&t_lower)
        || is_compact_tool_call_trace(&t_lower)
}

pub fn strip_internal_tool_trace(s: &str) -> String {
    static STRIPPED_TOOL_TRACE_CACHE: Lazy<Mutex<HashMap<u64, String>>> =
        Lazy::new(|| Mutex::new(HashMap::new()));
    const STRIPPED_TOOL_TRACE_CACHE_LIMIT: usize = 512;

    if s.is_empty()
        || (!s.contains("Called the ")
            && !s.contains("tool\n")
            && !s.contains("tool ")
            && !s.contains("<path>")
            && !s.contains("<content>")
            && !s.contains("<file>")
            && !s.contains("toolread(")
            && !s.contains("toolwrite(")
            && !s.contains("tooledit(")
            && !s.contains("toolbash(")
            && !s.contains("todoread")
            && !s.contains("todowrite")
            && !s.contains("metadata")
            && !s.contains("outputPath")
            && !s.contains("missing required field")
            && !s.contains("expected schema")
            && !s.lines().any(is_tool_trace_hint_line))
    {
        return s.to_string();
    }

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut hasher);
    let cache_key = hasher.finish();

    if let Ok(cache) = STRIPPED_TOOL_TRACE_CACHE.lock()
        && let Some(cached) = cache.get(&cache_key)
    {
        return cached.clone();
    }

    fn looks_like_tool_leak_line(t_lower: &str) -> bool {
        t_lower.starts_with("tool ")
            || is_known_tool_name(t_lower)
            || is_compact_tool_call_trace(t_lower)
            || t_lower.starts_with("(\"input\"")
            || t_lower.starts_with("(\"output\"")
            || t_lower.contains("outputpath")
            || t_lower.contains("tool_calls")
            || t_lower.contains("missing required field")
            || t_lower.contains("invalid arguments")
            || t_lower.contains("expected schema")
            || t_lower.contains("status\":\"completed")
            || t_lower.contains("title\":\"todoread")
            || t_lower.contains("metadata")
            || t_lower.contains("truncated")
    }

    let mut out = String::with_capacity(s.len());
    let mut in_content_dump = false;
    let mut in_file_dump = false;
    let mut in_tool_leak_dump = false;
    let mut in_tool_input_dump = false;

    for line in s.lines() {
        let folded = fold_fullwidth_ascii(line);
        let t = folded.trim();
        let t_lower = t.to_ascii_lowercase();

        if in_tool_input_dump {
            if t.is_empty() {
                in_tool_input_dump = false;
            }
            continue;
        }

        if in_tool_leak_dump {
            if t.is_empty() {
                in_tool_leak_dump = false;
                continue;
            }
            if looks_like_tool_leak_line(&t_lower) {
                continue;
            }
            in_tool_leak_dump = false;
        }

        if in_content_dump || in_file_dump {
            if t_lower.contains("</content>") {
                in_content_dump = false;
            }
            if t_lower.contains("</file>") {
                in_file_dump = false;
            }
            continue;
        }

        if t_lower.contains("called the ")
            && (t_lower.contains(" tool with the following input:")
                || t_lower.ends_with(" tool")
                || t_lower.contains(" tool "))
        {
            in_tool_input_dump = t_lower.contains(" tool with the following input:");
            in_tool_leak_dump = !in_tool_input_dump;
            continue;
        }

        if t_lower == "tool" || looks_like_tool_leak_line(&t_lower) {
            in_tool_leak_dump = true;
            continue;
        }

        if t_lower.contains("<content>") {
            in_content_dump = true;
            continue;
        }
        if t_lower.contains("<file>") {
            in_file_dump = true;
            continue;
        }

        if matches!(
            t_lower.as_str(),
            "<path>"
                | "</path>"
                | "<type>"
                | "</type>"
                | "<content>"
                | "</content>"
                | "<file>"
                | "</file>"
                | "<file_link>"
                | "</file_link>"
        ) || t_lower.contains("<path>")
            || t_lower.contains("<type>")
            || t_lower.contains("<file_link>")
            || t_lower.starts_with("(output capped at")
            || t_lower.starts_with("(end of file")
            || t_lower.starts_with("(showing lines")
            || is_compact_tool_call_trace(&t_lower)
            || t_lower.contains("toolread(")
            || t_lower.contains("toolwrite(")
            || t_lower.contains("tooledit(")
            || t_lower.contains("toolbash(")
            || t_lower.contains("tooltodowrite")
            || t_lower.contains("tooltodoread")
        {
            continue;
        }

        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }

    if let Ok(mut cache) = STRIPPED_TOOL_TRACE_CACHE.lock() {
        if cache.len() >= STRIPPED_TOOL_TRACE_CACHE_LIMIT
            && let Some(oldest_key) = cache.keys().next().copied()
        {
            cache.remove(&oldest_key);
        }
        cache.insert(cache_key, out.clone());
    }

    out
}

pub use desktop_chat_tools::path::normalize_file_reference_to_path;
