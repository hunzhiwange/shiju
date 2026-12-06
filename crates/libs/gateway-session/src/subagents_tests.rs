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
fn subagent_transcript_and_controls_require_scoped_child_sessions() {
    let parent = session("parent", None, false);
    let mut other_workspace = session("outside", Some("parent"), true);
    other_workspace.directory = "/project/different-worktree".to_owned();
    let mut workflow = session("workflow", Some("parent"), false);
    workflow.slug = Info::plan_run_slug(&workflow.slug);
    let mut other_workflow = session("other-workflow", Some("different-parent"), false);
    other_workflow.slug = Info::plan_run_slug(&other_workflow.slug);
    let sessions = [
        session("child", Some("parent"), true),
        session("descendant", Some("child"), true),
        session("fork", Some("parent"), false),
        session("under-fork", Some("fork"), true),
        session("different-parent", None, false),
        session("other-tree", Some("different-parent"), true),
        session("cycle-one", Some("cycle-two"), true),
        session("cycle-two", Some("cycle-one"), true),
        other_workspace,
        workflow,
        other_workflow,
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
        let info = resolve_descendant(&parent, id, SubagentAccess::AgentTool, load)
            .expect("authorized native lineage")
            .expect("native descendant");
        assert_eq!(info.id, id);
        assert_eq!(info.parent_id.as_deref(), Some(immediate_parent));
    }
    for id in ["parent", "fork", "under-fork", "other-tree", "cycle-one"] {
        assert!(
            resolve_descendant(&parent, id, SubagentAccess::Conversation, load)
                .expect("invalid ancestry")
                .is_none()
        );
    }
    for id in ["outside", "missing"] {
        assert!(resolve_descendant(&parent, id, SubagentAccess::Conversation, load).is_err());
    }
    assert!(
        resolve_descendant(&parent, "workflow", SubagentAccess::Conversation, load)
            .expect("authorized workflow ancestry")
            .is_some_and(|info| info.is_plan_run())
    );
    assert!(
        resolve_descendant(&parent, "workflow", SubagentAccess::AgentTool, load)
            .expect("workflow controls are restricted")
            .is_none()
    );
    assert!(
        resolve_descendant(&parent, "other-workflow", SubagentAccess::Conversation, load)
            .expect("workflow in a different conversation")
            .is_none()
    );
}

#[test]
fn live_subagent_summary_uses_runtime_start_and_terminal_times() {
    let child = session("child", Some("parent"), true);
    let reserved = summarize(&child, None, None);
    assert_eq!(reserved.status, GatewaySubagentStatus::Unknown);
    assert!(reserved.initializing);

    let mut published = child.clone();
    published.clear_first_response_pending();
    assert!(!summarize(&published, None, None).initializing);

    let coordinator = session_engine::child_agent::coordinator::ChildAgentCoordinator::new(8);
    coordinator.register("parent", "child", "worker", "Inspect the results").unwrap();
    let snapshot = || coordinator.snapshots("parent", &[]).unwrap().pop();
    let queued = summarize(&child, snapshot(), None);
    assert_eq!(queued.status, GatewaySubagentStatus::Queued);
    assert!(!queued.initializing);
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
fn stored_subagent_outcomes_restore_without_a_measured_interval() {
    let child = session("child", Some("parent"), true);
    for (finish_reason, expected) in [
        (Some(COLLECTED_CHILD_SUCCEEDED), GatewaySubagentStatus::Succeeded),
        (Some("error"), GatewaySubagentStatus::Failed),
        (Some("cancelled"), GatewaySubagentStatus::Cancelled),
        (None, GatewaySubagentStatus::Unknown),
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
        assert!(!restored.initializing);
        assert_eq!(restored.updated_at_ms, 20);
        assert_eq!(restored.started_at_ms, None);
        assert_eq!(restored.finished_at_ms, None);
        assert_eq!(restored.turn, None);
        assert!(!restored.can_followup);
        assert!(!restored.can_interrupt);
    }
}

#[test]
fn stored_planning_completion_has_no_dependency_on_model_turn_metadata() {
    let mut planning = session("task-plan", Some("parent"), false);
    planning.slug = Info::plan_run_slug(&planning.slug);
    let stored = ChatSession {
        id: planning.id.clone(),
        title: "Planning".into(),
        messages: Vec::new(),
        message_ids: Vec::new(),
        calls: Vec::new(),
        steps: vec![serde_json::from_value(serde_json::json!({
            "index": 0,
            "started_ms": 20,
            "finished_ms": 30,
            "finish_reason": PLAN_RUN_PLANNING_SUCCEEDED,
        })).unwrap()],
        created_ms: 10,
        updated_ms: 30,
    };
    let summary = summarize(&planning, None, Some(&stored));
    assert_eq!(summary.status, GatewaySubagentStatus::Succeeded);
    assert_eq!(summary.started_at_ms, Some(20));
    assert_eq!(summary.finished_at_ms, Some(30));
}

#[test]
fn only_completed_planning_events_recover_legacy_planning_sessions() {
    let event = |role, event_type, status, session_id: &str| ChatMessage {
        role,
        content: format!("tool workflow_node\n{}\n", serde_json::json!({
            "tool_call_id": "plan-run-task-planning",
            "status": status,
            "metadata": {
                "plan_run": true,
                "event_type": event_type,
                "task_id": "task",
                "session_id": session_id,
            },
        })),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    };
    let history = [
        event(ChatRole::User, "plan_created", "completed", "user-plan"),
        event(ChatRole::Assistant, "plan_created", "error", "failed-plan"),
        event(ChatRole::Assistant, "planning_started", "running", "running-plan"),
        event(ChatRole::Assistant, "plan_created", "completed", "task-plan"),
    ];
    assert_eq!(completed_planning_sessions(&history).collect::<Vec<_>>(), ["task-plan"]);
}
