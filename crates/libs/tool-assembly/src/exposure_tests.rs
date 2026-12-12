use super::*;
use crate::tool_search::ToolDiscoverySession;
use serde_json::json;

fn spec(id: &str) -> ToolSpec {
    ToolSpec::new(id, id, json!({"type": "object"}))
}

fn first(turn: TurnToolExposure, ids: &[&str]) -> Vec<String> {
    let specs = ids.iter().map(|id| spec(id)).collect();
    ToolDiscoverySession::new(turn.apply(specs))
        .exposed_specs()
        .into_iter()
        .map(|spec| spec.id)
        .collect()
}

#[test]
fn scheduler_can_read_board_but_only_authorized_steps_can_move() {
    let ids = ["read_task_board", "manage_task_board", "move_workflow_step", "tool_search"];
    let scheduled = TurnToolExposure { scheduled: true, ..Default::default() };
    assert_eq!(first(scheduled, &ids), ["read_task_board"]);
    let finalizing = TurnToolExposure { scheduled: true, can_move: true, ..Default::default() };
    assert_eq!(first(finalizing, &ids), ["move_workflow_step", "read_task_board"]);
    let reply = TurnToolExposure {
        scheduled: true,
        can_move: true,
        task_reply: true,
        ..Default::default()
    };
    assert_eq!(first(reply, &ids), ["read_task_board"]);
}

#[test]
fn context_does_not_override_hidden_or_client_tools() {
    let mut hidden = spec("Config");
    hidden.exposure = ToolExposure::Hidden;
    let mut client = spec("pdf_read");
    client.source = ToolSource::Client;
    client.exposure = ToolExposure::Deferred;
    let turn = TurnToolExposure { butler: true, pdf: true, ..Default::default() };
    let specs = turn.apply(vec![hidden, client]);
    assert_eq!(specs[0].exposure, ToolExposure::Hidden);
    assert_eq!(specs[1].exposure, ToolExposure::Deferred);
}

#[test]
fn denied_search_falls_back_only_to_available_tools() {
    let turn = TurnToolExposure { search_denied: true, delegated: true, ..Default::default() };
    assert_eq!(
        first(turn, &["tool_search", "memory_recall", "manage_task_board"]),
        ["memory_recall"]
    );
}
