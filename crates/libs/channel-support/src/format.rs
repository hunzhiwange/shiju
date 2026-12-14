use model_types::ChatMessage;
use std::collections::HashSet;

pub fn strip_tool_call_tags(message: &str) -> String {
    const TOOL_CALL_SENTINEL: &str = "ฦ";
    const TOOL_CALL_TAGS: [(&str, &str); 8] = [
        ("<function_calls>", "</function_calls>"),
        ("<function_call>", "</function_call>"),
        ("<tool_call>", "</tool_call>"),
        ("<toolcall>", "</toolcall>"),
        ("<tool-call>", "</tool-call>"),
        ("<tool>", "</tool>"),
        ("<invoke>", "</invoke>"),
        (TOOL_CALL_SENTINEL, TOOL_CALL_SENTINEL),
    ];

    fn find_first_tag<'a>(
        haystack: &str,
        tags: &'a [(&'a str, &'a str)],
    ) -> Option<(usize, &'a str, &'a str)> {
        tags.iter()
            .filter_map(|(open_tag, close_tag)| {
                haystack.find(open_tag).map(|idx| (idx, *open_tag, *close_tag))
            })
            .min_by_key(|(idx, _, _)| *idx)
    }

    fn trim_block_open_boundary(input: &str) -> String {
        input
            .rfind('\n')
            .and_then(|idx| input[idx + 1..].chars().all(char::is_whitespace).then_some(idx + 1))
            .map_or_else(|| input.to_string(), |idx| input[..idx].to_string())
    }

    fn trim_block_close_boundary(input: &str) -> &str {
        let Some(after_newline) = input.strip_prefix('\n') else {
            return input;
        };
        let trimmed = after_newline.trim_start_matches([' ', '\t']);
        if trimmed.is_empty() { input } else { trimmed }
    }

    fn extract_first_json_end(input: &str) -> Option<usize> {
        let trimmed = input.trim_start();
        let trim_offset = input.len().saturating_sub(trimmed.len());

        for (byte_idx, ch) in trimmed.char_indices() {
            if ch != '{' && ch != '[' {
                continue;
            }

            let slice = &trimmed[byte_idx..];
            let mut stream =
                serde_json::Deserializer::from_str(slice).into_iter::<serde_json::Value>();
            if let Some(Ok(_value)) = stream.next() {
                let consumed = stream.byte_offset();
                return Some(trim_offset + byte_idx + consumed);
            }
        }

        None
    }

    fn strip_leading_close_tags(mut input: &str) -> &str {
        loop {
            let trimmed = input.trim_start();
            if !trimmed.starts_with("</") {
                return trimmed;
            }

            let Some(close_end) = trimmed.find('>') else {
                return "";
            };
            input = &trimmed[close_end + 1..];
        }
    }

    let mut kept_segments = Vec::new();
    let mut remaining = message;

    while let Some((start, open_tag, close_tag)) = find_first_tag(remaining, &TOOL_CALL_TAGS) {
        let before = &remaining[..start];
        if !before.is_empty() {
            kept_segments.push(trim_block_open_boundary(before));
        }

        let after_open = &remaining[start + open_tag.len()..];

        if let Some(close_idx) = after_open.find(close_tag) {
            remaining = trim_block_close_boundary(&after_open[close_idx + close_tag.len()..]);
            continue;
        }

        if let Some(consumed_end) = extract_first_json_end(after_open) {
            remaining =
                trim_block_close_boundary(strip_leading_close_tags(&after_open[consumed_end..]));
            continue;
        }

        kept_segments.push(remaining[start..].to_string());
        remaining = "";
        break;
    }

    if !remaining.is_empty() {
        kept_segments.push(remaining.to_string());
    }

    let mut result = kept_segments.concat();

    while result.contains("\n\n\n") {
        result = result.replace("\n\n\n", "\n\n");
    }

    result.trim().to_string()
}

