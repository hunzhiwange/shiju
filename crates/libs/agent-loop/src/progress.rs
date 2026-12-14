use agent_util::truncate_with_ellipsis;

pub const PROGRESS_MIN_INTERVAL_MS: u64 = 500;

pub const DRAFT_CLEAR_SENTINEL: &str = "\x00CLEAR\x00";

pub const DRAFT_PROGRESS_SENTINEL: &str = "\x00PROGRESS\x00";

pub const DRAFT_WS_EVENT_SENTINEL: &str = "\x00WS_EVENT\x00";

pub fn truncate_tool_args_for_progress(
    name: &str,
    args: &serde_json::Value,
    max_len: usize,
) -> String {
    let hint = match name {
        "shell" => args.get("command").and_then(|v| v.as_str()),
        "file_read" | "file_write" => args.get("path").and_then(|v| v.as_str()),
        "file_edit" => args
            .get("file_path")
            .and_then(|v| v.as_str())
            .or_else(|| args.get("filePath").and_then(|v| v.as_str()))
            .or_else(|| args.get("path").and_then(|v| v.as_str())),
        _ => args
            .get("action")
            .and_then(|v| v.as_str())
            .or_else(|| args.get("query").and_then(|v| v.as_str())),
    };

    match hint {
        Some(s) => truncate_with_ellipsis(s, max_len),
        None => String::new(),
    }
}

pub fn tool_progress_actions(tool_name: &str) -> (&'static str, &'static str) {
    if matches!(tool_name, "file_read" | "read") {
        ("读取中", "执行完毕")
    } else {
        ("执行中", "执行完毕")
    }
}

pub fn tool_progress_label(tool_name: &str, args: &serde_json::Value) -> String {
    if matches!(tool_name, "file_read" | "read") {
        let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");

        let offset = args.get("offset").and_then(|v| v.as_i64());
        let limit = args.get("limit").and_then(|v| v.as_i64());

        let mut parts = Vec::new();
        if let Some(offset) = offset {
            parts.push(format!("offset={}", offset.max(1)));
        }
        if let Some(limit) = limit {
            parts.push(format!("limit={limit}"));
        }
        let range =
            if parts.is_empty() { String::new() } else { format!(" [{}]", parts.join(", ")) };

        if path.is_empty() { format!("文件{range}") } else { format!("{path}{range}") }
    } else {
        let hint = truncate_tool_args_for_progress(tool_name, args, 60);

        if hint.is_empty() { tool_name.to_string() } else { format!("{tool_name}: {hint}") }
    }
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod progress_tests;
