use std::{fs, path::Path};

use serde_json::{Value, json};

#[test]
fn cursor_bound_skill_arguments_resolve_inside_isolated_workspace() {
    let fixture = include_bytes!("../fixtures/acp-model-connections/macos/cursor.json");
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("Cursor 工具");
    let rendered = super::prepare(fixture, &workspace).unwrap();
    super::super::parse_card(&rendered, "macos", "cursor").expect("Cursor fixture schema");
    let fixture: Value = serde_json::from_slice(&rendered).unwrap();
    let arm = &fixture["hosts"]["aarch64-apple-darwin"];
    let first_turn = &arm["scenario"]["cases"][0]["expected"]["turns"][0];
    let call = &first_turn["requests"][0]["frames"][0]["choices"][0]["delta"]["tool_calls"][0];
    let function = &call["function"];
    let args: Value = serde_json::from_str(function["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(function["name"], "read");
    let probe = workspace.join(".cursor/skills/cursor-bound-probe/probe.txt");
    assert_eq!(args, json!({ "path": probe }));
    assert_eq!(
        fs::read_to_string(Path::new(args["path"].as_str().unwrap())).unwrap(),
        "CURSOR_BOUND_TOOL_RESULT\n"
    );
    assert_eq!(first_turn["requests"][1]["chat_tool_result"]["call_id"], call["id"]);
}
