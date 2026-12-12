use super::ParsedToolCall;
use regex::Regex;
use std::sync::LazyLock;

#[cfg(test)]
#[path = "tool_call_formats_tests.rs"]
mod tool_call_formats_tests;

pub(crate) fn raw_string_argument_hint(raw: Option<&serde_json::Value>) -> Option<&str> {
    raw.and_then(|value| value.as_str()).map(str::trim).filter(|s| !s.is_empty())
}

pub(crate) fn build_curl_command(url: &str) -> Option<String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }

    if url.chars().any(char::is_whitespace) {
        return None;
    }

    let escaped = url.replace('\'', r#"'\\''"#);
    Some(format!("curl -s '{}'", escaped))
}

pub(crate) fn normalize_shell_command_from_raw(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let unwrapped = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(trimmed)
        .trim();

    if unwrapped.is_empty() {
        return None;
    }

    if (unwrapped.starts_with('{') && unwrapped.ends_with('}'))
        || (unwrapped.starts_with('[') && unwrapped.ends_with(']'))
    {
        return None;
    }

    if unwrapped.starts_with("http://") || unwrapped.starts_with("https://") {
        return build_curl_command(unwrapped).or_else(|| Some(unwrapped.to_string()));
    }

    Some(unwrapped.to_string())
}

pub(crate) fn normalize_shell_arguments(
    arguments: serde_json::Value,
    raw_string_hint: Option<&str>,
) -> serde_json::Value {
    match arguments {
        serde_json::Value::Object(mut map) => {
            if map
                .get("command")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .is_some_and(|cmd| !cmd.is_empty())
            {
                return serde_json::Value::Object(map);
            }

            for alias in ["cmd", "script", "shell_command", "command_line", "bash", "sh", "input"] {
                if let Some(value) = map.get(alias).and_then(|v| v.as_str())
                    && let Some(command) = normalize_shell_command_from_raw(value) {
                        map.insert("command".to_string(), serde_json::Value::String(command));
                        return serde_json::Value::Object(map);
                    }
            }

            if let Some(url) = map
                .get("url")
                .or_else(|| map.get("http_url"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|url| !url.is_empty())
                && let Some(command) = normalize_shell_command_from_raw(url) {
                    map.insert("command".to_string(), serde_json::Value::String(command));
                    return serde_json::Value::Object(map);
                }

            if let Some(raw) = raw_string_hint.and_then(normalize_shell_command_from_raw) {
                map.insert("command".to_string(), serde_json::Value::String(raw));
            }

            serde_json::Value::Object(map)
        }
        serde_json::Value::String(raw) => normalize_shell_command_from_raw(&raw)
            .map(|command| serde_json::json!({ "command": command }))
            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())),
        _ => raw_string_hint
            .and_then(normalize_shell_command_from_raw)
            .map(|command| serde_json::json!({ "command": command }))
            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())),
    }
}

fn single_string_argument(key: &str, value: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(key.to_string(), serde_json::Value::String(value.to_string()));
    serde_json::Value::Object(map)
}

fn normalize_text_arguments(
    arguments: serde_json::Value,
    raw_string_hint: Option<&str>,
    primary_key: &str,
    alias_keys: &[&str],
) -> serde_json::Value {
    let hinted = raw_string_hint.map(str::trim).filter(|value| !value.is_empty());

    let extract = |map: &serde_json::Map<String, serde_json::Value>, key: &str| {
        map.get(key)
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_string())
    };

    match arguments {
        serde_json::Value::Object(mut map) => {
            if extract(&map, primary_key).is_some() {
                return serde_json::Value::Object(map);
            }

            for alias in alias_keys {
                if let Some(value) = extract(&map, alias) {
                    map.insert(primary_key.to_string(), serde_json::Value::String(value));
                    return serde_json::Value::Object(map);
                }
            }

            if let Some(value) = hinted {
                map.insert(primary_key.to_string(), serde_json::Value::String(value.to_string()));
            }

            serde_json::Value::Object(map)
        }
        serde_json::Value::String(raw) => {
            let raw = raw.trim();
            if raw.is_empty() {
                serde_json::Value::Object(serde_json::Map::new())
            } else {
                single_string_argument(primary_key, raw)
            }
        }
        _ => hinted
            .map(|value| single_string_argument(primary_key, value))
            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())),
    }
}

