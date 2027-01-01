use crate::app::agent::session::session::Session;
use crate::app::agent::tools::ToolRuntimeContext;
use session_engine::runner_todos::has_active_todo;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SESSION: AtomicU64 = AtomicU64::new(0);

fn ctx() -> ToolRuntimeContext {
    let id = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
    ToolRuntimeContext::new(format!("todos-{}-{id}", std::process::id()), None)
}

fn write(ctx: &ToolRuntimeContext, state: &mut super::ToolSessionState, input: &str) {
    super::tools_exec::run_tool_and_record(
        &mut Session::new(ctx.session.clone()),
        "todowrite",
        input,
        ctx,
        false,
        &mut |_| true,
        state,
    )
    .expect("todo result");
}

#[test]
fn pending_and_blocked_steps_only_run_after_an_explicit_start() {
    let ctx = ctx();
    let mut state = super::ToolSessionState::default();
    write(
        &ctx,
        &mut state,
        r#"{"todos":[{"id":1,"content":"prepare"},{"id":2,"content":"ship","status":"blocked"}]}"#,
    );
    assert!(state.todo_written);
    assert!(!has_active_todo(&ctx, &state));

    write(&ctx, &mut state, r#"{"merge":true,"todos":[{"id":2,"status":"in_progress"}]}"#);
    assert!(has_active_todo(&ctx, &state));
    write(&ctx, &mut state, r#"{"merge":true,"todos":[{"id":2,"status":"blocked"}]}"#);
    assert!(!has_active_todo(&ctx, &state));

    let result = crate::tools::execute_tool_call("todoread", "{}", &ctx).expect("read todos");
    assert_eq!(result.data["todos"][0]["status"], "pending");
    assert_eq!(result.data["todos"][1]["status"], "blocked");
}

#[test]
fn reading_an_old_plan_does_not_start_it_in_a_new_turn() {
    let ctx = ctx();
    let mut first = super::ToolSessionState::default();
    write(&ctx, &mut first, r#"{"todos":[{"content":"deploy","status":"in_progress"}]}"#);
    assert!(has_active_todo(&ctx, &first));

    let mut next = super::ToolSessionState::default();
    super::tools_exec::run_tool_and_record(
        &mut Session::new(ctx.session.clone()),
        "todoread",
        "{}",
        &ctx,
        false,
        &mut |_| true,
        &mut next,
    )
    .expect("read old plan");
    assert!(!has_active_todo(&ctx, &next));
    write(&ctx, &mut next, r#"{"merge":true,"todos":[{"id":9,"status":"completed"}]}"#);
    assert!(!next.todo_written);
    assert!(!has_active_todo(&ctx, &next));
}

#[test]
fn a_new_turn_can_repeat_completed_steps_without_starting_new_ones() {
    let ctx = ctx();
    let mut first = super::ToolSessionState { non_todo_tool_runs: 1, ..Default::default() };
    write(&ctx, &mut first, r#"{"todos":[{"id":1,"content":"build","status":"completed"}]}"#);
    let mut next = super::ToolSessionState::default();
    write(
        &ctx,
        &mut next,
        r#"{"todos":[{"id":1,"content":"publish","status":"completed"},{"id":2,"content":"build","status":"completed"}]}"#,
    );
    let result = crate::tools::execute_tool_call("todoread", "{}", &ctx).expect("read replan");
    assert_eq!(result.data["todos"][0]["status"], "pending");
    assert_eq!(result.data["todos"][1]["status"], "completed");
    assert!(!has_active_todo(&ctx, &next));
}
