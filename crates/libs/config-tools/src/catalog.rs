pub const CHROME_DEVTOOLS_MCP_SERVER_ID: &str = "chrome-devtools";
pub const COMPUTER_CONTROL_TOOL_ID: &str = "computer_control";
pub const MEMO_CREATE_TOOL_ID: &str = "memo_create";
pub const STICKY_CREATE_TOOL_ID: &str = "sticky_create";
pub const RUSTCODEGRAPH_MCP_SERVER_ID: &str = "rustcodegraph";
const OPENCODE_BROWSE_MCP_SERVER_ID: &str = "browse";

pub fn is_builtin_mcp_server_id(name: &str) -> bool {
    matches!(
        name.trim(),
        CHROME_DEVTOOLS_MCP_SERVER_ID | RUSTCODEGRAPH_MCP_SERVER_ID | OPENCODE_BROWSE_MCP_SERVER_ID
    )
}

pub const BUILTIN_REQUIRED_TOOL_IDS: &[&str] = &[
    "file_read",
    "file_write",
    "file_edit",
    "glob",
    "grep",
    "apply_patch",
    "bash",
    "bash_wait",
    "bash_cancel",
    "skill",
    "AskUserQuestion",
    "TodoRead",
    "TodoWrite",
    "tool_search",
    "batch",
];

pub const DEFAULT_ENABLED_TOOL_IDS: &[&str] = &[
    "file_read",
    "file_write",
    "glob",
    "grep",
    "apply_patch",
    "bash",
    "bash_wait",
    "bash_cancel",
    "pdf_read",
    "http_request",
    "screenshot",
    COMPUTER_CONTROL_TOOL_ID,
    "AgentTool",
    "create_thread",
    "fork_thread",
    "list_threads",
    "read_thread",
    "send_message_to_thread",
    "read_task_board",
    "manage_task_board",
    "move_workflow_step",
    "set_thread_title",
    "set_thread_pinned",
    "set_thread_archived",
    "wait_threads",
    "skill",
    "batch",
    "AskUserQuestion",
    "Browser",
    "BrowserOpen",
    "Config",
    "tool_search",
    "TodoRead",
    "TodoWrite",
    "WebSearch",
    "file_edit",
    "image_asset_read",
    "Sleep",
    "McpStatus",
    "browser",
    "browser_open",
    "web_search",
    "websearch",
    "web_search_tool",
    "edit",
    "sleep",
    "mcp_status",
];

const BUILTIN_REQUIRED_TOOL_ALIASES: &[&str] =
    &["read", "write", "edit", "shell", "question", "todoread", "todowrite"];

pub fn is_builtin_required_tool_id(tool_id: &str) -> bool {
    BUILTIN_REQUIRED_TOOL_IDS.contains(&tool_id) || BUILTIN_REQUIRED_TOOL_ALIASES.contains(&tool_id)
}

pub fn is_required_in_restricted_request(tool_id: &str) -> bool {
    !matches!(tool_id, "tool_search" | "batch") && is_builtin_required_tool_id(tool_id)
}

pub fn is_mcp_dynamic_tool_id(tool_id: &str) -> bool {
    let Some(rest) = tool_id.strip_prefix("mcp__") else {
        return false;
    };
    let mut parts = rest.split("__");
    match (parts.next(), parts.next()) {
        (Some(server), Some(tool)) => {
            !server.is_empty() && !tool.is_empty() && parts.all(|part| !part.is_empty())
        }
        _ => false,
    }
}