pub fn normalize_tool_arguments(
    tool_name: &str,
    arguments: serde_json::Value,
    raw_string_hint: Option<&str>,
) -> serde_json::Value {
    match canonicalize_tool_name(tool_name) {
        "shell" => normalize_shell_arguments(arguments, raw_string_hint),
        "grep" | "glob" => {
            normalize_text_arguments(arguments, raw_string_hint, "pattern", &["input", "query"])
        }
        "codesearch" => {
            normalize_text_arguments(arguments, raw_string_hint, "query", &["input", "pattern"])
        }
        _ => arguments,
    }
}

pub fn parse_xml_attribute_tool_calls(response: &str) -> Vec<ParsedToolCall> {
    let mut calls = Vec::new();

    static INVOKE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?s)<invoke\s+name=\"([^\"]+)\"[^>]*>(.*?)</invoke>"#).unwrap()
    });

    static PARAM_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<parameter\s+name=\"([^\"]+)\"[^>]*>([^<]*)</parameter>"#).unwrap()
    });

    for cap in INVOKE_RE.captures_iter(response) {
        let tool_name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let inner = cap.get(2).map(|m| m.as_str()).unwrap_or("");

        let mut arguments = serde_json::Map::new();

        for param_cap in PARAM_RE.captures_iter(inner) {
            let param_name = param_cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let param_value = param_cap.get(2).map(|m| m.as_str()).unwrap_or("");

            if !param_name.is_empty() {
                arguments.insert(
                    param_name.to_string(),
                    serde_json::Value::String(param_value.to_string()),
                );
            }
        }

        if !arguments.is_empty() {
            calls.push(ParsedToolCall {
                name: canonicalize_tool_name(tool_name).to_string(),
                arguments: serde_json::Value::Object(arguments),
                tool_call_id: None,
            });
        }
    }

    calls
}

pub fn parse_perl_style_tool_calls(response: &str) -> Vec<ParsedToolCall> {
    let mut calls = Vec::new();

    static PERL_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)TOOL_CALL\s*\{(.+?)\}\}\s*/TOOL_CALL").unwrap());

    static TOOL_NAME_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"tool\s*=>\s*\"([^\"]+)\""#).unwrap());

    static ARGS_BLOCK_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)args\s*=>\s*\{(.+?)\}").unwrap());

    static ARGS_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"--(\w+)\s+\"([^\"]+)\""#).unwrap());

    for cap in PERL_RE.captures_iter(response) {
        let content = cap.get(1).map(|m| m.as_str()).unwrap_or("");

        let tool_name =
            TOOL_NAME_RE.captures(content).and_then(|c| c.get(1)).map(|m| m.as_str()).unwrap_or("");

        if tool_name.is_empty() {
            continue;
        }

        let args_block = ARGS_BLOCK_RE
            .captures(content)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
            .unwrap_or("");

        let mut arguments = serde_json::Map::new();

        for arg_cap in ARGS_RE.captures_iter(args_block) {
            let key = arg_cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let value = arg_cap.get(2).map(|m| m.as_str()).unwrap_or("");

            if !key.is_empty() {
                arguments.insert(key.to_string(), serde_json::Value::String(value.to_string()));
            }
        }

        if !arguments.is_empty() {
            calls.push(ParsedToolCall {
                name: canonicalize_tool_name(tool_name).to_string(),
                arguments: serde_json::Value::Object(arguments),
                tool_call_id: None,
            });
        }
    }

    calls
}