pub fn channel_delivery_instructions(channel_name: &str) -> Option<&'static str> {
    match channel_name {
        "feishu" => Some(
            "When responding on Feishu:\n\
             - Use Markdown for structured, readable replies.\n\
             - Use headings, bullet or numbered lists, links, and emphasis where helpful.\n\
             - Use fenced code blocks for multiline code and backticks for inline code.\n\
             - Use Markdown tables only when rows and columns materially improve clarity.\n\
             - Be concise and direct, and do not emit raw HTML.\n\
             - Use tool results silently: answer the latest user message directly, and do not narrate delayed/internal tool execution bookkeeping.",
        ),
        "dingtalk" => Some(
            "When responding on DingTalk:\n\
             - Use basic Markdown: **bold**, *italic*, headings, simple lists, and > quotes.\n\
             - Use [label](https://example.com) or bare URLs for links.\n\
             - No Markdown tables or task checkboxes; use ordinary lists, and no raw HTML.\n\
             - Put a blank line before the first numbered-list item.\n\
             - Fenced code blocks are supported; keep the opening and closing fences unindented.\n\
             - Use tool results silently: never include internal reasoning, tool calls, or execution transcripts.\n\
             - Be concise and answer the user directly.",
        ),
        "wecom" => Some(
            "When responding on WeCom:\n\
             - Use Markdown: **bold**, headings, lists, links, fenced code blocks, and > quotes.\n\
             - Markdown tables are supported and will be aligned for the client.\n\
             - Avoid task checkboxes and client-specific extensions; use no raw HTML.\n\
             - Use tool results silently: never include internal reasoning, tool calls, or execution transcripts.\n\
             - Be concise and answer the user directly.",
        ),
        "qq" => Some(
            "When responding on QQ:\n\
             - Use Markdown for structured, readable replies.\n\
             - Use headings, lists, links, emphasis, inline code, and fenced code blocks where helpful.\n\
             - Use no raw HTML or unsupported client-specific extensions.\n\
             - Use tool results silently: never include internal reasoning, tool calls, or execution transcripts.\n\
             - Be concise and answer the user directly.",
        ),
        "email" => Some(
            "When responding on this plain-text channel:\n\
             - Use plain text with short paragraphs, line breaks, and simple numbered or dash lists.\n\
             - No Markdown formatting (headings, emphasis, backticks, code fences, or link markup), no HTML, and no tables.\n\
             - Use bare URLs for links and plain indented text for code.\n\
             - Use tool results silently: never include internal reasoning, tool calls, or execution transcripts.\n\
             - Be concise and answer the user directly.",
        ),
        _ => None,
    }
}

pub fn should_expose_internal_tool_details(user_message: &str) -> bool {
    let trimmed = user_message.trim();
    if trimmed.is_empty() {
        return false;
    }

    let lower = trimmed.to_ascii_lowercase();
    let mentions_internal_details_en = lower.contains("command")
        || lower.contains("tool call")
        || lower.contains("function call")
        || lower.contains("execution trace")
        || lower.contains("internal step");
    let mentions_internal_details_cjk = trimmed.contains("命令")
        || trimmed.contains("工具调用")
        || trimmed.contains("函数调用")
        || trimmed.contains("执行过程");

    const ENGLISH_NEGATIVE_HINTS: [&str; 18] = [
        "don't show command",
        "don't show commands",
        "do not show command",
        "do not show commands",
        "don't output command",
        "do not output command",
        "without command",
        "without commands",
        "no command output",
        "hide command",
        "hide commands",
        "omit command",
        "omit commands",
        "skip command",
        "skip commands",
        "don't show tool call",
        "do not show tool call",
        "do not show function call",
    ];
    if mentions_internal_details_en
        && ENGLISH_NEGATIVE_HINTS.iter().any(|hint| lower.contains(hint))
    {
        return false;
    }

    const CJK_NEGATIVE_HINTS: [&str; 22] = [
        "不要输出命令",
        "不要显示命令",
        "不要展示命令",
        "不要带上命令",
        "不要附上命令",
        "别输出命令",
        "别显示命令",
        "别展示命令",
        "不要输出工具调用",
        "不要显示工具调用",
        "不要展示工具调用",
        "别输出工具调用",
        "别显示工具调用",
        "不要输出函数调用",
        "不要显示函数调用",
        "不要展示函数调用",
        "别输出函数调用",
        "别显示函数调用",
        "不要执行过程",
        "不要过程",
        "不要内部步骤",
        "别把命令",
    ];
    if mentions_internal_details_cjk && CJK_NEGATIVE_HINTS.iter().any(|hint| trimmed.contains(hint))
    {
        return false;
    }

    const ENGLISH_HINTS: [&str; 20] = [
        "show command",
        "show commands",
        "output command",
        "output commands",
        "print command",
        "print commands",
        "include command",
        "include commands",
        "with command",
        "with commands",
        "show tool call",
        "show tool calls",
        "show function call",
        "show function calls",
        "reveal tool call",
        "reveal function call",
        "tool call json",
        "function call json",
        "execution trace",
        "internal steps",
    ];
    if ENGLISH_HINTS.iter().any(|hint| lower.contains(hint)) {
        return true;
    }

    const ENGLISH_VERBS: [&str; 7] =
        ["show", "output", "print", "include", "reveal", "display", "share"];
    if mentions_internal_details_en && ENGLISH_VERBS.iter().any(|verb| lower.contains(verb)) {
        return true;
    }

    const CJK_HINTS: [&str; 14] = [
        "输出命令",
        "显示命令",
        "展示命令",
        "命令发给我",
        "带上命令",
        "输出工具调用",
        "显示工具调用",
        "展示工具调用",
        "输出函数调用",
        "显示函数调用",
        "展示函数调用",
        "函数指令",
        "工具指令",
        "执行过程",
    ];
    if CJK_HINTS.iter().any(|hint| trimmed.contains(hint)) {
        return true;
    }

    const CJK_VERBS: [&str; 9] =
        ["输出", "显示", "展示", "发我", "给我", "带上", "附上", "贴出", "列出"];
    mentions_internal_details_cjk && CJK_VERBS.iter().any(|verb| trimmed.contains(verb))
}

