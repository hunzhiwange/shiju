use super::*;
use crate::tool_search::ToolDiscoverySession;
use serde_json::json;

fn spec(id: &str) -> ToolSpec {
    ToolSpec::new(id, id, json!({"type": "object"}))
}

fn role(key: &str) -> TurnToolExposure {
    TurnToolExposure {
        agent: Some(config_agent::builtin_agent_spec(key).unwrap()),
        ..Default::default()
    }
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
    let turn = TurnToolExposure { pdf: true, ..role(config_agent::SHIJU_BUTLER_AGENT_KEY) };
    let specs = turn.apply(vec![hidden, client]);
    assert_eq!(specs[0].exposure, ToolExposure::Hidden);
    assert_eq!(specs[1].exposure, ToolExposure::Deferred);
}

#[test]
fn denied_search_falls_back_only_to_available_tools() {
    let turn = TurnToolExposure { search_denied: true, delegated: true, ..Default::default() };
    assert_eq!(
        first(turn, &["tool_search", "cron_list", "manage_task_board"]),
        ["cron_list"]
    );
}

#[test]
fn general_sessions_discover_optional_integrations_without_loading_them_together() {
    for key in ["main", SHIJU_NATIVE_AGENT_KEY] {
        let specs = [
            "tool_search",
            "batch",
            "file_read",
            "WebSearch",
            "WebFetch",
            "Browser",
            "BrowserOpen",
            "http_request",
            "computer_control",
            "media_submit",
            "media_status",
            "schedule",
            "cron_list",
        ]
        .map(spec);
        let session = ToolDiscoverySession::new(role(key).apply(specs.to_vec()));
        let visible =
            || session.exposed_specs().into_iter().map(|spec| spec.id).collect::<Vec<_>>();
        assert_eq!(visible(), ["batch", "file_read", "tool_search"]);
        session.search(json!({"query":"联网搜索、读取网页"})).unwrap();
        assert_eq!(visible(), ["WebFetch", "WebSearch", "batch", "file_read", "tool_search"]);
        assert!(session.authorizes("computer_control"));
        assert!(!session.authorizes("cron_add"));
    }
}

#[test]
fn focused_roles_prioritize_their_own_tools_in_a_shared_catalog() {
    let ids = [
        "file_read",
        "glob",
        "grep",
        "file_write",
        "file_edit",
        "apply_patch",
        "bash",
        "bash_wait",
        "bash_cancel",
        "skill",
        "TodoWrite",
        "WebSearch",
        "WebFetch",
        "pdf_read",
        "tool_search",
        "computer_control",
    ];
    let general = first(role("main"), &ids);
    for key in ["reviewer", "explore", "coder"] {
        assert_eq!(first(role(key), &ids), general, "{key}");
    }
    let mut research = general;
    research.extend(["WebFetch", "WebSearch", "pdf_read"].map(String::from));
    research.sort();
    assert_eq!(first(role("researcher"), &ids), research);
    for key in ["office-ppt", "office-excel", "office-pdf", "mermaid-diagrams"] {
        let mut expected = vec!["bash", "bash_cancel", "bash_wait", "file_read", "glob"];
        if key == "office-pdf" {
            expected.push("pdf_read");
        }
        expected.extend(["skill", "tool_search"]);
        assert_eq!(first(role(key), &ids), expected, "{key}");
    }
    assert_eq!(
        first(role("task-plan-master"), &ids),
        [
            "bash",
            "bash_cancel",
            "bash_wait",
            "file_edit",
            "file_read",
            "file_write",
            "glob",
            "grep",
            "skill",
            "tool_search"
        ]
    );
}

#[test]
fn butler_keeps_configuration_and_scheduling_but_can_discover_code_tools() {
    let ids = [
        "Config",
        "McpStatus",
        "cron_list",
        "schedule",
        "file_read",
        "bash",
        "file_edit",
        "tool_search",
    ];
    let session = ToolDiscoverySession::new(
        role(config_agent::SHIJU_BUTLER_AGENT_KEY).apply(ids.map(spec).to_vec()),
    );
    assert_eq!(
        session.exposed_specs().into_iter().map(|spec| spec.id).collect::<Vec<_>>(),
        ["Config", "McpStatus", "cron_list", "file_read", "schedule", "tool_search"]
    );
    session.search(json!({"query":"bash,file_edit"})).unwrap();
    assert_eq!(session.exposed_specs().len(), ids.len());
}

#[test]
fn role_priorities_respect_missing_search_and_current_media_requests() {
    let ids = ["media_submit", "media_status", "tool_search", "cron_list"];
    assert_eq!(
        first(role("main").with_media_operation(true), &ids),
        ["media_status", "media_submit", "tool_search"]
    );
    let denied = TurnToolExposure { search_denied: true, ..role("office-pdf") };
    assert_eq!(first(denied, &["tool_search", "grep", "file_read"]), ["file_read", "grep"]);
    assert_eq!(
        first(role("reviewer"), &["file_read", "glob", "grep"]),
        ["file_read", "glob", "grep"]
    );
}

#[test]
fn note_tools_are_deferred_by_default_and_exposed_when_selected_or_searched() {
    let specs = ["tool_search", "file_read", "memo_create", "sticky_create"].map(spec);
    let session = ToolDiscoverySession::new(role("main").apply(specs.to_vec()));
    let visible = || session.exposed_specs().into_iter().map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(visible(), ["file_read", "tool_search"]);
    session.search(json!({"query": "备忘录 便笺"})).unwrap();
    assert_eq!(visible(), ["file_read", "memo_create", "sticky_create", "tool_search"]);

    let query = "保存总结\n\n<session_control_selection>\n工具：memo_create\n</session_control_selection>";
    let selected = TurnToolExposure {
        selected_tools: session_selected_tools(query),
        ..role("main")
    };
    assert_eq!(
        first(selected, &["tool_search", "file_read", "memo_create", "sticky_create"]),
        ["file_read", "memo_create", "tool_search"]
    );
}

#[test]
fn manual_selection_loads_deferred_tools_without_overriding_hidden_or_denied_tools() {
    let query = "<session_control_selection>\n工具：pdf_read, mcp__docs__get，Config, batch\n</session_control_selection>";
    let turn = TurnToolExposure {
        selected_tools: session_selected_tools(query),
        batch_denied: true,
        ..role("main")
    };
    let mut mcp = spec("mcp__docs__get");
    mcp.source = ToolSource::Mcp;
    mcp.exposure = ToolExposure::DeferredModelOnly;
    let mut hidden = spec("Config");
    hidden.exposure = ToolExposure::Hidden;
    let specs = turn.apply(vec![spec("pdf_read"), mcp, hidden, spec("batch"), spec("screenshot")]);
    assert_eq!(specs.len(), 4);
    assert_eq!(specs[0].exposure, ToolExposure::Direct);
    assert_eq!(specs[1].exposure, ToolExposure::DirectModelOnly);
    assert_eq!(specs[2].exposure, ToolExposure::Hidden);
    assert_eq!(specs[3].exposure, ToolExposure::Deferred);
}
