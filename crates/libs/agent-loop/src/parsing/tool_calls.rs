//! 从模型响应中提取结构化工具调用和文本格式的兼容调用。

use super::deepseek_dsml::{contains_deepseek_dsml_markup, parse_deepseek_dsml_calls};
use model_types::ToolCall;
use regex::Regex;
use std::sync::LazyLock;

use super::ParsedToolCall;

/// 从 OpenAI 风格的响应中读取文本，兼容顶层、`message` 和 `choices[*].message`。
fn extract_tool_text_from_json_value(value: &serde_json::Value) -> Option<String> {
    if let Some(content) = value
        .get("content")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        return Some(content.to_string());
    }

    if let Some(message) = value.get("message")
        && let Some(content) = extract_tool_text_from_json_value(message) {
            return Some(content);
        }

    if let Some(choices) = value.get("choices").and_then(|v| v.as_array()) {
        for choice in choices {
            if let Some(content) = extract_tool_text_from_json_value(choice) {
                return Some(content);
            }
        }
    }

    None
}

/// 从模型响应中提取工具调用，并返回其余文本。优先识别结构化响应，再尝试文本格式。
pub fn parse_tool_calls(response: &str) -> (String, Vec<ParsedToolCall>) {
    let mut text_parts = Vec::new();
    let mut calls = Vec::new();
    let mut remaining = response;

    if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(response.trim()) {
        calls = super::json::parse_tool_calls_from_json_value(&json_value);
        if !calls.is_empty() {
            if let Some(content) = extract_tool_text_from_json_value(&json_value) {
                text_parts.push(content);
            }
            return (text_parts.join("\n"), canonicalize_calls(calls));
        }
    }

    // DSML must be parsed atomically; do not execute fragments via another parser.
    if contains_deepseek_dsml_markup(response) {
        return match parse_deepseek_dsml_calls(response) {
            Some((text, calls)) => (text, canonicalize_calls(calls)),
            None => (response.to_string(), Vec::new()),
        };
    }

    if let Some((minimax_text, minimax_calls)) =
        super::minimax_xml::parse_minimax_invoke_calls(response)
        && !minimax_calls.is_empty() {
            return (minimax_text, canonicalize_calls(minimax_calls));
        }

    while let Some((start, open_tag)) =
        super::xml_helpers::find_first_tag(remaining, super::xml_helpers::tool_call_open_tags())
    {
        let before = &remaining[..start];
        if !before.trim().is_empty() {
            text_parts.push(before.trim().to_string());
        }

        let Some(close_tag) = super::xml_helpers::matching_tool_call_close_tag(open_tag) else {
            break;
        };

        let after_open = &remaining[start + open_tag.len()..];
        if let Some(close_idx) = after_open.find(close_tag) {
            let inner = &after_open[..close_idx];
            let mut parsed_any = false;

            let json_values = super::json::extract_json_values(inner);
            for value in json_values {
                let parsed_calls = super::json::parse_tool_calls_from_json_value(&value);
                if !parsed_calls.is_empty() {
                    parsed_any = true;
                    calls.extend(parsed_calls);
                }
            }

            if !parsed_any
                && let Some(xml_calls) = super::xml_helpers::parse_xml_tool_calls(inner) {
                    calls.extend(xml_calls);
                    parsed_any = true;
                }

            if !parsed_any
                && let Some(glm_call) = super::tool_call_formats::parse_glm_shortened_body(inner) {
                    calls.push(glm_call);
                    parsed_any = true;
                }

            if !parsed_any {
                tracing::warn!(
                    "格式错误的工具调用标签：标签体中应为工具调用对象（JSON/XML/GLM 格式）"
                );
            }

            remaining = &after_open[close_idx + close_tag.len()..];
        } else {
            // 模型有时会混用开/闭标签别名（如 <tool_call...</invoke>）
            let mut resolved = false;
            if let Some((cross_idx, cross_tag)) = super::xml_helpers::find_first_tag(
                after_open,
                super::xml_helpers::tool_call_close_tags(),
            ) {
                let inner = &after_open[..cross_idx];
                let mut parsed_any = false;

                let json_values = super::json::extract_json_values(inner);
                for value in json_values {
                    let parsed_calls = super::json::parse_tool_calls_from_json_value(&value);
                    if !parsed_calls.is_empty() {
                        parsed_any = true;
                        calls.extend(parsed_calls);
                    }
                }

                if !parsed_any
                    && let Some(xml_calls) = super::xml_helpers::parse_xml_tool_calls(inner) {
                        calls.extend(xml_calls);
                        parsed_any = true;
                    }

                if !parsed_any
                    && let Some(glm_call) =
                        super::tool_call_formats::parse_glm_shortened_body(inner)
                    {
                        calls.push(glm_call);
                        parsed_any = true;
                    }

                if parsed_any {
                    remaining = &after_open[cross_idx + cross_tag.len()..];
                    resolved = true;
                }
            }

            if resolved {
                continue;
            }

            // 缺少闭合标签时，尝试从标签体中恢复完整的 JSON。
            if let Some(json_end) = super::json::find_json_end(after_open)
                && let Ok(value) =
                    serde_json::from_str::<serde_json::Value>(&after_open[..json_end])
                {
                    let parsed_calls = super::json::parse_tool_calls_from_json_value(&value);
                    if !parsed_calls.is_empty() {
                        calls.extend(parsed_calls);
                        remaining = super::json::strip_leading_close_tags(&after_open[json_end..]);
                        continue;
                    }
                }

            if let Some((value, consumed_end)) =
                super::json::extract_first_json_value_with_end(after_open)
            {
                let parsed_calls = super::json::parse_tool_calls_from_json_value(&value);
                if !parsed_calls.is_empty() {
                    calls.extend(parsed_calls);
                    remaining = super::json::strip_leading_close_tags(&after_open[consumed_end..]);
                    continue;
                }
            }

            // 模型可能输出了 `<tool_callshell>ls` 而没有任何闭合标签
            let glm_input = after_open.trim();
            let glm_input = glm_input.strip_suffix("CTIONS").unwrap_or(glm_input).trim();
            if let Some(glm_call) = super::tool_call_formats::parse_glm_shortened_body(glm_input) {
                calls.push(glm_call);
                remaining = "";
                continue;
            }

            remaining = &remaining[start..];
            break;
        }
    }

    // OpenRouter 后的模型有时输出 ```tool_call ... ``` 或混合格式
    // ```tool_call ... </tool_call``` 而不是结构化 API 调用或 XML 标签
    if calls.is_empty() {
        static MD_TOOL_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?s)```(?:tool[_-]?call|invoke)\s*\n(.*?)(?:```|</tool[_-]?call>|</toolcall>|</invoke>|</minimax:toolcall>)",
            )
            .unwrap()
        });
        let mut md_text_parts: Vec<String> = Vec::new();
        let mut last_end = 0;

        for cap in MD_TOOL_CALL_RE.captures_iter(response) {
            let full_match = cap.get(0).unwrap();
            let before = &response[last_end..full_match.start()];
            if !before.trim().is_empty() {
                md_text_parts.push(before.trim().to_string());
            }
            let inner = &cap[1];
            let json_values = super::json::extract_json_values(inner);
            for value in json_values {
                let parsed_calls = super::json::parse_tool_calls_from_json_value(&value);
                calls.extend(parsed_calls);
            }
            last_end = full_match.end();
        }

        if !calls.is_empty() {
            let after = &response[last_end..];
            if !after.trim().is_empty() {
                md_text_parts.push(after.trim().to_string());
            }
            text_parts = md_text_parts;
            remaining = "";
        }
    }

    // 策略 6：尝试 ```tool <name> 格式（某些 Provider 如 xAI grok 使用）
    // 示例：```tool file_write\n{"path": "...", "content": "..."}\n```
    if calls.is_empty() {
        static MD_TOOL_NAME_RE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?s)```tool\s+(\w+)\s*\n(.*?)(?:```|$)").unwrap());
        let mut md_text_parts: Vec<String> = Vec::new();
        let mut last_end = 0;

        for cap in MD_TOOL_NAME_RE.captures_iter(response) {
            let full_match = cap.get(0).unwrap();
            let before = &response[last_end..full_match.start()];
            if !before.trim().is_empty() {
                md_text_parts.push(before.trim().to_string());
            }
            let tool_name = super::tool_call_formats::canonicalize_tool_name(&cap[1]);
            let inner = &cap[2];

            let json_values = super::json::extract_json_values(inner);
            if json_values.is_empty() {
                tracing::warn!(
                    tool_name = %tool_name,
                    inner = %inner.chars().take(100).collect::<String>(),
                    "找到 ```tool <name> 代码块但无法解析 JSON 参数"
                );
            } else {
                for value in json_values {
                    let arguments = if value.is_object() {
                        value
                    } else {
                        serde_json::Value::Object(serde_json::Map::new())
                    };
                    calls.push(ParsedToolCall {
                        name: tool_name.to_string(),
                        arguments,
                        tool_call_id: None,
                    });
                }
            }
            last_end = full_match.end();
        }

        if !calls.is_empty() {
            let after = &response[last_end..];
            if !after.trim().is_empty() {
                md_text_parts.push(after.trim().to_string());
            }
            text_parts = md_text_parts;
            remaining = "";
        }
    }

    // 回退到 XML 属性风格。
    if calls.is_empty() {
        let xml_calls = super::tool_call_formats::parse_xml_attribute_tool_calls(remaining);
        if !xml_calls.is_empty() {
            let mut cleaned_text = remaining.to_string();
            for call in xml_calls {
                calls.push(call);
                if let Some(start) = cleaned_text.find("<minimax:toolcall>")
                    && let Some(end) = cleaned_text.find("</minimax:toolcall>") {
                        let end_pos = end + "</minimax:toolcall>".len();
                        if end_pos <= cleaned_text.len() {
                            cleaned_text =
                                format!("{}{}", &cleaned_text[..start], &cleaned_text[end_pos..]);
                        }
                    }
            }
            if !cleaned_text.trim().is_empty() {
                text_parts.push(cleaned_text.trim().to_string());
            }
            remaining = "";
        }
    }

    // 回退到 Perl 哈希风格。
    if calls.is_empty() {
        let perl_calls = super::tool_call_formats::parse_perl_style_tool_calls(remaining);
        if !perl_calls.is_empty() {
            let mut cleaned_text = remaining.to_string();
            for call in perl_calls {
                calls.push(call);
                while let Some(start) = cleaned_text.find("TOOL_CALL") {
                    if let Some(end) = cleaned_text.find("/TOOL_CALL") {
                        let end_pos = end + "/TOOL_CALL".len();
                        if end_pos <= cleaned_text.len() {
                            cleaned_text =
                                format!("{}{}", &cleaned_text[..start], &cleaned_text[end_pos..]);
                        }
                    } else {
                        break;
                    }
                }
            }
            if !cleaned_text.trim().is_empty() {
                text_parts.push(cleaned_text.trim().to_string());
            }
            remaining = "";
        }
    }

    // 回退到 FunctionCall XML 格式。
    if calls.is_empty() {
        let func_calls = super::tool_call_formats::parse_function_call_tool_calls(remaining);
        if !func_calls.is_empty() {
            let mut cleaned_text = remaining.to_string();
            for call in func_calls {
                calls.push(call);
                while let Some(start) = cleaned_text.find("<FunctionCall>") {
                    if let Some(end) = cleaned_text.find("</FunctionCall>") {
                        let end_pos = end + "</FunctionCall>".len();
                        if end_pos <= cleaned_text.len() {
                            cleaned_text =
                                format!("{}{}", &cleaned_text[..start], &cleaned_text[end_pos..]);
                        }
                    } else {
                        break;
                    }
                }
            }
            if !cleaned_text.trim().is_empty() {
                text_parts.push(cleaned_text.trim().to_string());
            }
            remaining = "";
        }
    }

    // 回退到 GLM 行式格式。
    if calls.is_empty() {
        let glm_calls = super::tool_call_formats::parse_glm_style_tool_calls(remaining);
        if !glm_calls.is_empty() {
            let mut cleaned_text = remaining.to_string();
            for (name, args, raw) in &glm_calls {
                calls.push(ParsedToolCall {
                    name: name.clone(),
                    arguments: args.clone(),
                    tool_call_id: None,
                });
                if let Some(r) = raw {
                    cleaned_text = cleaned_text.replace(r, "");
                }
            }
            if !cleaned_text.trim().is_empty() {
                text_parts.push(cleaned_text.trim().to_string());
            }
            remaining = "";
        }
    }

    // 仅从明确的工具调用格式中解析指令，避免把邮件、文件或网页里的 JSON 当成工具调用。

    if !remaining.trim().is_empty() {
        text_parts.push(remaining.trim().to_string());
    }

    (text_parts.join("\n"), canonicalize_calls(calls))
}