pub fn extract_tool_context_summary(history: &[ChatMessage], start_index: usize) -> String {
    fn push_unique_tool_name(tool_names: &mut Vec<String>, name: &str) {
        let candidate = name.trim();
        if candidate.is_empty() {
            return;
        }
        if !tool_names.iter().any(|existing| existing == candidate) {
            tool_names.push(candidate.to_string());
        }
    }

    fn collect_tool_names_from_tool_call_tags(content: &str, tool_names: &mut Vec<String>) {
        const TAG_PAIRS: [(&str, &str); 4] = [
            ("<tool_call>", "</tool_call>"),
            ("<toolcall>", "</toolcall>"),
            ("<tool-call>", "</tool-call>"),
            ("<invoke>", "</invoke>"),
        ];

        for (open_tag, close_tag) in TAG_PAIRS {
            for segment in content.split(open_tag) {
                if let Some(json_end) = segment.find(close_tag) {
                    let json_str = segment[..json_end].trim();
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str)
                        && let Some(name) = val.get("name").and_then(|n| n.as_str()) {
                            push_unique_tool_name(tool_names, name);
                        }
                }
            }
        }
    }

    fn collect_tool_names_from_native_json(content: &str, tool_names: &mut Vec<String>) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(content)
            && let Some(calls) = val.get("tool_calls").and_then(|c| c.as_array()) {
                for call in calls {
                    let name = call
                        .get("function")
                        .and_then(|f| f.get("name"))
                        .and_then(|n| n.as_str())
                        .or_else(|| call.get("name").and_then(|n| n.as_str()));
                    if let Some(name) = name {
                        push_unique_tool_name(tool_names, name);
                    }
                }
            }
    }

    fn collect_tool_names_from_tool_results(content: &str, tool_names: &mut Vec<String>) {
        let marker = "<tool_result name=\"";
        let mut remaining = content;
        while let Some(start) = remaining.find(marker) {
            let name_start = start + marker.len();
            let after_name_start = &remaining[name_start..];
            if let Some(name_end) = after_name_start.find('"') {
                let name = &after_name_start[..name_end];
                push_unique_tool_name(tool_names, name);
                remaining = &after_name_start[name_end + 1..];
            } else {
                break;
            }
        }
    }

    let mut tool_names: Vec<String> = Vec::new();

    for msg in history.iter().skip(start_index) {
        match msg.role.as_str() {
            "assistant" => {
                collect_tool_names_from_tool_call_tags(&msg.content, &mut tool_names);
                collect_tool_names_from_native_json(&msg.content, &mut tool_names);
            }
            "user" => {
                collect_tool_names_from_tool_results(&msg.content, &mut tool_names);
            }
            _ => {}
        }
    }

    if tool_names.is_empty() {
        return String::new();
    }

    format!("[Used tools: {}]", tool_names.join(", "))
}

pub fn is_tool_call_payload(
    value: &serde_json::Value,
    known_tool_names: &HashSet<String>,
) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };

    let (name, has_args) =
        if let Some(function) = object.get("function").and_then(|f| f.as_object()) {
            (
                function
                    .get("name")
                    .and_then(|v| v.as_str())
                    .or_else(|| object.get("name").and_then(|v| v.as_str())),
                function.contains_key("arguments")
                    || function.contains_key("parameters")
                    || object.contains_key("arguments")
                    || object.contains_key("parameters"),
            )
        } else {
            (
                object.get("name").and_then(|v| v.as_str()),
                object.contains_key("arguments") || object.contains_key("parameters"),
            )
        };

    let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
        return false;
    };

    has_args && known_tool_names.contains(&name.to_ascii_lowercase())
}

