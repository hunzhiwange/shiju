//! 工具调用的 JSON 解码、签名规范化与字节边界识别。

use super::ParsedToolCall;

#[cfg(test)]
#[path = "json_tests.rs"]
mod json_tests;

/// 解码以字符串传入的 JSON 参数。输入缺失或字符串解析失败时返回空对象。
pub fn parse_arguments_value(raw: Option<&serde_json::Value>) -> serde_json::Value {
    match raw {
        Some(serde_json::Value::String(s)) => serde_json::from_str::<serde_json::Value>(s)
            .unwrap_or_else(|_| serde_json::Value::Object(serde_json::Map::new())),
        Some(value) => value.clone(),
        None => serde_json::Value::Object(serde_json::Map::new()),
    }
}

/// 优先读取 `function.id`，再依次尝试顶层的 `id`、`tool_call_id` 和 `call_id`。
pub(crate) fn parse_tool_call_id(
    root: &serde_json::Value,
    function: Option<&serde_json::Value>,
) -> Option<String> {
    function
        .and_then(|func| func.get("id"))
        .or_else(|| root.get("id"))
        .or_else(|| root.get("tool_call_id"))
        .or_else(|| root.get("call_id"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(ToString::to_string)
}

/// 递归排序对象键，确保字段顺序不同的等价参数生成相同签名。
pub(crate) fn canonicalize_json_for_tool_signature(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<String> = map.keys().cloned().collect();
            keys.sort_unstable();

            let mut ordered = serde_json::Map::new();
            for key in keys {
                if let Some(child) = map.get(&key) {
                    ordered.insert(key, canonicalize_json_for_tool_signature(child));
                }
            }
            serde_json::Value::Object(ordered)
        }
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items.iter().map(canonicalize_json_for_tool_signature).collect(),
        ),
        _ => value.clone(),
    }
}

/// 使用规范化后的工具名和 JSON 参数生成去重签名。
pub fn tool_call_signature(name: &str, arguments: &serde_json::Value) -> (String, String) {
    let canonical_args = canonicalize_json_for_tool_signature(arguments);
    let args_json = serde_json::to_string(&canonical_args).unwrap_or_else(|_| "{}".to_string());
    (name.trim().to_ascii_lowercase(), args_json)
}

/// 优先解析带 `function` 的嵌套格式，再尝试顶层工具调用对象。
pub fn parse_tool_call_value(value: &serde_json::Value) -> Option<ParsedToolCall> {
    if let Some(function) = value.get("function") {
        let tool_call_id = parse_tool_call_id(value, Some(function));
        let name = function.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();

        if !name.is_empty() {
            let raw_arguments = function.get("arguments").or_else(|| function.get("parameters"));
            let arguments = super::tool_call_formats::normalize_tool_arguments(
                &name,
                parse_arguments_value(raw_arguments),
                super::tool_call_formats::raw_string_argument_hint(raw_arguments),
            );
            return Some(ParsedToolCall { name, arguments, tool_call_id });
        }
    }

    let tool_call_id = parse_tool_call_id(value, None);
    let name = value.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();

    if name.is_empty() {
        return None;
    }

    let raw_arguments = value.get("arguments").or_else(|| value.get("parameters"));
    let arguments = super::tool_call_formats::normalize_tool_arguments(
        &name,
        parse_arguments_value(raw_arguments),
        super::tool_call_formats::raw_string_argument_hint(raw_arguments),
    );
    Some(ParsedToolCall { name, arguments, tool_call_id })
}

/// 从工具调用数组、单个调用或 OpenAI 响应包装中提取调用。
pub fn parse_tool_calls_from_json_value(value: &serde_json::Value) -> Vec<ParsedToolCall> {
    let mut calls = Vec::new();

    if let Some(tool_calls) = value.get("tool_calls").and_then(|v| v.as_array()) {
        for call in tool_calls {
            if let Some(parsed) = parse_tool_call_value(call) {
                calls.push(parsed);
            }
        }

        if !calls.is_empty() {
            return calls;
        }
    }

    if let Some(message) = value.get("message") {
        let nested = parse_tool_calls_from_json_value(message);
        if !nested.is_empty() {
            return nested;
        }
    }

    // 尝试从 OpenAI 风格的 choices 数组中提取
    if let Some(choices) = value.get("choices").and_then(|v| v.as_array()) {
        for choice in choices {
            if let Some(message) = choice.get("message") {
                let nested = parse_tool_calls_from_json_value(message);
                if !nested.is_empty() {
                    calls.extend(nested);
                }
            }
        }
        if !calls.is_empty() {
            return calls;
        }
    }

    if let Some(array) = value.as_array() {
        for item in array {
            if let Some(parsed) = parse_tool_call_value(item) {
                calls.push(parsed);
            }
        }
        return calls;
    }

    if let Some(parsed) = parse_tool_call_value(value) {
        calls.push(parsed);
    }

    calls
}

/// 返回文本中的首个有效 JSON 对象或数组，以及它在原文中的结束字节偏移。
pub fn extract_first_json_value_with_end(input: &str) -> Option<(serde_json::Value, usize)> {
    let trimmed = input.trim_start();
    let trim_offset = input.len().saturating_sub(trimmed.len());

    for (byte_idx, ch) in trimmed.char_indices() {
        if ch != '{' && ch != '[' {
            continue;
        }

        let slice = &trimmed[byte_idx..];
        let mut stream = serde_json::Deserializer::from_str(slice).into_iter::<serde_json::Value>();

        if let Some(Ok(value)) = stream.next() {
            let consumed = stream.byte_offset();
            if consumed > 0 {
                return Some((value, trim_offset + byte_idx + consumed));
            }
        }
    }

    None
}

/// 移除开头的 XML 闭合标签和空白，遇到不完整标签时返回空字符串。
pub fn strip_leading_close_tags(mut input: &str) -> &str {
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

pub use json_extract::extract_json_values;

/// 返回开头 JSON 对象的结束字节偏移，计算嵌套深度时忽略字符串内的花括号。
pub fn find_json_end(input: &str) -> Option<usize> {
    let trimmed = input.trim_start();
    let offset = input.len() - trimmed.len();

    if !trimmed.starts_with('{') {
        return None;
    }

    let mut depth = 0; // 花括号嵌套深度
    let mut in_string = false; // 是否在字符串字面量内
    let mut escape_next = false; // 下一个字符是否被转义

    for (i, ch) in trimmed.char_indices() {
        if escape_next {
            escape_next = false;
            continue;
        }

        match ch {
            '\\' if in_string => escape_next = true,
            '"' => in_string = !in_string,
            '{' if !in_string => depth += 1,
            '}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(offset + i + ch.len_utf8());
                }
            }
            _ => {}
        }
    }

    None
}
