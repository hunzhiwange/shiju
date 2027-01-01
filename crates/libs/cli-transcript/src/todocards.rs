use cli_terminal::theme::{ACCENT_CYAN, SUCCESS, TEXT_SUBTLE, WARNING};
use ratatui::style::Color;

pub(crate) fn tool_badge_cli(tool_name: &str) -> (&'static str, Color) {
    match tool_name {
        "read" => ("[R]", SUCCESS),
        "write" | "apply_patch" => ("[E]", WARNING),
        "grep" | "content_search" | "glob" | "glob_search" | "lsp" | "codesearch" => {
            ("[S]", Color::Rgb(118, 176, 255))
        }
        "bash" | "shell" => ("[B]", Color::Rgb(216, 150, 255)),
        "todowrite" | "todoread" => ("[T]", ACCENT_CYAN),
        _ => ("[U]", TEXT_SUBTLE),
    }
}

pub(crate) fn todo_status_symbol(status: &str) -> &'static str {
    match status {
        "completed" => "✓",
        "in_progress" => "·",
        "blocked" => "!",
        "cancelled" => "–",
        _ => "○",
    }
}

#[derive(Default)]
pub(crate) struct TodoCardData {
    pub(crate) total: usize,
    pub(crate) done: usize,
    pub(crate) running: usize,
    pub(crate) pending: usize,
    pub(crate) blocked: usize,
    pub(crate) cancelled: usize,
    pub(crate) items: Vec<(String, String)>,
}

pub(crate) fn parse_todos_from_array(arr: &[serde_json::Value]) -> TodoCardData {
    let mut out = TodoCardData::default();

    for item in arr {
        let status =
            item.get("status").and_then(|x| x.as_str()).unwrap_or("pending").trim().to_string();

        let content =
            item.get("content").and_then(|x| x.as_str()).unwrap_or("(empty)").trim().to_string();

        match status.as_str() {
            "completed" => out.done = out.done.saturating_add(1),
            "in_progress" => out.running = out.running.saturating_add(1),
            "blocked" => out.blocked += 1,
            "cancelled" => out.cancelled += 1,
            _ => out.pending = out.pending.saturating_add(1),
        }

        out.items.push((status, content));
        out.total = out.total.saturating_add(1);
    }

    out
}

pub(crate) fn parse_json_from_value_or_json_string(
    v: &serde_json::Value,
) -> Option<serde_json::Value> {
    if let Some(s) = v.as_str() {
        return serde_json::from_str::<serde_json::Value>(s.trim()).ok();
    }
    Some(v.clone())
}

pub(crate) fn parse_todowrite_card_data(input_raw: &str) -> Option<TodoCardData> {
    let root = serde_json::from_str::<serde_json::Value>(input_raw.trim()).ok()?;

    let input = parse_json_from_value_or_json_string(root.get("input")?)?;

    let todos = input.get("todos")?.as_array()?;

    Some(parse_todos_from_array(todos))
}

pub(crate) fn parse_todoread_card_data(input_raw: &str) -> Option<TodoCardData> {
    let root = serde_json::from_str::<serde_json::Value>(input_raw.trim()).ok()?;

    let output = root.get("output")?;

    let parsed = if let Some(s) = output.as_str() {
        serde_json::from_str::<serde_json::Value>(s.trim()).ok()?
    } else {
        output.clone()
    };

    let arr = parsed.as_array()?;

    Some(parse_todos_from_array(arr))
}
