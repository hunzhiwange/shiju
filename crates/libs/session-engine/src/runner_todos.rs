use todo_types as todo;
use tool_assembly::runtime::{RuntimeHost, ToolRuntimeContext};

pub fn has_incomplete_todos(session: &str) -> bool {
    read_todos_or_empty(session)
        .iter()
        .any(|todo| !matches!(todo.status.as_str(), "completed" | "cancelled"))
}

pub fn read_todos_or_empty(session: &str) -> Vec<todo::Todo> {
    tool_services::todo::read_session_todos(session)
}

pub fn build_todo_status_patches(
    items: &[todo::Todo],
    target_status: &str,
    only_first_incomplete: bool,
) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = Vec::new();
    for t in items {
        if !matches!(t.status.as_str(), "pending" | "in_progress") {
            continue;
        }
        if t.status == target_status {
            if only_first_incomplete {
                break;
            }
            continue;
        }
        out.push(serde_json::json!({ "id": t.id, "status": target_status }));
        if only_first_incomplete {
            break;
        }
    }
    out
}

pub(crate) fn current_todos<H: RuntimeHost>(ctx: &ToolRuntimeContext<H>) -> Vec<todo::Todo> {
    // Use the same project as the scoped TodoRead/TodoWrite tools, including worktrees.
    let workspace = ctx
        .tool_use_context()
        .workspace_root()
        .or_else(|| ctx.root.as_ref().map(std::path::PathBuf::from))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let scope = H::project_scope(&workspace);
    tool_services::todo::read_session_todos_scoped(&ctx.session, scope.as_deref())
}

pub fn has_active_todo<H: RuntimeHost>(
    ctx: &ToolRuntimeContext<H>,
    tool_state: &crate::runner_types::ToolSessionState,
) -> bool {
    tool_state.todo_written && current_todos(ctx).iter().any(|todo| todo.status == "in_progress")
}

#[cfg(test)]
#[path = "runner_todos_tests.rs"]
mod tests;