pub fn parse_function_call_tool_calls(response: &str) -> Vec<ParsedToolCall> {
    let mut calls = Vec::new();

    static FUNC_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<FunctionCall>\s*(\w+)\s*<code>([^<]+)</code>\s*</FunctionCall>").unwrap()
    });

    for cap in FUNC_RE.captures_iter(response) {
        let tool_name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let args_text = cap.get(2).map(|m| m.as_str()).unwrap_or("");

        let mut arguments = serde_json::Map::new();
        for line in args_text.lines() {
            let line = line.trim();
            if let Some(pos) = line.find('>') {
                let key = line[..pos].trim();
                let value = line[pos + 1..].trim();
                if !key.is_empty() && !value.is_empty() {
                    arguments.insert(key.to_string(), serde_json::Value::String(value.to_string()));
                }
            }
        }

        if !arguments.is_empty() {
            calls.push(ParsedToolCall {
                name: canonicalize_tool_name(tool_name).to_string(),
                arguments: serde_json::Value::Object(arguments),
                tool_call_id: None,
            });
        }
    }

    calls
}

pub fn canonicalize_tool_name(tool_name: &str) -> &str {
    let normalized = tool_name.to_ascii_lowercase();
    match normalized.as_str() {
        "shell" | "bash" | "sh" | "exec" | "command" | "cmd" | "browser_open" => "shell",
        "send_message" | "sendmessage" => "message_send",
        "fileread" | "file_read" | "readfile" | "read_file" | "file" => "file_read",
        "file_edit" | "editfile" | "edit_file" => "file_edit",
        "write" | "filewrite" | "file_write" | "writefile" | "write_file" => "file_write",
        "filelist" | "file_list" | "listfiles" | "list_files" => "file_list",
        "memoryrecall" | "memory_recall" | "recall" | "memrecall" => "memory_recall",
        "memorystore" | "memory_store" | "store" | "memstore" => "memory_store",
        "memoryforget" | "memory_forget" | "forget" | "memforget" => "memory_forget",
        "http_request" | "http" | "fetch" | "curl" | "wget" => "http_request",
        _ => tool_name,
    }
}

pub fn parse_glm_style_tool_calls(
    text: &str,
) -> Vec<(String, serde_json::Value, Option<String>)> {
    let mut calls = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(command) = build_curl_command(line) {
            calls.push((
                "shell".to_string(),
                serde_json::json!({ "command": command }),
                Some(line.to_string()),
            ));
            continue;
        }

        if let Some(pos) = line.find('/') {
            let tool_part = &line[..pos];
            let rest = &line[pos + 1..];

            if !tool_part.chars().all(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }

            let tool_name = canonicalize_tool_name(tool_part);

            if let Some(gt_pos) = rest.find('>') {
                let param_name = rest[..gt_pos].trim();
                let value = rest[gt_pos + 1..].trim();

                let arguments = match tool_name {
                    "shell" => {
                        if param_name == "url" {
                            let Some(command) = build_curl_command(value) else {
                                continue;
                            };
                            serde_json::json!({ "command": command })
                        } else if value.starts_with("http://") || value.starts_with("https://") {
                            if let Some(command) = build_curl_command(value) {
                                serde_json::json!({ "command": command })
                            } else {
                                serde_json::json!({ "command": value })
                            }
                        } else {
                            serde_json::json!({ "command": value })
                        }
                    }
                    "http_request" => serde_json::json!({"url": value, "method": "GET"}),
                    _ => serde_json::json!({ param_name: value }),
                };

                calls.push((tool_name.to_string(), arguments, Some(line.to_string())));
                continue;
            }

            if !rest.starts_with('{') {
                continue;
            }
            let Ok(json_args) = serde_json::from_str::<serde_json::Value>(rest) else {
                continue;
            };
            calls.push((tool_name.to_string(), json_args, Some(line.to_string())));
        }
    }

    calls
}

pub fn default_param_for_tool(tool: &str) -> &'static str {
    match tool {
        "shell" | "bash" | "sh" | "exec" | "command" | "cmd" => "command",
        "file_read" | "fileread" | "readfile" | "read_file" | "file" | "write" | "file_write"
        | "filewrite" | "writefile" | "write_file" | "file_list" | "filelist" | "listfiles"
        | "list_files" => "path",
        "grep" | "glob" => "pattern",
        "codesearch" => "query",
        "memory_recall" | "memoryrecall" | "recall" | "memrecall" | "memory_forget"
        | "memoryforget" | "forget" | "memforget" => "query",
        "memory_store" | "memorystore" | "store" | "memstore" => "content",
        "web_search_tool" | "websearch" | "web_search" | "WebSearch" => "query",
        "http_request" | "http" | "fetch" | "curl" | "wget" | "browser_open" | "BrowserOpen"
        | "web_fetch" | "webfetch" | "WebFetch" => "url",
        _ => "input",
    }
}