pub fn is_tool_result_payload(
    object: &serde_json::Map<String, serde_json::Value>,
    saw_tool_call_payload: bool,
) -> bool {
    if !saw_tool_call_payload || !object.contains_key("result") {
        return false;
    }

    object
        .keys()
        .all(|key| matches!(key.as_str(), "result" | "id" | "tool_call_id" | "name" | "tool"))
}

pub fn sanitize_tool_json_value(
    value: &serde_json::Value,
    known_tool_names: &HashSet<String>,
    saw_tool_call_payload: bool,
) -> Option<(String, bool)> {
    if is_tool_call_payload(value, known_tool_names) {
        return Some((String::new(), true));
    }

    if let Some(array) = value.as_array() {
        if !array.is_empty()
            && array.iter().all(|item| is_tool_call_payload(item, known_tool_names))
        {
            return Some((String::new(), true));
        }
        return None;
    }

    let object = value.as_object()?;

    if let Some(tool_calls) = object.get("tool_calls").and_then(|value| value.as_array())
        && !tool_calls.is_empty()
            && tool_calls.iter().all(|call| is_tool_call_payload(call, known_tool_names))
        {
            let content = object
                .get("content")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            return Some((content, true));
        }

    if is_tool_result_payload(object, saw_tool_call_payload) {
        return Some((String::new(), false));
    }

    None
}

pub fn is_line_isolated_json_segment(message: &str, start: usize, end: usize) -> bool {
    let line_start = message[..start].rfind('\n').map_or(0, |idx| idx + 1);
    let line_end = message[end..].find('\n').map_or(message.len(), |idx| end + idx);

    message[line_start..start].trim().is_empty() && message[end..line_end].trim().is_empty()
}

pub fn strip_isolated_tool_json_artifacts(
    message: &str,
    known_tool_names: &HashSet<String>,
) -> String {
    let mut cleaned = String::with_capacity(message.len());
    let mut cursor = 0usize;
    let mut saw_tool_call_payload = false;

    while cursor < message.len() {
        let Some(rel_start) = message[cursor..].find(['{', '[']) else {
            cleaned.push_str(&message[cursor..]);
            break;
        };

        let start = cursor + rel_start;
        cleaned.push_str(&message[cursor..start]);

        let candidate = &message[start..];
        let mut stream =
            serde_json::Deserializer::from_str(candidate).into_iter::<serde_json::Value>();

        if let Some(Ok(value)) = stream.next() {
            let consumed = stream.byte_offset();
            let end = start + consumed;
            if is_line_isolated_json_segment(message, start, end) {
                if let Some((replacement, marks_tool_call)) =
                    sanitize_tool_json_value(&value, known_tool_names, saw_tool_call_payload)
                {
                    if marks_tool_call {
                        saw_tool_call_payload = true;
                    }
                    if !replacement.trim().is_empty() {
                        cleaned.push_str(replacement.trim());
                    }
                    cursor = end;
                    continue;
                }
            }
        }

        let ch = message[start..].chars().next().expect("json marker start must be valid");
        cleaned.push(ch);
        cursor = start + ch.len_utf8();
    }

    let mut result = cleaned.replace("\r\n", "\n");
    while result.contains("\n\n\n") {
        result = result.replace("\n\n\n", "\n\n");
    }
    result.trim().to_string()
}

pub fn split_internal_progress_delta<'a>(delta: &'a str, draft_progress_sentinel: &str, draft_ws_event_sentinel: &str) -> (bool, &'a str) {
    if let Some(rest) = delta.strip_prefix(draft_progress_sentinel)
    {
        if rest.starts_with(draft_ws_event_sentinel) {
            (true, "")
        } else {
            (true, rest)
        }
    } else {
        (false, delta)
    }
}

use tool_types::Tool;
pub fn sanitize_visible_channel_response(response: &str, tools: &[Box<dyn Tool>]) -> String {
    let without_tool_tags = strip_tool_call_tags(response);
    let known_tool_names: HashSet<String> =
        tools.iter().map(|tool| tool.spec().id.to_ascii_lowercase()).collect();
    strip_isolated_tool_json_artifacts(&without_tool_tags, &known_tool_names)
}
