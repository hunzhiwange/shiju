use crate::processor_events::StreamEvent;

use tool_types::todo_ids::{TODO_WRITE_TOOL_ID, is_todo_write_tool_id};
use std::collections::HashSet;

pub trait PlanningHost {
    type Context;
    type State;
    fn run_tool_and_record(session: &mut crate::session_memory::Session, name: &str, input: &str, ctx: &Self::Context, emit: bool, on_event: &mut dyn FnMut(StreamEvent) -> bool, state: &mut Self::State);
}

pub fn ingest_planning_answer_todowrite_only<H: PlanningHost>(
    session: &mut crate::session_memory::Session,
    answer: &str,
    ctx: &H::Context,
    allowed_tools: &HashSet<String>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    tool_state: &mut H::State,
) -> bool {
    let lines: Vec<&str> = answer.lines().collect();

    let mut i = 0usize;

    let mut ran_todowrite = false;

    while i < lines.len() {
        if let Some((name, input, consumed)) = crate::tool_parsing::parse_tool_at(&lines, i, allowed_tools)
        {
            if is_todo_write_tool_id(&name) {
                ran_todowrite = true;

                let call = if input.trim().is_empty() {
                    format!("/{}", name)
                } else {
                    format!("/{} {}", name, input.trim())
                };

                session.push(crate::session_memory::Role::Assistant, call);

                let mut forward_event = |event| on_event(event);
                H::run_tool_and_record(
                    session,
                    &name,
                    &input,
                    ctx,
                    true,
                    &mut forward_event,
                    tool_state,
                );
            }

            i += consumed;
            continue;
        }
        i += 1;
    }

    if !ran_todowrite && allowed_tools.iter().any(|name| is_todo_write_tool_id(name))
        && let Some(input) = build_todowrite_from_text(answer) {
            session.push(crate::session_memory::Role::Assistant, format!("/{TODO_WRITE_TOOL_ID}"));

            let mut forward_event = |event| on_event(event);
            H::run_tool_and_record(
                session,
                TODO_WRITE_TOOL_ID,
                &input,
                ctx,
                true,
                &mut forward_event,
                tool_state,
            );
            ran_todowrite = true;
        }

    ran_todowrite
}

pub fn build_todowrite_from_text(answer: &str) -> Option<String> {
    let mut in_code = false;

    let mut items: Vec<String> = Vec::new();

    let mut seen = std::collections::HashSet::<String>::new();

    for raw in answer.lines() {
        let mut line = raw.trim();

        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }

        if in_code {
            continue;
        }

        if let Some(rest) = line.strip_prefix("- [ ]") {
            line = rest.trim();
        } else if let Some(rest) = line.strip_prefix("- [x]") {
            line = rest.trim();
        } else if let Some(rest) = line.strip_prefix("- [X]") {
            line = rest.trim();
        }

        line = line.strip_prefix('-').or_else(|| line.strip_prefix('*')).unwrap_or(line).trim();

        if let Some(dot) = line.find('.') {
            let (head, tail) = line.split_at(dot);
            if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
                line = tail.trim_start_matches('.').trim();
            }
        }

        if let Some(paren) = line.find(')') {
            let (head, tail) = line.split_at(paren);
            if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
                line = tail.trim_start_matches(')').trim();
            }
        }

        if line.is_empty() || line.starts_with('/') {
            continue;
        }

        if line.len() < 2 {
            continue;
        }

        let normalized = line.split_whitespace().collect::<Vec<_>>().join(" ");

        let key = normalized.to_lowercase();

        if !seen.insert(key) {
            continue;
        }

        items.push(normalized);

        if items.len() >= 12 {
            break;
        }
    }

    if items.is_empty() {
        return None;
    }

    let todos = items
        .into_iter()
        .enumerate()
        .map(|(i, content)| {
            serde_json::json!({
                "id": (i + 1).to_string(),
                "content": content,
                "status": "pending",
                "priority": "medium",
            })
        })
        .collect::<Vec<_>>();

    Some(serde_json::json!({ "todos": todos, "merge": false }).to_string())
}

#[cfg(test)]
#[path = "planning_tests.rs"]
mod planning_tests;