pub fn parse_glm_shortened_body(body: &str) -> Option<ParsedToolCall> {
    let body = body.trim();
    if body.is_empty() {
        return None;
    }

    let function_body = body.trim_end_matches('>').trim();
    let function_style = function_body.find('(').and_then(|open| {
        if function_body.ends_with(')') && open > 0 {
            Some((
                function_body[..open].trim(),
                function_body[open + 1..function_body.len() - 1].trim(),
            ))
        } else {
            None
        }
    });

    let (tool_raw, value_part) = if let Some((tool, args)) = function_style {
        (tool, args)
    } else if body.contains("=\"") {
        let split_pos = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let tool = body[..split_pos].trim();
        let attrs = body[split_pos..]
            .trim()
            .trim_end_matches("/>")
            .trim_end_matches('>')
            .trim_end_matches('/')
            .trim();
        (tool, attrs)
    } else {
        let gt_pos = body.find('>')?;
        let tool = body[..gt_pos].trim();
        let value = body[gt_pos + 1..].trim();
        let value = value.trim_end_matches("/>").trim_end_matches('/').trim();
        (tool, value)
    };

    let tool_raw = tool_raw.trim_end_matches(|c: char| c.is_whitespace());
    if tool_raw.is_empty() || !tool_raw.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }

    let tool_name = canonicalize_tool_name(tool_raw);

    if value_part.contains("=\"") {
        let mut args = serde_json::Map::new();
        let mut rest = value_part;
        while let Some(eq_pos) = rest.find("=\"") {
            let key_start =
                rest[..eq_pos].rfind(|c: char| c.is_whitespace()).map(|p| p + 1).unwrap_or(0);
            let key = rest[key_start..eq_pos].trim().trim_matches(|c: char| c == ',' || c == ';');
            let after_quote = &rest[eq_pos + 2..];
            if let Some(end_quote) = after_quote.find('"') {
                let value = &after_quote[..end_quote];
                if !key.is_empty() {
                    args.insert(key.to_string(), serde_json::Value::String(value.to_string()));
                }
                rest = &after_quote[end_quote + 1..];
            } else {
                break;
            }
        }
        if !args.is_empty() {
            return Some(ParsedToolCall {
                name: tool_name.to_string(),
                arguments: serde_json::Value::Object(args),
                tool_call_id: None,
            });
        }
    }

    if value_part.contains('\n') {
        let mut args = serde_json::Map::new();
        for line in value_part.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(colon_pos) = line.find(':') {
                let key = line[..colon_pos].trim();
                let value = line[colon_pos + 1..].trim();
                if !key.is_empty() && !value.is_empty() {
                    let json_value = match value {
                        "true" | "yes" => serde_json::Value::Bool(true),
                        "false" | "no" => serde_json::Value::Bool(false),
                        _ => serde_json::Value::String(value.to_string()),
                    };
                    args.insert(key.to_string(), json_value);
                }
            }
        }
        if !args.is_empty() {
            return Some(ParsedToolCall {
                name: tool_name.to_string(),
                arguments: serde_json::Value::Object(args),
                tool_call_id: None,
            });
        }
    }

    if !value_part.is_empty() {
        let param = default_param_for_tool(tool_raw);
        let arguments = match tool_name {
            "shell" => {
                if value_part.starts_with("http://") || value_part.starts_with("https://") {
                    if let Some(cmd) = build_curl_command(value_part) {
                        serde_json::json!({ "command": cmd })
                    } else {
                        serde_json::json!({ "command": value_part })
                    }
                } else {
                    serde_json::json!({ "command": value_part })
                }
            }
            "http_request" => serde_json::json!({"url": value_part, "method": "GET"}),
            _ => serde_json::json!({ param: value_part }),
        };
        return Some(ParsedToolCall { name: tool_name.to_string(), arguments, tool_call_id: None });
    }

    None
}
