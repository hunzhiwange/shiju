use crate::processor_events::StreamEvent;
use crate::runner_host::RunnerHost;
use todo_types as todo;
use tool_assembly::runtime::ToolRuntimeContext;

pub fn has_incomplete_todos(session: &str) -> bool {
    count_incomplete_todos(session) > 0
}

pub(crate) fn count_incomplete_todos(session: &str) -> usize {
    read_todos_or_empty(session).iter().filter(|todo| is_open(todo)).count()
}

fn is_open(todo: &todo::Todo) -> bool {
    !matches!(todo.status.as_str(), "completed" | "cancelled")
}

pub fn read_todos_or_empty(session: &str) -> Vec<todo::Todo> {
    let Ok(raw) = tool_services::todo::read_for_session(session) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<todo::Todo>>(raw.trim()).unwrap_or_default()
}

pub fn build_todo_status_patches(
    items: &[todo::Todo],
    target_status: &str,
    only_first_incomplete: bool,
) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = Vec::new();
    for t in items {
        if !is_open(t) {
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

pub fn maybe_mark_todo_in_progress<H: RunnerHost>(
    session: &mut crate::session_memory::Session,
    ctx: &ToolRuntimeContext<H::CtxHost>,
    tool_state: &mut crate::runner_types::ToolSessionState,
) {
    let items = read_todos_or_empty(&ctx.session);
    if items.iter().any(|todo| todo.status == "in_progress") {
        return;
    }
    let patches = build_todo_status_patches(&items, "in_progress", true);
    if patches.is_empty() {
        return;
    }
    let input = serde_json::json!({ "todos": patches, "merge": true }).to_string();
    let mut noop = |_ev: StreamEvent| true;
    let _ = crate::tools_exec::run_tool_and_record::<H::CtxHost>(session, "todowrite", &input, ctx, false, &mut noop, tool_state);
}

#[cfg(test)]
#[path = "runner_todos_tests.rs"]
mod tests;
