//! 代理进度节流、草稿通道哨兵及工具调用标签格式化。

use agent_util::truncate_with_ellipsis;

/// 进度发送的最小间隔（毫秒），防止草稿通道消息洪泛。
pub const PROGRESS_MIN_INTERVAL_MS: u64 = 500;

/// 通过 `on_delta` 通知草稿更新器清空累积文本，在最终答案之前替换进度行。
/// NUL 字符包裹的哨兵与正常文本区分。
pub const DRAFT_CLEAR_SENTINEL: &str = "\x00CLEAR\x00";

/// 内部进度增量消息的 NUL 包裹前缀。
/// 通道层默认抑制，仅在用户明确要求命令或工具执行详情时显示。
pub const DRAFT_PROGRESS_SENTINEL: &str = "\x00PROGRESS\x00";

/// WebSocket 私有结构化事件哨兵值前缀。
///
/// 该哨兵值必须附着在 [`DRAFT_PROGRESS_SENTINEL`] 之后使用，
/// 专供 WebSocket 网关从内部进度流中提取结构化事件，其他渠道应忽略其可见内容，
/// 以避免把原始 JSON 直接展示给终端、IM 或邮件等用户界面。
pub const DRAFT_WS_EVENT_SENTINEL: &str = "\x00WS_EVENT\x00";

/// 从工具参数提取提示，按 `max_len` 个字符截取并按需加省略号；无有效字段时返回空字符串。
/// shell 使用 command，文件工具使用路径，其余依次尝试 action 和 query。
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

/// 返回工具进度的 `(开始标签, 完成标签)`；读取工具使用“读取中”，其余使用“执行中”。
pub fn tool_progress_actions(tool_name: &str) -> (&'static str, &'static str) {
    if matches!(tool_name, "file_read" | "read") {
        ("读取中", "执行完毕")
    } else {
        ("执行中", "执行完毕")
    }
}

/// 生成工具进度标签。
/// 读取工具显示路径及已提供的 offset/limit，缺失路径时显示“文件”，offset 至少为 1。
/// 例如 `/path/to/file [offset=100, limit=50]`；其他工具显示名称及截取 60 字符后按需加省略号的参数提示。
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