fn canonicalize_calls(mut calls: Vec<ParsedToolCall>) -> Vec<ParsedToolCall> {
    for call in &mut calls {
        call.name = super::tool_call_formats::canonicalize_tool_name(&call.name).to_string();
    }
    calls
}

/// 响应包含工具调用标记但未解析出有效调用时，返回诊断信息。
pub fn detect_tool_call_parse_issue(
    response: &str,
    parsed_calls: &[ParsedToolCall],
) -> Option<String> {
    if !parsed_calls.is_empty() {
        return None;
    }

    let trimmed = response.trim();
    if trimmed.is_empty() {
        return None;
    }

    let looks_like_tool_payload = trimmed.contains("<tool_call")
        || trimmed.contains("<toolcall")
        || trimmed.contains("<tool-call")
        || contains_deepseek_dsml_markup(trimmed)
        || trimmed.contains("```tool_call")
        || trimmed.contains("```toolcall")
        || trimmed.contains("```tool-call")
        || trimmed.contains("```tool file_")
        || trimmed.contains("```tool shell")
        || trimmed.contains("```tool web_")
        || trimmed.contains("```tool memory_")
        || trimmed.contains("```tool ") // 通用 ```tool <name> 模式
        || trimmed.contains("\"tool_calls\"")
        || (trimmed.contains("\"name\"") && trimmed.contains("\"arguments\""))
        || trimmed.contains(":UIButtonType")
        || trimmed.contains('✁')
        || trimmed.contains("TOOL_CALL")
        || trimmed.contains("<FunctionCall>");

    if looks_like_tool_payload {
        Some("响应类似工具调用负载但无法解析出有效的工具调用".into())
    } else {
        None
    }
}

/// 转换 Provider 的结构化工具调用，规范化参数并保留原始调用 ID。
pub fn parse_structured_tool_calls(tool_calls: &[ToolCall]) -> Vec<ParsedToolCall> {
    tool_calls
        .iter()
        .map(|call| {
            let name = call.name.clone();
            let parsed_result = serde_json::from_str::<serde_json::Value>(&call.arguments);
            let raw_string_hint =
                if parsed_result.is_err() && call.arguments.chars().any(char::is_whitespace) {
                    Some(call.arguments.as_str())
                } else {
                    None
                };
            let parsed =
                parsed_result.unwrap_or_else(|_| serde_json::Value::Object(serde_json::Map::new()));
            ParsedToolCall {
                name: name.clone(),
                arguments: super::tool_call_formats::normalize_tool_arguments(
                    &name,
                    parsed,
                    raw_string_hint,
                ),
                tool_call_id: Some(call.id.clone()),
            }
        })
        .collect()
}
