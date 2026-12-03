use super::*;

fn session(id: &str, parent_id: Option<&str>, is_subagent: bool) -> Info {
    let mut info = Info {
        id: id.to_owned(),
        slug: id.to_owned(),
        project_id: "project".to_owned(),
        directory: "/project/worktree".to_owned(),
        parent_id: parent_id.map(str::to_owned),
        summary: None,
        share: None,
        title: id.to_owned(),
        version: String::new(),
        time: session_info::TimeInfo { created: 10, updated: 10, compacting: None, archived: None },
        permission: None,
        revert: None,
        fork_execution_started: None,
    };
    if is_subagent {
        info.mark_agent_tool();
        info.mark_first_response_pending();
    }
    info
}

#[test]
fn subagent_transcript_requires_a_same_scope_native_agent_tool_lineage() {
    let parent = session("parent", None, false);
    let mut other_workspace = session("outside", Some("parent"), true);
    other_workspace.directory = "/project/different-worktree".to_owned();
    let sessions = [
        session("child", Some("parent"), true),
        session("descendant", Some("child"), true),
        session("fork", Some("parent"), false),
        session("under-fork", Some("fork"), true),
        session("other-tree", Some("different-parent"), true),
        session("cycle-one", Some("cycle-two"), true),
        session("cycle-two", Some("cycle-one"), true),
        other_workspace,
    ];
    let load = |id: &str| {
        sessions
            .iter()
            .find(|info| {
                info.id == id && in_scope(info, &parent.project_id, Path::new(&parent.directory))
            })
            .cloned()
            .ok_or_else(|| ApiError::not_found("session not found in this workspace"))
    };

    for (id, immediate_parent) in [("child", "parent"), ("descendant", "child")] {
        let info = resolve_descendant(&parent, id, load)
            .expect("authorized native lineage")
            .expect("native descendant");
        assert_eq!(info.id, id);
        assert_eq!(info.parent_id.as_deref(), Some(immediate_parent));
    }
    for id in ["parent", "fork", "under-fork", "cycle-one"] {
        assert!(resolve_descendant(&parent, id, load).expect("invalid ancestry").is_none());
    }
    for id in ["other-tree", "outside", "missing"] {
        assert!(resolve_descendant(&parent, id, load).is_err());
    }
}

#[test]
fn live_subagent_summary_uses_runtime_start_and_terminal_times() {
    let child = session("child", Some("parent"), true);
    let coordinator = session_engine::child_agent::coordinator::ChildAgentCoordinator::new(8);
    coordinator.register("parent", "child", "worker", "Inspect the results").unwrap();
    let snapshot = || coordinator.snapshots("parent", &[]).unwrap().pop();
    let queued = summarize(&child, snapshot(), None);
    assert_eq!(queued.status, GatewaySubagentStatus::Queued);
    assert_eq!(queued.started_at_ms, None);
    assert_eq!(queued.finished_at_ms, None);

    coordinator.mark_running("parent", "child").unwrap();
    let running = summarize(&child, snapshot(), None);
    assert_eq!(running.status, GatewaySubagentStatus::Running);
    assert!(running.started_at_ms.is_some());
    assert_eq!(running.finished_at_ms, None);
    assert_eq!(running.turn, snapshot().map(|task| task.turn));

    coordinator.mark_succeeded("parent", "child", "results").unwrap();
    let finished = summarize(&child, snapshot(), None);
    assert_eq!(finished.status, GatewaySubagentStatus::Succeeded);
    assert_eq!(finished.started_at_ms, running.started_at_ms);
    assert_eq!(finished.finished_at_ms, Some(finished.updated_at_ms));
}

#[test]
fn stored_collected_outcomes_restore_without_a_measured_interval() {
    let child = session("child", Some("parent"), true);
    for (finish_reason, expected) in [
        (COLLECTED_CHILD_SUCCEEDED, GatewaySubagentStatus::Succeeded),
        ("error", GatewaySubagentStatus::Failed),
        ("cancelled", GatewaySubagentStatus::Cancelled),
    ] {
        let session = ChatSession {
            id: child.id.clone(),
            title: child.title.clone(),
            messages: vec![ChatMessage {
                role: ChatRole::Assistant,
                content: "collected result".to_owned(),
                model: None,
                think_timing: Vec::new(),
                processing_timing: None,
            }],
            message_ids: vec![Some("assistant".to_owned())],
            calls: Vec::new(),
            steps: vec![
                serde_json::from_value(serde_json::json!({
                    "index": 0,
                    "turn_id": "assistant",
                    "started_ms": 20,
                    "finish_reason": finish_reason,
                }))
                .expect("terminal checkpoint"),
            ],
            created_ms: 10,
            updated_ms: 20,
        };
        let restored = summarize(&child, None, Some(&session));
        assert_eq!(restored.status, expected);
        assert_eq!(restored.updated_at_ms, 20);
        assert_eq!(restored.started_at_ms, None);
        assert_eq!(restored.finished_at_ms, None);
        assert_eq!(restored.turn, None);
        assert!(!restored.can_followup);
        assert!(!restored.can_interrupt);
    }
}
