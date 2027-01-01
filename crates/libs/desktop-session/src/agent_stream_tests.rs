const SOURCE: &str = concat!(include_str!("agent_stream.rs"), include_str!("agent_stream/reconnect.rs"), include_str!("agent_stream/workflow.rs"), include_str!("agent_stream/plan_run.rs"));

const _: () = assert!(
    super::PLAN_RUN_DELTA_FLUSH_INTERVAL.as_secs() == 10
        && super::PLAN_RUN_DELTA_FLUSH_INTERVAL.subsec_nanos() == 0
);

fn source_declares_symbol(name: &str) -> bool {
    let needles = [
        format!("fn {name}"),
        format!("pub fn {name}"),
        format!("struct {name}"),
        format!("pub struct {name}"),
        format!("enum {name}"),
        format!("pub enum {name}"),
        format!("type {name}"),
        format!("pub type {name}"),
        format!("const {name}"),
        format!("pub const {name}"),
        format!("static {name}"),
        format!("pub static {name}"),
        format!("impl {name}"),
    ];

    needles.iter().any(|needle| SOURCE.contains(needle))
}

#[test]
fn agent_stream_tests_keeps_planned_coverage_targets() {
    for name in [
        "agent_stream",
        "gateway_agent_stream",
        "parse_usage",
        "temporary_workflow_yaml",
        "workflow_mode_yaml",
        "stream_workflow_chat_messages",
    ] {
        assert!(source_declares_symbol(name), "expected source to declare coverage target {name}");
    }
}

#[test]
fn plan_run_delta_buffer_coalesces_before_ui_dispatch() {
    use std::time::Duration;

    let mut buffer = super::PlanRunDeltaBuffer::default();
    let mut dispatched = Vec::new();
    let mut send = |batch: &super::PlanRunDeltaBatch| {
        dispatched.push(batch.clone());
        Ok::<(), ()>(())
    };
    let inputs = [
        (0, "session-a", "你", 1),
        (10, "session-a", "好", 2),
        (20, "session-b", "B1", 3),
        (30, "session-b", "B2", 4),
        (40, "session-a", "!", 5),
        (300, "session-a", "done", 6),
    ];

    for (millis, session_id, delta, event_id) in inputs {
        buffer
            .push_delta(session_id, delta, event_id, Duration::from_millis(millis), &mut send)
            .expect("delta dispatch");
    }
    buffer.flush(&mut send).expect("final flush");

    assert!(dispatched.len() < inputs.len());
    assert_eq!(
        dispatched
            .iter()
            .map(|batch| (batch.session_id.as_str(), batch.delta.as_str()))
            .collect::<Vec<_>>(),
        vec![("session-a", "你好"), ("session-b", "B1B2"), ("session-a", "!done")]
    );
    assert_eq!(
        dispatched.iter().map(|batch| batch.delta.as_str()).collect::<String>(),
        inputs.iter().map(|(_, _, delta, _)| *delta).collect::<String>()
    );
    assert_eq!(dispatched[0].event_count, 2);
    assert_eq!(dispatched[0].first_event_id, 1);
    assert_eq!(dispatched[0].last_event_id, 2);

    let mut window_buffer = super::PlanRunDeltaBuffer::default();
    let mut window_batches = Vec::new();
    window_buffer
        .push_delta("session-a", &"x".repeat(360), 7, Duration::ZERO, &mut |batch| {
            window_batches.push(batch.clone());
            Ok::<(), ()>(())
        })
        .expect("buffer former soft threshold");
    assert!(window_batches.is_empty(), "360 characters must not flush early");
    window_buffer
        .push_delta("session-a", "y", 8, Duration::from_millis(9_999), &mut |batch| {
            window_batches.push(batch.clone());
            Ok::<(), ()>(())
        })
        .expect("buffer before ten-second window");
    assert!(window_batches.is_empty(), "9.999 seconds must not flush");
    window_buffer
        .push_delta("session-a", "界", 9, Duration::from_secs(10), &mut |batch| {
            window_batches.push(batch.clone());
            Ok::<(), ()>(())
        })
        .expect("flush at ten-second window");
    assert_eq!(window_batches.len(), 1);
    assert_eq!(window_batches[0].delta, format!("{}y", "x".repeat(360)));
    assert_eq!(window_batches[0].event_count, 2);
    assert_eq!(window_batches[0].first_event_id, 7);
    assert_eq!(window_batches[0].last_event_id, 8);
    assert_eq!(window_batches[0].cursor_event_id, Some(8));
    window_buffer
        .flush(&mut |batch| {
            window_batches.push(batch.clone());
            Ok::<(), ()>(())
        })
        .expect("flush boundary remainder");
    assert_eq!(
        window_batches.iter().map(|batch| batch.delta.as_str()).collect::<String>(),
        format!("{}y界", "x".repeat(360))
    );

    let mut hard_limit_buffer = super::PlanRunDeltaBuffer::default();
    let mut hard_limit_batches = Vec::new();
    let oversized = "z".repeat(super::PLAN_RUN_DELTA_HARD_LIMIT_BYTES + 1);
    hard_limit_buffer
        .push_delta("session-hard-limit", &oversized, 10, Duration::ZERO, &mut |batch| {
            hard_limit_batches.push(batch.clone());
            Ok::<(), ()>(())
        })
        .expect("split oversized delta");
    hard_limit_buffer
        .flush(&mut |batch| {
            hard_limit_batches.push(batch.clone());
            Ok::<(), ()>(())
        })
        .expect("flush oversized remainder");
    assert!(
        hard_limit_batches
            .iter()
            .all(|batch| batch.delta.len() <= super::PLAN_RUN_DELTA_HARD_LIMIT_BYTES)
    );
    assert_eq!(
        hard_limit_batches
            .iter()
            .filter(|batch| batch.first_event_id == 10)
            .map(|batch| batch.delta.as_str())
            .collect::<String>(),
        oversized
    );
}

#[test]
fn plan_run_delta_buffer_flushes_before_lifecycle_event() {
    use std::time::Duration;

    #[derive(Debug, PartialEq, Eq)]
    enum Dispatch {
        Delta(String),
        Lifecycle(&'static str),
    }

    let mut buffer = super::PlanRunDeltaBuffer::default();
    let mut dispatched = Vec::new();
    buffer
        .push_delta("session-a", "partial ", 20, Duration::ZERO, &mut |batch| {
            dispatched.push(Dispatch::Delta(batch.delta.clone()));
            Ok::<(), ()>(())
        })
        .expect("first delta");
    buffer
        .push_delta("session-a", "answer", 21, Duration::from_millis(10), &mut |batch| {
            dispatched.push(Dispatch::Delta(batch.delta.clone()));
            Ok::<(), ()>(())
        })
        .expect("second delta");

    let flushed_cursor = buffer
        .flush(&mut |batch| {
            dispatched.push(Dispatch::Delta(batch.delta.clone()));
            Ok::<(), ()>(())
        })
        .expect("flush before lifecycle");
    dispatched.push(Dispatch::Lifecycle("session_waiting"));

    assert_eq!(flushed_cursor, Some(21));
    assert_eq!(
        dispatched,
        vec![Dispatch::Delta("partial answer".to_string()), Dispatch::Lifecycle("session_waiting")]
    );
}

#[test]
fn plan_run_delta_buffer_preserves_cursor_on_backpressure() {
    use std::time::Duration;

    let mut buffer = super::PlanRunDeltaBuffer::default();
    let mut delivered = Vec::new();
    let mut resume_cursor = None;
    for (event_id, delta) in [(30, "one"), (31, " two")] {
        buffer
            .push_delta(
                "session-a",
                delta,
                event_id,
                Duration::from_millis(event_id),
                &mut |batch| {
                    delivered.push(batch.clone());
                    Ok::<(), &'static str>(())
                },
            )
            .expect("buffer initial delta");
    }
    resume_cursor = buffer
        .flush(&mut |batch| {
            delivered.push(batch.clone());
            Ok::<(), &'static str>(())
        })
        .expect("initial delivery")
        .or(resume_cursor);
    assert_eq!(resume_cursor, Some(31));

    for (event_id, delta) in [(32, "three"), (33, " four")] {
        buffer
            .push_delta(
                "session-a",
                delta,
                event_id,
                Duration::from_millis(event_id),
                &mut |_batch| Err::<(), _>("full"),
            )
            .expect("no threshold flush");
    }
    let failed = buffer.flush(&mut |_batch| Err::<(), _>("full"));
    assert_eq!(failed, Err("full"));
    assert_eq!(resume_cursor, Some(31), "failed delivery must not advance the cursor");
    assert!(buffer.has_pending());

    resume_cursor = buffer
        .flush(&mut |batch| {
            delivered.push(batch.clone());
            Ok::<(), &'static str>(())
        })
        .expect("retry delivery")
        .or(resume_cursor);
    assert_eq!(resume_cursor, Some(33));
    assert_eq!(delivered.last().expect("retried batch").delta, "three four");
    assert!(!buffer.has_pending());
}

#[test]
fn chat_tool_event_keeps_legacy_tool_content() {
    let payload = serde_json::json!({
        "type": "chat.tool",
        "step_index": 3,
        "call_id": "call-1",
        "name": "shell",
        "kind": "start",
        "status": "running",
        "occurred_ms": 99,
        "payload": {"status": "running", "input": "{}"}
    });

    let message = super::chat_tool_message(7, &payload).expect("desktop tool message");
    let super::StreamMessage::AgentToolLifecycle(
        request_id,
        event,
    ) = message
    else {
        panic!("expected dedicated tool lifecycle message");
    };

    assert_eq!(request_id, 7);
    assert_eq!(event.step_index, 3);
    assert_eq!(event.call_id, "call-1");
    let delta = event.legacy_delta();
    let content = delta.strip_prefix("tool shell\n").expect("legacy tool prefix");
    let content = content.strip_suffix('\n').expect("legacy tool trailing newline");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(content).expect("legacy JSON payload"),
        payload["payload"]
    );
}

#[test]
fn compaction_status_event_json_maps_both_lifecycle_phases() {
    for (phase, completed) in [("started", false), ("completed", true)] {
        let payload = serde_json::json!({"type": "chat.compaction", "phase": phase});
        let message = super::chat_compaction_message(7, &payload).expect("compaction message");
        let
            super::StreamMessage::AgentCompactionStatus(request_id, actual) = message
        else {
            panic!("expected compaction status message");
        };
        assert_eq!(request_id, 7);
        assert_eq!(actual, completed);
    }
}

#[test]
fn session_tool_create_event_requests_visible_session_refresh() {
    let payload = serde_json::json!({
        "type": "chat.tool",
        "step_index": 4,
        "call_id": "call-session-create",
        "name": "SessionTool",
        "kind": "complete",
        "status": "completed",
        "occurred_ms": 100,
        "payload": {
            "status": "completed",
            "output": "{\"action\":\"create\",\"session_id\":\"task-visible-1\",\"directory\":\"/project\"}"
        }
    });

    let message = super::chat_tool_message(8, &payload).expect("desktop tool message");
    let super::StreamMessage::AgentToolLifecycle(
        _,
        event,
    ) = message
    else {
        panic!("expected dedicated tool lifecycle message");
    };

    assert_eq!(
        crate::message::chat::stream::tool_session::session_tool_created_session(&event),
        Some(("task-visible-1".to_string(), Some("/project".to_string())))
    );

    let mut failed = event.clone();
    failed.status = gateway_chat_stream::GatewayChatToolStatus::Failed;
    assert!(crate::message::chat::stream::tool_session::session_tool_created_session(&failed).is_none());
    let mut other_action = event;
    other_action.payload["output"] = serde_json::Value::String(
        "{\"action\":\"send\",\"session_id\":\"task-visible-1\"}".to_string(),
    );
    assert!(
        crate::message::chat::stream::tool_session::session_tool_created_session(&other_action).is_none()
    );
}

#[test]
fn gateway_stream_retries_incomplete_attempts_until_terminal() {
    use std::collections::VecDeque;
    use std::time::Duration;

    use gateway_chat_stream::GatewayStreamAttemptResult;

    assert_eq!(super::GATEWAY_STREAM_MAX_RETRY_DELAY, Duration::from_secs(3 * 60 * 60));
    assert!(
        !SOURCE.contains("任务异常终止：未收到网关完成信号"),
        "an incomplete gateway attempt must enter the reconnect loop instead of failing"
    );
    assert!(
        SOURCE.contains("stream_chat_resumable")
            && SOURCE.contains("stream_task_plan_run_resumable"),
        "chat and plan-run must both use the resumable gateway APIs"
    );

    #[derive(Clone)]
    struct ScriptedAttempt {
        result: Result<GatewayStreamAttemptResult, String>,
        saw_new_event: bool,
        last_forwarded_event_id: Option<u64>,
        stop_reason: Option<super::GatewayStreamStopReason>,
    }

    let run_until_stopped = |stream_kind: &str, script: Vec<ScriptedAttempt>| {
        let mut state = super::GatewayReconnectState::new(format!("desktop-test-{stream_kind}"));
        let mut attempts = VecDeque::from(script);
        let mut attempt_count = 0;
        let mut waits = Vec::new();
        let mut terminal_messages = 0;

        loop {
            let attempt = attempts.pop_front().expect("scripted attempt");
            attempt_count += 1;
            let next = state.finish_attempt(
                attempt.result,
                attempt.saw_new_event,
                attempt.last_forwarded_event_id,
                attempt.stop_reason,
            );
            match next {
                super::GatewayStreamNext::Retry(delay) => waits.push(delay),
                super::GatewayStreamNext::Terminal => {
                    terminal_messages += 1;
                    break;
                }
                _other => break,
            }
        }

        (state, attempt_count, waits, terminal_messages)
    };

    let incomplete = ScriptedAttempt {
        result: Ok(GatewayStreamAttemptResult::Incomplete),
        saw_new_event: false,
        last_forwarded_event_id: None,
        stop_reason: None,
    };
    let terminal = ScriptedAttempt {
        result: Ok(GatewayStreamAttemptResult::Terminated),
        saw_new_event: true,
        last_forwarded_event_id: Some(7),
        stop_reason: None,
    };
    for stream_kind in ["chat", "plan_run"] {
        let (state, attempt_count, waits, terminal_messages) = run_until_stopped(
            stream_kind,
            vec![incomplete.clone(), incomplete.clone(), terminal.clone()],
        );
        assert_eq!(attempt_count, 3, "{stream_kind} attempt count");
        assert_eq!(
            waits,
            vec![Duration::from_millis(500), Duration::from_secs(1)],
            "{stream_kind} retry sequence"
        );
        assert_eq!(terminal_messages, 1, "{stream_kind} terminal message count");
        assert_eq!(state.last_event_id, Some(7), "{stream_kind} resume cursor");
    }

    let mut reset = super::GatewayReconnectState::new("desktop-test-reset".to_string());
    assert_eq!(
        reset.finish_attempt(Ok(GatewayStreamAttemptResult::Incomplete), false, None, None,),
        super::GatewayStreamNext::Retry(Duration::from_millis(500))
    );
    assert_eq!(
        reset.finish_attempt(Ok(GatewayStreamAttemptResult::Incomplete), false, None, None,),
        super::GatewayStreamNext::Retry(Duration::from_secs(1))
    );
    assert_eq!(
        reset.finish_attempt(Ok(GatewayStreamAttemptResult::Incomplete), true, Some(11), None,),
        super::GatewayStreamNext::Retry(Duration::from_millis(500))
    );
    assert_eq!(reset.resume().last_event_id, Some(11));

    let mut capped = super::GatewayReconnectState::new("desktop-test-cap".to_string());
    let delays = (0..17)
        .map(|_| {
            let super::GatewayStreamNext::Retry(delay) = capped.finish_attempt(
                Ok(GatewayStreamAttemptResult::Incomplete),
                false,
                None,
                None,
            ) else {
                panic!("incomplete attempts must retry");
            };
            delay
        })
        .collect::<Vec<_>>();
    assert_eq!(delays[0], Duration::from_millis(500));
    assert_eq!(delays[1], Duration::from_secs(1));
    assert_eq!(delays[14], Duration::from_secs(8_192));
    assert_eq!(delays[15], Duration::from_secs(3 * 60 * 60));
    assert_eq!(delays[16], Duration::from_secs(3 * 60 * 60));

    let mut cancelled = super::GatewayReconnectState::new("desktop-test-cancel".to_string());
    assert_eq!(
        cancelled.finish_attempt(
            Ok(GatewayStreamAttemptResult::CallerStopped),
            false,
            None,
            Some(super::GatewayStreamStopReason::Cancelled),
        ),
        super::GatewayStreamNext::Cancelled
    );
    assert_eq!(cancelled.resume().last_event_id, None);

    let mut backpressured =
        super::GatewayReconnectState::new("desktop-test-backpressure".to_string());
    assert_eq!(
        backpressured.finish_attempt(
            Ok(GatewayStreamAttemptResult::CallerStopped),
            true,
            None,
            Some(super::GatewayStreamStopReason::Backpressure),
        ),
        super::GatewayStreamNext::Retry(Duration::from_millis(500))
    );
    assert_eq!(
        backpressured.resume().last_event_id,
        None,
        "a full UI channel must not advance an unforwarded event cursor"
    );

    let mut terminal_error =
        super::GatewayReconnectState::new("desktop-test-terminal-error".to_string());
    assert_eq!(
        terminal_error.finish_attempt(
            Ok(GatewayStreamAttemptResult::Terminated),
            true,
            Some(3),
            None,
        ),
        super::GatewayStreamNext::Terminal
    );

    let mut rejected = super::GatewayReconnectState::new("desktop-test-rejected".to_string());
    assert_eq!(
        rejected.finish_attempt(
            Err("gateway stream failed: 400 Bad Request".to_string()),
            false,
            None,
            None,
        ),
        super::GatewayStreamNext::Failed("gateway stream failed: 400 Bad Request".to_string())
    );

    let request = super::AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id: 91,
        session: "private-session".to_string(),
        query: "private request body".to_string(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: crate::message::chat::request::AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
        history: Vec::new(),
    };
    let stable_id = super::desktop_stream_request_id(&request);
    assert_eq!(stable_id, super::desktop_stream_request_id(&request));
    assert!(!stable_id.contains(&request.session));
    assert!(!stable_id.contains(&request.query));
}

#[test]
fn autonomous_agent_tool_request_does_not_add_desktop_prompt_or_requirement() {
    let request = super::AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id: 92,
        session: "subagent-session".to_string(),
        query: "delegate".to_string(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: Some(vec!["AgentTool".to_string(), "shell".to_string()]),
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: crate::message::chat::request::AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
        history: Vec::new(),
    };

    let options = super::gateway_request_options(&request, "desktop-test-92", "Asia/Shanghai")
        .expect("agent tool options");
    assert!(options.get("require_agent_tool").is_none());
    assert_eq!(options["allowed_tools"], serde_json::json!(["AgentTool", "shell"]));
    assert!(options.get("chat_system_prompt").is_none());
}

#[test]
fn temporary_workflow_yaml_contains_required_chat_nodes() {
    let yaml = super::temporary_workflow_yaml(
        "请帮我实现 chat 面板里的工作流执行进度展示",
        Some("demo-model"),
    )
    .expect("workflow yaml");
    let value: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("valid yaml");
    let nodes = value
        .get("workflow")
        .and_then(|workflow| workflow.get("graph"))
        .and_then(|graph| graph.get("nodes"))
        .and_then(serde_yaml::Value::as_sequence)
        .expect("nodes");

    let ids = nodes
        .iter()
        .filter_map(|node| node.get("id").and_then(serde_yaml::Value::as_str))
        .collect::<Vec<_>>();
    assert!(ids.contains(&"start"));
    assert!(ids.contains(&"task_1"));
    assert!(ids.contains(&"answer"));
    assert!(!ids.contains(&"parallel_context"));

    let edges = value
        .get("workflow")
        .and_then(|workflow| workflow.get("graph"))
        .and_then(|graph| graph.get("edges"))
        .and_then(serde_yaml::Value::as_sequence)
        .expect("edges");
    assert!(edges.iter().any(|edge| {
        edge.get("source").and_then(serde_yaml::Value::as_str) == Some("start")
            && edge.get("target").and_then(serde_yaml::Value::as_str) == Some("task_1")
    }));
    assert!(edges.iter().any(|edge| {
        edge.get("source").and_then(serde_yaml::Value::as_str) == Some("task_1")
            && edge.get("target").and_then(serde_yaml::Value::as_str) == Some("answer")
    }));

    let task_title = nodes
        .iter()
        .find(|node| node.get("id").and_then(serde_yaml::Value::as_str) == Some("task_1"))
        .and_then(|node| node.get("data"))
        .and_then(|data| data.get("title"))
        .and_then(serde_yaml::Value::as_str)
        .expect("task title");
    assert_eq!(task_title, "实现 chat 面板里的工作流执行进度展示");
}

#[test]
fn workflow_mode_yaml_keeps_temporary_workflow_entrypoint_compatible() {
    let query = "请先规划，再实现，再验证";
    let direct = super::temporary_workflow_yaml(query, Some("demo-model")).expect("direct yaml");
    let entrypoint = super::workflow_mode_yaml(query, Some("demo-model")).expect("entrypoint yaml");

    assert_eq!(entrypoint, direct);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn workflow_mode_streams_task_plan_run_events_instead_of_temporary_workflow_yaml() {
    assert!(
        SOURCE.contains("TASK_PLAN_RUN_STREAM_PATH"),
        "workflow mode should declare the task plan-run stream endpoint"
    );
    assert!(
        SOURCE.contains("parent_session_id"),
        "workflow mode should pass the main session as parent_session_id"
    );
    assert!(
        SOURCE.contains("blocked_reason") && SOURCE.contains("工作流执行受阻"),
        "workflow mode must treat Blocked as a terminal stream signal"
    );
    assert!(
        !SOURCE.contains("workflow_mode_yaml(&req.query"),
        "workflow mode should no longer build temporary workflow YAML before streaming"
    );

    let stream_body = concat!(
        "data: {\"type\":\"planning_started\",\"task_id\":\"task-1\",\"plan_dir\":\"/tmp/plan\",\"session_id\":\"task-1-plan\"}\n\n",
        "data: {\"type\":\"plan_created\",\"task_id\":\"task-1\",\"plan_dir\":\"/tmp/plan\",\"plan_md_path\":\"/tmp/plan/plan.md\",\"prompt_md_path\":\"/tmp/plan/prompt.md\",\"tasks_json_path\":\"/tmp/plan/tasks.json\",\"subtask_count\":1,\"session_id\":\"task-1-plan\"}\n\n",
        "data: {\"type\":\"batch_started\",\"task_id\":\"task-1\",\"batch\":1,\"subtask_ids\":[\"subtask-1\"]}\n\n",
        "data: {\"type\":\"subtask_started\",\"task_id\":\"task-1\",\"batch\":1,\"subtask_id\":\"subtask-1\",\"title\":\"实现入口\",\"task_file\":\"1-entry.md\",\"session_id\":\"task-1-subtask-1\"}\n\n",
        "data: {\"type\":\"subtask_finished\",\"task_id\":\"task-1\",\"batch\":1,\"subtask_id\":\"subtask-1\",\"title\":\"实现入口\",\"task_file\":\"1-entry.md\",\"success\":true,\"output\":\"ok\",\"session_id\":\"task-1-subtask-1\"}\n\n",
        "data: {\"type\":\"finished\",\"task_id\":\"task-1\",\"plan_dir\":\"/tmp/plan\",\"status\":\"completed\",\"output\":\"all done\",\"session_id\":\"task-1-plan\"}\n\n",
    )
    .to_string();
    let (endpoint, handle) = spawn_workflow_stream_response("200 OK", stream_body);
    let request = vw_api_task::TaskPlanRunRequest {
        query: "请规划并执行".to_string(),
        root: "/tmp/project".to_string(),
        model: Some("demo-model".to_string()),
        agent: Some("main".to_string()),
        acp_agent: Some("codex".to_string()),
        parent_session_id: Some("main-session".to_string()),
    };
    let mut events = Vec::new();

    let result = super::stream_task_plan_run(&endpoint, &request, |event| {
        events.push(event);
        true
    })
    .await;
    let raw_request = handle.join().expect("server thread should finish");

    assert!(result.is_ok());
    assert!(raw_request.starts_with("POST /v1/task-plan-run/stream "));
    assert_eq!(events.len(), 6);
    assert!(matches!(
        events[0],
        vw_api_task::TaskPlanRunStreamEventDto::PlanningStarted { .. }
    ));
    assert!(matches!(
        events[5],
        vw_api_task::TaskPlanRunStreamEventDto::Finished { .. }
    ));

    let block = super::plan_run_tool_block(&events[1], "/work/project");
    assert!(block.contains("\"canonical_tool_id\":\"workflow_node\""));
    assert!(block.contains("\"plan_run\":true"));
    assert!(block.contains("\"event_type\":\"plan_created\""));
    assert!(block.contains("tasks.json"));
}

#[test]
fn temporary_workflow_yaml_generates_different_graphs_by_requirement() {
    let coding =
        super::temporary_workflow_yaml("先梳理需求，然后实现 Rust API，最后验证接口", None)
            .expect("workflow yaml");
    let writing =
        super::temporary_workflow_yaml("写一封产品发布邮件", None).expect("workflow yaml");

    assert!(coding.contains("梳理需求"));
    assert!(coding.contains("实现 Rust API"));
    assert!(coding.contains("验证接口"));
    assert!(!coding.contains("Requirement Analysis"));
    assert!(writing.contains("写一封产品发布邮件"));
    assert_ne!(coding, writing);
}

#[test]
fn temporary_workflow_yaml_sets_dify_node_layout() {
    let yaml = super::temporary_workflow_yaml("为什么 workflow 会超时并卡死", None)
        .expect("workflow yaml");
    let value: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("valid yaml");
    let nodes = value
        .get("workflow")
        .and_then(|workflow| workflow.get("graph"))
        .and_then(|graph| graph.get("nodes"))
        .and_then(serde_yaml::Value::as_sequence)
        .expect("nodes");

    let mut positions = Vec::new();
    for node in nodes {
        let position =
            node.get("position").and_then(serde_yaml::Value::as_mapping).expect("node position");
        let x = position
            .get(serde_yaml::Value::String("x".to_string()))
            .and_then(serde_yaml::Value::as_i64)
            .expect("x");
        let y = position
            .get(serde_yaml::Value::String("y".to_string()))
            .and_then(serde_yaml::Value::as_i64)
            .expect("y");
        assert_eq!(node.get("type").and_then(serde_yaml::Value::as_str), Some("custom"));
        assert!(node.get("positionAbsolute").is_some());
        assert!(node.get("sourcePosition").is_some());
        assert!(node.get("targetPosition").is_some());
        positions.push((x, y));
    }

    positions.sort_unstable();
    positions.dedup();
    assert_eq!(positions.len(), nodes.len());
}

#[test]
fn parse_workflow_chat_messages_event_maps_dify_payloads() {
    let delta = super::parse_workflow_chat_messages_event(serde_json::json!({
        "event": "message",
        "answer": "hello"
    }));
    assert!(matches!(delta, super::WorkflowChatMessagesEvent::Delta(text) if text == "hello"));

    let done = super::parse_workflow_chat_messages_event(serde_json::json!({
        "event": "message_end",
        "message_id": "msg-workflow",
        "metadata": {
            "usage": {
                "prompt_tokens": 1,
                "completion_tokens": 2,
                "total_tokens": 3
            }
        }
    }));
    match done {
        super::WorkflowChatMessagesEvent::Done { usage, message_id } => {
            assert_eq!(message_id.as_deref(), Some("msg-workflow"));
            assert_eq!(
                usage
                    .as_ref()
                    .and_then(|usage| usage.get("total_tokens"))
                    .and_then(serde_json::Value::as_i64),
                Some(3)
            );
        }
        _ => panic!("message_end should parse as Done"),
    }

    let node_started = super::parse_workflow_chat_messages_event(serde_json::json!({
        "event": "node_started",
        "data": {
            "node_id": "llm",
            "node_type": "llm",
            "title": "Run Task",
            "index": 2
        }
    }));
    assert!(matches!(
        node_started,
        super::WorkflowChatMessagesEvent::NodeStarted(event)
            if event.node_id == "llm" && event.title == "Run Task" && event.index == 2
    ));

    let node_finished = super::parse_workflow_chat_messages_event(serde_json::json!({
        "event": "node_finished",
        "data": {
            "node_id": "llm",
            "node_type": "llm",
            "title": "Run Task",
            "index": 2,
            "status": "succeeded",
            "outputs": {"answer": "ok"}
        }
    }));
    assert!(matches!(
        node_finished,
        super::WorkflowChatMessagesEvent::NodeFinished(event)
            if event.node_id == "llm" && event.status.as_deref() == Some("succeeded")
    ));

    let text_chunk = super::parse_workflow_chat_messages_event(serde_json::json!({
        "event": "text_chunk",
        "data": {
            "text": "{\"rows\":1}",
            "from_variable_selector": ["answer", "text"]
        }
    }));
    assert!(
        matches!(text_chunk, super::WorkflowChatMessagesEvent::Delta(text) if text == "{\"rows\":1}")
    );
}

#[test]
fn workflow_node_tool_block_marks_running_and_finished_states() {
    let event = super::WorkflowNodeStreamEvent {
        node_id: "llm".to_string(),
        node_type: "llm".to_string(),
        title: "Run Task".to_string(),
        index: 2,
        status: Some("succeeded".to_string()),
        elapsed_time: Some(1.25),
        error: None,
        outputs: Some(serde_json::json!({"answer": "ok"})),
    };

    let workflow_yaml = "kind: app\nworkflow:\n  graph:\n    nodes: []\n    edges: []\n";
    let running = super::workflow_node_tool_block(&event, true, workflow_yaml);
    assert!(running.contains("\"status\":\"running\""));
    assert!(running.contains("\"canonical_tool_id\":\"workflow_node\""));
    assert!(running.contains("workflow_yaml"));
    assert!(running.contains("\\\"answer\\\":\\\"ok\\\""));

    let finished = super::workflow_node_tool_block(&event, false, workflow_yaml);
    assert!(finished.contains("\"status\":\"completed\""));
    assert!(finished.contains("\\\"answer\\\":\\\"ok\\\""));
}

#[test]
fn workflow_node_tool_block_exposes_usage_metadata() {
    let event = super::WorkflowNodeStreamEvent {
        node_id: "llm".to_string(),
        node_type: "llm".to_string(),
        title: "Run Task".to_string(),
        index: 2,
        status: Some("succeeded".to_string()),
        elapsed_time: Some(1.25),
        error: None,
        outputs: Some(serde_json::json!({
            "answer": "ok",
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 5,
                "total_tokens": 15
            }
        })),
    };

    let block = super::workflow_node_tool_block(&event, false, "kind: app\n");
    assert!(block.contains("\"usage\""));
    assert!(block.contains("\"total_tokens\":15"));
}

#[test]
fn workflow_history_context_filters_empty_messages_and_keeps_order() {
    let history = vec![
        session_ui_types::ChatMessage {
            role: session_ui_types::ChatRole::System,
            content: " system rules ".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
        session_ui_types::ChatMessage {
            role: session_ui_types::ChatRole::User,
            content: "   ".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
        session_ui_types::ChatMessage {
            role: session_ui_types::ChatRole::Assistant,
            content: " answer ".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
        session_ui_types::ChatMessage {
            role: session_ui_types::ChatRole::Tool,
            content: " tool output ".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
    ];

    assert_eq!(
        super::workflow_history_context(&history),
        "System: system rules\n\nAssistant: answer\n\nTool: tool output"
    );
}

#[test]
fn workflow_history_context_truncates_large_context_from_tail() {
    let history = vec![session_ui_types::ChatMessage {
        role: session_ui_types::ChatRole::User,
        content: "x".repeat(super::WORKFLOW_HISTORY_MAX_CHARS + 64),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }];

    let context = super::workflow_history_context(&history);

    assert!(context.starts_with("...[truncated]\n"));
    assert!(context.len() <= super::WORKFLOW_HISTORY_MAX_CHARS + "...[truncated]\n".len());
    assert!(context.ends_with("xxxxxxxx"));
}

#[test]
fn temporary_workflow_task_titles_follow_user_requirement() {
    assert_eq!(
        super::temporary_workflow_task_titles("先读取 CSV，然后统计金额，最后生成报表"),
        vec!["读取 CSV", "统计金额", "生成报表"]
    );
    assert_eq!(
        super::temporary_workflow_task_titles("1. 设计接口\n2. 实现 API\n3. 补充测试"),
        vec!["设计接口", "实现 API", "补充测试"]
    );
}

#[test]
fn temporary_workflow_task_titles_strip_prefixes_dedup_and_limit_long_lists() {
    let titles = super::temporary_workflow_task_titles(
        "一、请帮我分析需求\n二、请帮我分析需求\n3）实现功能\n4: 补测试\n5. 写文档\n6. 发版\n7. 监控\n8. 复盘\n9. 归档\n10. 清理",
    );

    assert_eq!(titles.len(), super::TEMPORARY_WORKFLOW_MAX_TASKS);
    assert_eq!(titles[0], "分析需求");
    assert_eq!(titles[1], "实现功能");
    assert_eq!(titles[7], "完成剩余任务：归档；清理");
}

#[test]
fn temporary_workflow_task_titles_falls_back_for_empty_requirement() {
    assert_eq!(super::temporary_workflow_task_titles("   "), vec!["完成用户需求"]);
}

#[test]
fn temporary_workflow_topology_uses_requirement_language() {
    assert_eq!(
        super::temporary_workflow_topology("同时生成标题", 1),
        super::TemporaryWorkflowTopology::Serial
    );
    assert_eq!(
        super::temporary_workflow_topology("同时生成标题并且生成摘要", 2),
        super::TemporaryWorkflowTopology::Parallel
    );
    assert_eq!(
        super::temporary_workflow_topology("先生成标题，然后写摘要", 2),
        super::TemporaryWorkflowTopology::Serial
    );
}

#[test]
fn temporary_workflow_yaml_trims_empty_model_and_sets_non_empty_model() {
    let without_model = super::temporary_workflow_yaml("普通任务", Some("   ")).expect("yaml");
    assert!(!without_model.contains("provider: vibewindow"));

    let with_model = super::temporary_workflow_yaml("普通任务", Some(" gpt-local ")).expect("yaml");
    assert!(with_model.contains("name: gpt-local"));
    assert!(with_model.contains("provider: vibewindow"));
}

#[test]
fn temporary_workflow_plan_serial_edges_chain_to_final_node() {
    let plan = super::temporary_workflow_plan("先读取文件，然后总结内容");

    assert_eq!(plan.topology, super::TemporaryWorkflowTopology::Serial);
    assert_eq!(plan.final_node_id, "task_2");
    assert_eq!(plan.edges[0].source, "start");
    assert_eq!(plan.edges[0].target, "task_1");
    assert_eq!(plan.edges[1].source, "task_1");
    assert_eq!(plan.edges[1].target, "task_2");
    assert!(plan.steps[1].system_prompt.contains("final task node"));
}

#[test]
fn temporary_workflow_yaml_builds_dynamic_parallel_tasks_when_requested() {
    let yaml = super::temporary_workflow_yaml("同时生成标题并且生成摘要", None).expect("yaml");
    let value: serde_yaml::Value = serde_yaml::from_str(&yaml).expect("valid yaml");
    let nodes = value
        .get("workflow")
        .and_then(|workflow| workflow.get("graph"))
        .and_then(|graph| graph.get("nodes"))
        .and_then(serde_yaml::Value::as_sequence)
        .expect("nodes");
    let titles = nodes
        .iter()
        .filter_map(|node| node.get("data"))
        .filter_map(|data| data.get("title"))
        .filter_map(serde_yaml::Value::as_str)
        .collect::<Vec<_>>();

    assert!(titles.contains(&"生成标题"));
    assert!(titles.contains(&"生成摘要"));
    assert!(titles.contains(&"汇总并交付最终结果"));
    assert!(!yaml.contains("Parallel Context"));
}

#[test]
fn workflow_node_helpers_build_stable_keys_and_delta_preview_event() {
    let delta = super::WorkflowNodeDeltaStreamEvent {
        node_id: "node-a".to_string(),
        node_type: "llm".to_string(),
        title: "Draft".to_string(),
        index: 7,
        text: "partial".to_string(),
        replace: false,
    };
    let mut output = super::WorkflowNodeOutputBuffer::new();
    output.push("partial", false);

    let event = super::workflow_node_stream_event_from_delta(&delta, &output);

    assert_eq!(super::workflow_node_delta_event_key(&delta), "7-node-a");
    assert_eq!(super::workflow_node_stream_event_key(&event), "7-node-a");
    assert_eq!(super::workflow_node_tool_call_id(&event), "workflow-node-7-node-a");
    assert_eq!(event.status.as_deref(), Some("running"));
    assert_eq!(
        event
            .outputs
            .as_ref()
            .and_then(|outputs| outputs.get("answer"))
            .and_then(serde_json::Value::as_str),
        Some("partial")
    );
}

#[test]
fn workflow_node_parsers_accept_top_level_payloads_and_defaults() {
    let node = super::parse_workflow_node_event(&serde_json::json!({
        "node_id": "top",
        "node_type": "tool",
        "title": "Top Level",
        "index": 4,
        "elapsed_time": 0.5,
        "error": "failed",
        "outputs": null
    }));
    assert_eq!(node.node_id, "top");
    assert_eq!(node.node_type, "tool");
    assert_eq!(node.title, "Top Level");
    assert_eq!(node.index, 4);
    assert_eq!(node.elapsed_time, Some(0.5));
    assert_eq!(node.error.as_deref(), Some("failed"));
    assert_eq!(node.outputs, Some(serde_json::Value::Null));

    let delta = super::parse_workflow_node_delta_event(&serde_json::json!({
        "node_id": "delta",
        "answer": "fallback answer"
    }));
    assert_eq!(delta.node_id, "delta");
    assert_eq!(delta.text, "fallback answer");
    assert!(!delta.replace);
}

#[test]
fn workflow_node_output_buffer_flushes_by_force_replace_and_size() {
    let mut output = super::WorkflowNodeOutputBuffer::new();
    output.push("abc", false);
    assert!(!output.should_flush(false));
    assert!(output.should_flush(true));

    output.push(&"x".repeat(super::WORKFLOW_NODE_STREAM_FLUSH_CHARS), false);
    assert!(output.should_flush(false));

    output.push("replacement", true);
    assert_eq!(output.text, "replacement");
    assert!(output.should_flush(true));
}

#[test]
fn workflow_node_output_buffer_flushes_after_elapsed_time_and_resets_clock() {
    let mut output = super::WorkflowNodeOutputBuffer::new();
    output.push("字", false);
    assert_eq!(output.pending_chars, 1);
    output.last_flush = web_time::Instant::now()
        - std::time::Duration::from_millis(super::WORKFLOW_NODE_STREAM_FLUSH_MS as u64 + 1);
    let before_flush = web_time::Instant::now();

    assert!(output.should_flush(false));
    assert_eq!(output.pending_chars, 0);
    assert_eq!(output.text, "字");
    assert!(output.last_flush >= before_flush);
    assert!(output.last_flush <= web_time::Instant::now());

    output.push("a", false);
    assert_eq!(output.pending_chars, 1);
    assert!(!output.should_flush(false));
}

#[test]
fn compact_workflow_text_preserves_short_text_and_truncates_long_text() {
    let (short, short_truncated) = super::compact_workflow_text("hello");
    assert_eq!(short, "hello");
    assert!(!short_truncated);

    let (long, long_truncated) =
        super::compact_workflow_text(&"字".repeat(super::WORKFLOW_NODE_PREVIEW_MAX_CHARS + 24));
    assert!(long_truncated);
    assert!(long.contains("已截断 24 字符"));

    let mut in_place = "y".repeat(super::WORKFLOW_NODE_PREVIEW_MAX_CHARS + 1);
    assert!(super::compact_workflow_text_in_place(&mut in_place));
    assert!(in_place.contains("已截断 1 字符"));
}

#[test]
fn workflow_output_preview_text_uses_preferred_keys_or_json_fallback() {
    assert_eq!(
        super::workflow_output_preview_text(&serde_json::json!({"answer": "  final answer  "})),
        "final answer"
    );
    assert_eq!(
        super::workflow_output_preview_text(&serde_json::json!({"text": " text answer "})),
        "text answer"
    );
    assert!(
        super::workflow_output_preview_text(&serde_json::json!({"items": [1, 2]}))
            .contains("\"items\"")
    );
}

#[test]
fn workflow_node_preview_outputs_skips_null_and_uses_completion_fallback() {
    let null_event = super::WorkflowNodeStreamEvent {
        node_id: "n".to_string(),
        node_type: "llm".to_string(),
        title: "Null".to_string(),
        index: 1,
        status: None,
        elapsed_time: None,
        error: None,
        outputs: Some(serde_json::Value::Null),
    };
    assert!(super::workflow_node_preview_outputs(&null_event).is_none());

    let block = super::workflow_node_tool_block(&null_event, false, "");
    assert!(block.contains("节点执行完成"));
}

#[test]
fn workflow_node_usage_inline_yaml_and_preview_fallbacks_cover_absent_outputs() {
    assert_eq!(
        super::workflow_node_usage(Some(&serde_json::json!({
            "usage": {"total_tokens": 7}
        })))
        .and_then(|usage| usage.get("total_tokens").cloned())
        .and_then(|value| value.as_i64()),
        Some(7)
    );
    assert!(super::workflow_node_usage(Some(&serde_json::json!({"answer": "ok"}))).is_none());
    assert!(super::workflow_node_usage(None).is_none());

    let short_yaml = "kind: app\n";
    assert_eq!(super::workflow_node_inline_yaml(short_yaml), Some(short_yaml));
    assert!(
        super::workflow_node_inline_yaml(
            &"x".repeat(super::WORKFLOW_NODE_INLINE_YAML_MAX_CHARS + 1)
        )
        .is_none()
    );

    assert_eq!(
        super::workflow_output_preview_text(&serde_json::json!({"result": " done "})),
        "done"
    );
    assert_eq!(
        super::workflow_output_preview_text(&serde_json::json!({"output": " output "})),
        "output"
    );
    assert_eq!(super::workflow_output_preview_text(&serde_json::json!({"data": " data "})), "data");

    let running_event = super::WorkflowNodeStreamEvent {
        node_id: "n".to_string(),
        node_type: String::new(),
        title: String::new(),
        index: 0,
        status: None,
        elapsed_time: None,
        error: None,
        outputs: None,
    };
    let block = super::workflow_node_tool_block(&running_event, true, short_yaml);
    assert!(block.contains("正在执行工作流节点"));
    assert!(block.contains("\"input\":\"\""));
}

#[test]
fn workflow_preview_outputs_marks_truncation_and_preserves_usage() {
    let outputs = super::workflow_preview_outputs(
        &"x".repeat(super::WORKFLOW_NODE_PREVIEW_MAX_CHARS + 8),
        Some(serde_json::json!({"total_tokens": 9})),
        false,
    );

    assert_eq!(outputs.get("truncated").and_then(serde_json::Value::as_bool), Some(true));
    assert_eq!(
        outputs
            .get("usage")
            .and_then(|usage| usage.get("total_tokens"))
            .and_then(serde_json::Value::as_i64),
        Some(9)
    );
}

#[test]
fn workflow_node_tool_block_marks_errors_and_omits_large_yaml() {
    let event = super::WorkflowNodeStreamEvent {
        node_id: "node-b".to_string(),
        node_type: String::new(),
        title: "Failed Node".to_string(),
        index: 3,
        status: Some("failed".to_string()),
        elapsed_time: None,
        error: Some("boom".to_string()),
        outputs: None,
    };

    let block = super::workflow_node_tool_block(
        &event,
        false,
        &"x".repeat(super::WORKFLOW_NODE_INLINE_YAML_MAX_CHARS + 1),
    );

    assert!(block.contains("\"status\":\"error\""));
    assert!(block.contains("\"input\":\"Failed Node\""));
    assert!(block.contains("\"workflow_yaml\":null"));
}

#[test]
fn take_next_workflow_stream_payload_handles_lf_crlf_and_multiline_data() {
    let mut buffer = "event: message\ndata: {\"a\":1}\ndata: {\"b\":2}\n\nrest".to_string();
    assert_eq!(
        super::take_next_workflow_stream_payload(&mut buffer),
        Some("{\"a\":1}\n{\"b\":2}".to_string())
    );
    assert_eq!(buffer, "rest");

    let mut crlf = "data: done\r\n\r\n".to_string();
    assert_eq!(super::take_next_workflow_stream_payload(&mut crlf), Some("done".to_string()));
    assert!(crlf.is_empty());

    let mut no_payload = ": keepalive\n\n".to_string();
    assert!(super::take_next_workflow_stream_payload(&mut no_payload).is_none());
    assert!(no_payload.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn apply_workflow_auth_sends_skey_as_bearer() {
    let client = reqwest::Client::new();
    let endpoint = gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1)
        .with_auth(gateway_endpoint::GatewayAuth { skey: Some(" key ".to_string()) });

    let request = super::apply_workflow_auth(client.post("http://127.0.0.1/"), &endpoint)
        .build()
        .expect("request should build");

    assert_eq!(
        request.headers().get(reqwest::header::AUTHORIZATION).and_then(|v| v.to_str().ok()),
        Some("Bearer  key ")
    );
    assert!(!request.headers().contains_key("x-skey"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn apply_workflow_auth_leaves_request_untouched_without_auth() {
    let client = reqwest::Client::new();
    let endpoint = gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1);

    let request = super::apply_workflow_auth(client.post("http://127.0.0.1/"), &endpoint)
        .build()
        .expect("request should build");

    assert!(!request.headers().contains_key(reqwest::header::AUTHORIZATION));
    assert!(!request.headers().contains_key("x-skey"));
}

#[test]
fn parse_workflow_chat_messages_event_covers_error_other_and_delta_variants() {
    assert!(matches!(
        super::parse_workflow_chat_messages_event(serde_json::json!({
            "event": "workflow_finished",
            "data": {"status": "failed", "error": "bad workflow"}
        })),
        super::WorkflowChatMessagesEvent::Error(error) if error == "bad workflow"
    ));
    assert!(matches!(
        super::parse_workflow_chat_messages_event(serde_json::json!({
            "event": "workflow_finished",
            "data": {"status": "succeeded"}
        })),
        super::WorkflowChatMessagesEvent::Other
    ));
    assert!(matches!(
        super::parse_workflow_chat_messages_event(serde_json::json!({
            "event": "error",
            "message": "bad request"
        })),
        super::WorkflowChatMessagesEvent::Error(error) if error == "bad request"
    ));
    assert!(matches!(
        super::parse_workflow_chat_messages_event(serde_json::json!({
            "event": "node_delta",
            "data": {"node_id": "n", "answer": "chunk", "replace": true}
        })),
        super::WorkflowChatMessagesEvent::NodeDelta(event)
            if event.node_id == "n" && event.text == "chunk" && event.replace
    ));
}

#[test]
fn parse_usage_supports_gateway_and_desktop_shapes() {
    let gateway = super::parse_usage(Some(&serde_json::json!({
        "prompt_tokens": 11,
        "completion_tokens": 12,
        "total_tokens": 23
    })));
    assert_eq!(gateway.input_tokens, 11);
    assert_eq!(gateway.output_tokens, 12);
    assert_eq!(gateway.cached_tokens, 0);

    let desktop = super::parse_usage(Some(&serde_json::json!({
        "input_tokens": 3,
        "output_tokens": 4,
        "cached_tokens": 5,
        "reasoning_tokens": 6
    })));
    assert_eq!(desktop.input_tokens, 3);
    assert_eq!(desktop.output_tokens, 4);
    assert_eq!(desktop.cached_tokens, 5);
    assert_eq!(desktop.reasoning_tokens, 6);

    assert_eq!(super::parse_usage(None), session_ui_types::TokenUsage::default());
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_workflow_stream_response(
    status: &'static str,
    body: String,
) -> (gateway_endpoint::GatewayEndpoint, std::thread::JoinHandle<String>) {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("test server should bind");
    let addr = listener.local_addr().expect("test server address");
    let handle = std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return String::new();
        };
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
        let mut request = Vec::new();
        let mut chunk = [0_u8; 1024];
        while let Ok(read) = stream.read(&mut chunk) {
            if read == 0 {
                break;
            }
            request.extend_from_slice(&chunk[..read]);
            if let Some(headers_end) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&request[..headers_end]);
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                if request.len() >= headers_end + 4 + content_length {
                    break;
                }
            }
        }
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        String::from_utf8_lossy(&request).to_string()
    });

    (gateway_endpoint::GatewayEndpoint::new("127.0.0.1", addr.port()), handle)
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn stream_workflow_chat_messages_sends_auth_query_and_parses_events() {
    let stream_body = concat!(
        "data: {\"event\":\"message\",\"answer\":\"hello\"}\n\n",
        "data: {\"event\":\"node_delta\",\"data\":{\"node_id\":\"n1\",\"node_type\":\"llm\",\"title\":\"Run\",\"index\":1,\"text\":\"partial\"}}\n\n",
        "data: {\"event\":\"message_end\",\"message_id\":\"done\",\"metadata\":{\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":2}}}\n\n"
    )
    .to_string();
    let (endpoint, handle) = spawn_workflow_stream_response("200 OK", stream_body);
    let endpoint =
        endpoint.with_auth(gateway_endpoint::GatewayAuth { skey: Some("skey-value".to_string()) });
    let mut events = Vec::new();

    let result = super::stream_workflow_chat_messages(
        &endpoint,
        Some("/tmp/project"),
        &serde_json::json!({"query": "hello"}),
        |event| {
            events.push(event);
            true
        },
    )
    .await;
    let request = handle.join().expect("server thread should finish");

    assert!(result.is_ok());
    assert!(
        request.starts_with(
            "POST /v1/workflow/applications/chat-messages?directory=%2Ftmp%2Fproject "
        )
    );
    let headers = request.split_once("\r\n\r\n").expect("HTTP headers").0;
    let headers = headers.lines().skip(1).filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim()))
        .collect::<Vec<_>>();
    assert_eq!(
        headers.iter().filter(|(name, _)| name == "authorization")
            .map(|(_, value)| *value).collect::<Vec<_>>(),
        vec!["Bearer skey-value"]
    );
    assert!(!headers.iter().any(|(name, _)| name == "x-skey"));
    assert!(
        matches!(&events[0], super::WorkflowChatMessagesEvent::Delta(delta) if delta == "hello")
    );
    assert!(
        matches!(&events[1], super::WorkflowChatMessagesEvent::NodeDelta(event) if event.node_id == "n1")
    );
    assert!(matches!(
        &events[2],
        super::WorkflowChatMessagesEvent::Done {
            message_id: Some(message_id),
            ..
        } if message_id == "done"
    ));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn stream_workflow_chat_messages_returns_status_errors() {
    let (endpoint, handle) =
        spawn_workflow_stream_response("500 Internal Server Error", "broken".to_string());

    let result = super::stream_workflow_chat_messages(
        &endpoint,
        None,
        &serde_json::json!({"query": "hello"}),
        |_| true,
    )
    .await;
    let _ = handle.join().expect("server thread should finish");

    let error = result.expect_err("status error should be returned");
    assert!(error.contains("workflow chat messages failed: 500 Internal Server Error broken"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn agent_stream_wrapper_returns_stream_without_polling() {
    let req = super::AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id: 42,
        session: "session".to_string(),
        query: "hello".to_string(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: crate::message::chat::request::AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
        history: Vec::new(),
    };

    let stream = super::agent_stream(&req, desktop_config::ConfigAccess::new(gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1), None), gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1));
    drop(stream);
}

#[test]
fn temporary_workflow_helpers_build_stable_metadata_and_prompts() {
    assert_eq!(super::TemporaryWorkflowTopology::Serial.key(), "dynamic");
    assert_eq!(super::TemporaryWorkflowTopology::Serial.description(), "demand-driven workflow");
    assert_eq!(super::TemporaryWorkflowTopology::Parallel.key(), "dynamic-parallel");
    assert_eq!(
        super::TemporaryWorkflowTopology::Parallel.description(),
        "demand-driven parallel workflow"
    );

    let first = super::first_workflow_user_prompt("分析需求", false);
    assert!(first.contains("{{#start.conversation#}}"));
    assert!(first.contains("{{#start.query#}}"));
    assert!(first.contains("Return only the useful result for downstream task nodes."));

    let next = super::next_workflow_user_prompt("task_1", "分析需求", "实现功能", true);
    assert!(next.contains("Previous task title:\n分析需求"));
    assert!(next.contains("{{#task_1.answer#}}"));
    assert!(next.contains("Return the final user-facing answer."));

    let final_prompt = super::temporary_workflow_task_system_prompt("交付结果", true);
    assert!(final_prompt.contains("final task node"));
    let intermediate_prompt = super::temporary_workflow_task_system_prompt("分析需求", false);
    assert!(intermediate_prompt.contains("next task node"));
}

#[test]
fn temporary_workflow_title_normalization_handles_prefixes_and_unicode_limit() {
    assert_eq!(
        super::normalize_temporary_workflow_task_title("* 请你：  分析  数据！"),
        Some("分析 数据".to_string())
    );
    assert_eq!(
        super::normalize_temporary_workflow_task_title("八、最后归档结果。"),
        Some("归档结果".to_string())
    );
    assert_eq!(super::normalize_temporary_workflow_task_title("。。。；"), None);

    let long_title = "界".repeat(super::TEMPORARY_WORKFLOW_TITLE_MAX_CHARS + 1);
    assert_eq!(
        super::compact_temporary_workflow_task_title(&long_title),
        format!("{}...", "界".repeat(super::TEMPORARY_WORKFLOW_TITLE_MAX_CHARS))
    );
}

#[test]
fn temporary_workflow_segment_helpers_strip_nested_prefixes_and_connectors() {
    assert!(super::contains_any("please run in parallel", &["parallel", "serial"]));
    assert!(!super::contains_any("plain request", &["parallel", "serial"]));
    assert_eq!(super::strip_temporary_workflow_order_prefix("12：整理数据"), "整理数据");
    assert_eq!(
        super::strip_temporary_workflow_request_prefix("请帮我先然后再最后生成报告"),
        "生成报告"
    );
    assert_eq!(
        super::split_temporary_workflow_segment("1. 读取数据，然后清洗数据，并且生成报表"),
        vec!["读取数据", "清洗数据", "生成报表"]
    );
    assert_eq!(
        super::split_temporary_workflow_segment("prepare data, then train model, finally report"),
        vec!["prepare data", "train model", "report"]
    );
}

#[test]
fn temporary_workflow_parallel_plan_fans_out_and_final_prompt_references_each_task() {
    let plan = super::temporary_workflow_plan("同时生成标题以及生成摘要以及生成标签");

    assert_eq!(plan.topology, super::TemporaryWorkflowTopology::Parallel);
    assert_eq!(plan.final_node_id, "task_4");
    assert_eq!(plan.steps.len(), 4);
    assert_eq!(plan.steps[0].lane, -1);
    assert_eq!(plan.steps[1].lane, 0);
    assert_eq!(plan.steps[2].lane, 1);
    assert_eq!(plan.steps[3].column, 2);
    assert!(plan.edges.iter().any(|edge| edge.source == "start" && edge.target == "task_1"));
    assert!(plan.edges.iter().any(|edge| edge.source == "task_3" && edge.target == "task_4"));
    assert!(plan.steps[3].system_prompt.contains("final task node"));
    assert!(plan.steps[3].user_prompt.contains("Task output:\n{{#task_1.answer#}}"));
    assert!(plan.steps[3].user_prompt.contains("Task output:\n{{#task_2.answer#}}"));
    assert!(plan.steps[3].user_prompt.contains("Task output:\n{{#task_3.answer#}}"));
}

#[test]
fn temporary_workflow_graph_helpers_encode_layout_types_and_model() {
    let step = super::workflow_step(
        "task_1".to_string(),
        "分析".to_string(),
        "执行分析".to_string(),
        2,
        -1,
        false,
    );
    let llm_data = super::temporary_workflow_llm_data(&step, Some(" local-model "));
    assert_eq!(llm_data["model"]["name"], "local-model");
    assert_eq!(llm_data["model"]["provider"], "vibewindow");
    assert!(super::temporary_workflow_llm_data(&step, Some("  ")).get("model").is_none());

    let node = super::temporary_workflow_node("task_1", llm_data, 2, -1);
    assert_eq!(node["height"], 126);
    assert_eq!(node["position"]["x"], 480);
    assert_eq!(node["position"]["y"], -30);
    assert_eq!(node["position"], node["positionAbsolute"]);

    let answer = super::temporary_workflow_node(
        "answer",
        super::temporary_workflow_answer_data("task_1"),
        3,
        0,
    );
    assert_eq!(answer["height"], 98);
    assert_eq!(answer["data"]["answer"], "{{#task_1.answer#}}");

    let edge = super::temporary_workflow_edge("task_1", "llm", "answer", "answer");
    assert_eq!(edge["id"], "task_1-source-answer-target");
    assert_eq!(edge["data"]["sourceType"], "llm");
    assert_eq!(edge["data"]["targetType"], "answer");
}

#[test]
fn temporary_workflow_node_assigns_start_template_and_default_heights() {
    let cases = [("start", 116), ("template", 118), ("template-transform", 118), ("tool", 100)];

    for (node_type, expected_height) in cases {
        let node = super::temporary_workflow_node(
            node_type,
            serde_json::json!({ "type": node_type }),
            0,
            0,
        );
        assert_eq!(node["height"], expected_height);
    }
}

#[test]
fn temporary_workflow_fingerprint_ignores_outer_whitespace_only() {
    let base = super::temporary_workflow_query_fingerprint("分析需求");

    assert_eq!(base, super::temporary_workflow_query_fingerprint("  分析需求\n"));
    assert_ne!(base, super::temporary_workflow_query_fingerprint("分析需求并实现"));
    assert_eq!(base.len(), 8);
    assert!(base.chars().all(|ch| ch.is_ascii_hexdigit()));
}

fn plan_run_events() -> Vec<vw_api_task::TaskPlanRunStreamEventDto> {
    use vw_api_task::TaskPlanRunStreamEventDto;

    vec![
        TaskPlanRunStreamEventDto::PlanningStarted {
            task_id: "task-1".to_string(),
            plan_dir: "/plans/task-1".to_string(),
            session_id: "task-1-plan".to_string(),
        },
        TaskPlanRunStreamEventDto::SessionDelta {
            task_id: "task-1".to_string(),
            session_id: "task-1-plan".to_string(),
            delta: "正在分析".to_string(),
        },
        TaskPlanRunStreamEventDto::SessionWaiting {
            task_id: "task-1".to_string(),
            session_id: "task-1-plan".to_string(),
            active_descendant_session_ids: vec!["task-1-plan-child".to_string()],
        },
        TaskPlanRunStreamEventDto::PlanCreated {
            task_id: "task-1".to_string(),
            plan_dir: "/plans/task-1".to_string(),
            plan_md_path: "/plans/task-1/plan.md".to_string(),
            prompt_md_path: "/plans/task-1/prompt.md".to_string(),
            tasks_json_path: "/plans/task-1/tasks.json".to_string(),
            subtask_count: 3,
            session_id: "task-1-plan".to_string(),
        },
        TaskPlanRunStreamEventDto::BatchStarted {
            task_id: "task-1".to_string(),
            batch: 3,
            subtask_ids: vec!["sub-1".to_string(), "sub-2".to_string()],
        },
        TaskPlanRunStreamEventDto::SubtaskStarted {
            task_id: "task-1".to_string(),
            batch: 3,
            subtask_id: "sub-1".to_string(),
            title: "实现入口".to_string(),
            task_file: "1-entry.md".to_string(),
            session_id: "task-1-sub-1".to_string(),
        },
        TaskPlanRunStreamEventDto::SubtaskFinished {
            task_id: "task-1".to_string(),
            batch: 3,
            subtask_id: "sub-1".to_string(),
            title: "实现入口".to_string(),
            task_file: "1-entry.md".to_string(),
            success: true,
            output: Some("完成".to_string()),
            error: None,
            session_id: "task-1-sub-1".to_string(),
        },
        TaskPlanRunStreamEventDto::SubtaskFinished {
            task_id: "task-1".to_string(),
            batch: 3,
            subtask_id: "sub-2".to_string(),
            title: "补测试".to_string(),
            task_file: "2-tests.md".to_string(),
            success: false,
            output: None,
            error: None,
            session_id: "task-1-sub-2".to_string(),
        },
        TaskPlanRunStreamEventDto::BatchFinished {
            task_id: "task-1".to_string(),
            batch: 3,
            subtask_ids: vec!["sub-1".to_string(), "sub-2".to_string()],
            success: false,
        },
        TaskPlanRunStreamEventDto::Blocked {
            task_id: "task-1".to_string(),
            batch: Some(3),
            subtask_id: None,
            reason: "等待输入".to_string(),
            session_id: "task-1-plan".to_string(),
        },
        TaskPlanRunStreamEventDto::Finished {
            task_id: "task-1".to_string(),
            plan_dir: "/plans/task-1".to_string(),
            status: "completed".to_string(),
            output: "全部完成".to_string(),
            session_id: Some("task-1-plan".to_string()),
        },
        TaskPlanRunStreamEventDto::Error { task_id: None, message: "连接失败".to_string() },
    ]
}

#[test]
fn plan_run_tool_block_exposes_plan_or_task_path() {
    let events = plan_run_events();
    let task_paths = events
        .iter()
        .map(|event| super::plan_run_tool_block(event, "/work/project"))
        .map(|block| {
            let payload = block
                .strip_prefix("tool workflow_node\n")
                .and_then(|value| value.strip_suffix('\n'))
                .expect("tool block payload");
            serde_json::from_str::<serde_json::Value>(payload).expect("tool block json")
        })
        .map(|payload| payload["metadata"]["task_path"].as_str().map(str::to_string))
        .collect::<Vec<_>>();

    assert_eq!(task_paths[0].as_deref(), Some("/plans/task-1"));
    assert_eq!(task_paths[1], None, "session delta has no new path metadata");
    assert_eq!(task_paths[3].as_deref(), Some("/plans/task-1"));
    let created_block = super::plan_run_tool_block(&events[3], "/work/project");
    let created_payload = created_block
        .strip_prefix("tool workflow_node\n")
        .and_then(|value| value.strip_suffix('\n'))
        .and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok())
        .expect("plan created tool block json");
    assert_eq!(created_payload["metadata"]["subtask_count"], 3);
    assert_eq!(task_paths[5].as_deref(), Some("1-entry.md"));
    assert_eq!(task_paths[6].as_deref(), Some("1-entry.md"));
}

#[test]
fn plan_run_tool_block_carries_session_directory() {
    let events = plan_run_events();
    let block = super::plan_run_tool_block(&events[5], "/work/event-project");
    let payload = block
        .strip_prefix("tool workflow_node\n")
        .and_then(|value| value.strip_suffix('\n'))
        .and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok())
        .expect("subtask tool block json");

    assert_eq!(payload["metadata"]["session_id"], "task-1-sub-1");
    assert_eq!(payload["metadata"]["session_directory"], "/work/event-project");
}

#[test]
fn goal_mode_stream_continues_after_negative_evaluation() {
    use vw_api_task::TaskPlanRunStreamEventDto;

    let rejected = TaskPlanRunStreamEventDto::GoalEvaluated {
        task_id: "task-goal".to_string(),
        turn: 1,
        achieved: false,
        reason: "验证未通过".to_string(),
        session_id: "task-goal-goal-eval-1".to_string(),
    };
    let finished = TaskPlanRunStreamEventDto::Finished {
        task_id: "task-goal".to_string(),
        plan_dir: "/plans/task-goal".to_string(),
        status: "completed".to_string(),
        output: "验证通过".to_string(),
        session_id: Some("task-goal-goal-2".to_string()),
    };

    assert!(!super::plan_run_event_is_terminal(&rejected));
    assert!(super::plan_run_event_is_terminal(&finished));
    assert_eq!(super::plan_run_event_status(&rejected), "running");
}

#[test]
fn desktop_plan_run_waiting_and_cancelled_events_keep_session_lifecycle_consistent() {
    use vw_api_task::TaskPlanRunStreamEventDto;

    let waiting = TaskPlanRunStreamEventDto::SessionWaiting {
        task_id: "task-2".to_string(),
        session_id: "task-2-sub-9".to_string(),
        active_descendant_session_ids: vec!["task-2-sub-9-child".to_string()],
    };
    let cancelled = TaskPlanRunStreamEventDto::Cancelled {
        task_id: "task-2".to_string(),
        session_id: Some("task-2-sub-9".to_string()),
    };

    assert_eq!(super::plan_run_event_status(&waiting), "waiting");
    assert!(!super::plan_run_event_is_terminal(&waiting));
    assert_eq!(super::plan_run_session_finished_id(&waiting), None);

    assert_eq!(super::plan_run_event_status(&cancelled), "cancelled");
    assert!(super::plan_run_event_is_terminal(&cancelled));
    assert_eq!(super::plan_run_session_finished_id(&cancelled), None);
    assert_eq!(super::plan_run_session_cancelled_id(&cancelled), Some("task-2-sub-9"));

    let waiting_block = super::plan_run_tool_block(&waiting, "/work/project");
    let cancelled_block = super::plan_run_tool_block(&cancelled, "/work/project");
    assert!(waiting_block.contains("\"status\":\"waiting\""));
    assert!(cancelled_block.contains("\"status\":\"cancelled\""));
    assert!(!cancelled_block.contains("\"status\":\"completed\""));
}

#[test]
fn plan_run_event_helpers_map_every_variant_and_failure_branch() {
    let events = plan_run_events();
    assert_eq!(
        events.iter().map(super::plan_run_event_type).collect::<Vec<_>>(),
        vec![
            "planning_started",
            "session_delta",
            "session_waiting",
            "plan_created",
            "batch_started",
            "subtask_started",
            "subtask_finished",
            "subtask_finished",
            "batch_finished",
            "blocked",
            "finished",
            "error",
        ]
    );
    assert_eq!(
        events.iter().map(super::plan_run_event_status).collect::<Vec<_>>(),
        vec![
            "running",
            "running",
            "waiting",
            "completed",
            "running",
            "running",
            "completed",
            "error",
            "error",
            "error",
            "completed",
            "error",
        ]
    );
    assert_eq!(super::plan_run_event_task_id(&events[11]), "unknown");
    assert_eq!(super::plan_run_tool_call_id(&events[0]), "plan-run-task-1-planning");
    assert_eq!(super::plan_run_tool_call_id(&events[1]), "plan-run-task-1-session-task-1-plan");
    assert_eq!(super::plan_run_tool_call_id(&events[2]), "plan-run-task-1-session-task-1-plan");
    assert_eq!(super::plan_run_tool_call_id(&events[4]), "plan-run-task-1-batch-3");
    assert_eq!(super::plan_run_tool_call_id(&events[8]), "plan-run-task-1-batch-3");
    assert_eq!(super::plan_run_tool_call_id(&events[5]), "plan-run-task-1-subtask-sub-1");
    assert_eq!(super::plan_run_tool_call_id(&events[9]), "plan-run-task-1-blocked-task");
    assert_eq!(super::plan_run_tool_call_id(&events[11]), "plan-run-unknown-error");

    assert_eq!(super::plan_run_event_summary(&events[1]), "规划会话");
    assert_eq!(super::plan_run_event_output_text(&events[1]), "正在分析");
    assert_eq!(super::plan_run_event_summary(&events[2]), "等待后代智能体");
    assert!(super::plan_run_event_output_text(&events[2]).contains("task-1-plan-child"));
    assert_eq!(super::plan_run_event_summary(&events[3]), "计划已创建 · 3 个子任务");
    assert_eq!(super::plan_run_event_summary(&events[7]), "批次 3 · 补测试 · 失败");
    assert!(super::plan_run_event_output_text(&events[4]).contains("sub-1, sub-2"));
    assert!(super::plan_run_event_output_text(&events[7]).ends_with("执行失败"));
    assert!(super::plan_run_event_output_text(&events[8]).contains("批次 3 执行失败"));
    assert_eq!(super::plan_run_event_output_text(&events[9]), "执行受阻: 等待输入");
}

#[test]
fn completed_batch_reuses_started_node_and_marks_it_completed() {
    use vw_api_task::TaskPlanRunStreamEventDto;

    let started = TaskPlanRunStreamEventDto::BatchStarted {
        task_id: "task-2".to_string(),
        batch: 4,
        subtask_ids: vec!["sub-9".to_string()],
    };
    let finished = TaskPlanRunStreamEventDto::BatchFinished {
        task_id: "task-2".to_string(),
        batch: 4,
        subtask_ids: vec!["sub-9".to_string()],
        success: true,
    };

    assert_eq!(super::plan_run_tool_call_id(&started), super::plan_run_tool_call_id(&finished));
    assert_eq!(super::plan_run_event_status(&finished), "completed");
    assert_eq!(super::plan_run_event_summary(&finished), "批次 4");
    assert!(super::plan_run_event_output_text(&finished).contains("批次 4 执行完毕"));
}

#[test]
fn plan_run_tool_block_serializes_error_and_metadata() {
    let events = plan_run_events();
    let failed = events
        .iter()
        .find(|event| {
            matches!(
                event,
                vw_api_task::TaskPlanRunStreamEventDto::SubtaskFinished {
                    success: false,
                    ..
                }
            )
        })
        .expect("failed subtask event");
    let block = super::plan_run_tool_block(failed, "/work/project");
    let payload_text = block
        .strip_prefix("tool workflow_node\n")
        .and_then(|value| value.strip_suffix('\n'))
        .expect("tool block payload");
    let payload: serde_json::Value = serde_json::from_str(payload_text).expect("tool block json");

    assert_eq!(payload["status"], "error");
    assert_eq!(payload["metadata"]["canonical_tool_id"], "workflow_node");
    assert_eq!(payload["metadata"]["plan_run"], true);
    assert_eq!(payload["metadata"]["event_type"], "subtask_finished");
    assert_eq!(payload["metadata"]["task_id"], "task-1");
    assert_eq!(payload["metadata"]["session_id"], "task-1-sub-2");
    assert_eq!(payload["metadata"]["title"], "补测试");
    assert!(payload["error"].as_str().is_some_and(|error| error.contains("执行失败")));

    let output: serde_json::Value =
        serde_json::from_str(payload["output"].as_str().expect("serialized preview output"))
            .expect("preview output json");
    assert!(output["answer"].as_str().is_some_and(|answer| answer.contains("2-tests.md")));
}

#[test]
fn plan_run_tool_block_uses_explicit_title_fallback_for_blank_subtask_title() {
    use vw_api_task::TaskPlanRunStreamEventDto;

    let event = TaskPlanRunStreamEventDto::SubtaskStarted {
        task_id: "task-2".to_string(),
        batch: 4,
        subtask_id: "sub-9".to_string(),
        title: "   ".to_string(),
        task_file: "9-verify.md".to_string(),
        session_id: "task-2-sub-9".to_string(),
    };
    let block = super::plan_run_tool_block(&event, "/work/project");
    let payload_text = block
        .strip_prefix("tool workflow_node\n")
        .and_then(|value| value.strip_suffix('\n'))
        .expect("tool block payload");
    let payload: serde_json::Value = serde_json::from_str(payload_text).expect("tool block json");

    assert_eq!(payload["metadata"]["title"], "子任务 · sub-9");
}

#[test]
fn plan_run_started_messages_register_planning_and_execution_sessions() {
    use vw_api_task::TaskPlanRunStreamEventDto;

    let planning = TaskPlanRunStreamEventDto::PlanningStarted {
        task_id: "task-2".to_string(),
        plan_dir: "/tmp/plan".to_string(),
        session_id: "task-2-plan".to_string(),
    };
    let subtask = TaskPlanRunStreamEventDto::SubtaskStarted {
        task_id: "task-2".to_string(),
        batch: 4,
        subtask_id: "sub-9".to_string(),
        title: "   ".to_string(),
        task_file: "9-verify.md".to_string(),
        session_id: "task-2-sub-9".to_string(),
    };

    let planning_message =
        super::plan_run_session_started_message(&planning, 42, "main", "/tmp/project", "需求")
            .expect("planning registration message");
    let subtask_message =
        super::plan_run_session_started_message(&subtask, 42, "main", "/tmp/project", "需求")
            .expect("subtask registration message");

    match planning_message {
        super::StreamMessage::PlanRunSessionStarted {
            title_feedback: _,
            parent_request_id,
            parent_session_id,
            session_id,
            title,
            directory,
            query,
        } => {
            assert_eq!(parent_request_id, 42);
            assert_eq!(parent_session_id, "main");
            assert_eq!(session_id, "task-2-plan");
            assert_eq!(title, "规划 · task-2");
            assert_eq!(directory, "/tmp/project");
            assert_eq!(query, "需求");
        }
        other => panic!("expected planning registration, got {other:?}"),
    }

    match subtask_message {
        super::StreamMessage::PlanRunSessionStarted {
            title_feedback: _,
            session_id,
            title,
            query,
            ..
        } => {
            assert_eq!(session_id, "task-2-sub-9");
            assert_eq!(title, "子任务 · sub-9");
            assert_eq!(query, "子任务 · sub-9");
        }
        other => panic!("expected subtask registration, got {other:?}"),
    }
}

#[test]
fn plan_run_blocked_subtask_and_success_without_output_use_stable_payloads() {
    use vw_api_task::TaskPlanRunStreamEventDto;

    let blocked = TaskPlanRunStreamEventDto::Blocked {
        task_id: "task-2".to_string(),
        batch: Some(4),
        subtask_id: Some("sub-9".to_string()),
        reason: "需要审批".to_string(),
        session_id: "task-2-sub-9".to_string(),
    };
    assert_eq!(super::plan_run_tool_call_id(&blocked), "plan-run-task-2-blocked-sub-9");
    assert_eq!(super::plan_run_event_summary(&blocked), "执行受阻");
    assert_eq!(super::plan_run_event_output_text(&blocked), "执行受阻: 需要审批");

    let success_without_output = TaskPlanRunStreamEventDto::SubtaskFinished {
        task_id: "task-2".to_string(),
        batch: 4,
        subtask_id: "sub-10".to_string(),
        title: "验证".to_string(),
        task_file: "10-verify.md".to_string(),
        success: true,
        output: None,
        error: Some("ignored".to_string()),
        session_id: "task-2-sub-10".to_string(),
    };
    let output = super::plan_run_event_output_text(&success_without_output);
    assert!(output.starts_with("子任务完成，任务文件已处理: 10-verify.md\n"));
    assert!(!output.contains("ignored"));

    let block = super::plan_run_tool_block(&blocked, "/work/project");
    let payload_text = block
        .strip_prefix("tool workflow_node\n")
        .and_then(|value| value.strip_suffix('\n'))
        .expect("tool block payload");
    let payload: serde_json::Value = serde_json::from_str(payload_text).expect("tool block json");
    assert_eq!(payload["status"], "error");
    assert_eq!(payload["metadata"]["event_type"], "blocked");
    assert_eq!(payload["metadata"]["session_id"], "task-2-sub-9");
    assert!(payload["error"].as_str().is_some_and(|error| error.contains("需要审批")));
}

#[test]
fn plan_run_subtask_validation_failure_is_distinct_from_execution_failure() {
    use vw_api_task::TaskPlanRunStreamEventDto;

    let validation_failure = TaskPlanRunStreamEventDto::SubtaskFinished {
        task_id: "task-2".to_string(),
        batch: 4,
        subtask_id: "sub-11".to_string(),
        title: "验收".to_string(),
        task_file: "11-accept.md".to_string(),
        success: false,
        output: Some("实现已返回".to_string()),
        error: Some("缺少验证结果".to_string()),
        session_id: "task-2-sub-11".to_string(),
    };
    let output = super::plan_run_event_output_text(&validation_failure);
    assert!(output.contains("子任务验收未通过，任务文件待修正: 11-accept.md"));
    assert!(output.contains("缺少验证结果"));

    let execution_failure = TaskPlanRunStreamEventDto::SubtaskFinished {
        task_id: "task-2".to_string(),
        batch: 4,
        subtask_id: "sub-11".to_string(),
        title: "验收".to_string(),
        task_file: "11-accept.md".to_string(),
        success: false,
        output: None,
        error: Some("会话中断".to_string()),
        session_id: "task-2-sub-11".to_string(),
    };
    let output = super::plan_run_event_output_text(&execution_failure);
    assert!(output.contains("子任务失败，任务文件保留: 11-accept.md"));
    assert!(output.contains("会话中断"));
}

#[test]
fn workflow_event_defaults_and_incomplete_frames_are_safe() {
    assert!(matches!(
        super::parse_workflow_chat_messages_event(serde_json::json!({
            "event": "workflow_finished",
            "data": {"status": "failed"}
        })),
        super::WorkflowChatMessagesEvent::Error(error) if error == "workflow failed"
    ));
    assert!(matches!(
        super::parse_workflow_chat_messages_event(serde_json::json!({"event": "error"})),
        super::WorkflowChatMessagesEvent::Error(error) if error == "workflow stream failed"
    ));
    assert!(matches!(
        super::parse_workflow_chat_messages_event(serde_json::json!({
            "event": "text_chunk",
            "answer": "fallback"
        })),
        super::WorkflowChatMessagesEvent::Delta(text) if text == "fallback"
    ));

    let mut incomplete = "data: partial".to_string();
    assert!(super::take_next_workflow_stream_payload(&mut incomplete).is_none());
    assert_eq!(incomplete, "data: partial");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn apply_workflow_auth_ignores_blank_skey() {
    let client = reqwest::Client::new();
    let endpoint = gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1)
        .with_auth(gateway_endpoint::GatewayAuth { skey: Some("   ".to_string()) });
    let request = super::apply_workflow_auth(client.post("http://127.0.0.1/"), &endpoint)
        .build()
        .expect("request should build");
    assert!(!request.headers().contains_key(reqwest::header::AUTHORIZATION));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn workflow_mode_without_project_root_emits_error_without_network() {
    use iced::futures::StreamExt;

    let req = super::AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id: 43,
        session: "workflow-session".to_string(),
        query: "规划并执行任务".to_string(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: crate::message::chat::request::AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled: true,
        goal_mode_enabled: false,
        history: Vec::new(),
    };

    let mut stream = super::agent_stream(&req, desktop_config::ConfigAccess::new(gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1), None), gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1));
    let message = stream.next().await.expect("workflow root validation message");

    match message {
        super::StreamMessage::AgentStreamError(id, error) => {
            assert_eq!(id, 43);
            assert_eq!(error, "启用工作流执行需要先选择项目根目录");
        }
        _ => panic!("missing project root should emit AgentStreamError"),
    }
}

fn sample_agent_request(
    workflow_mode_enabled: bool,
    goal_mode_enabled: bool,
    root: Option<&str>,
) -> super::AgentRequest {
    super::AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id: 77,
        session: "route-session".to_string(),
        query: "do the work".to_string(),
        root: root.map(str::to_string),
        model: Some("demo-model".to_string()),
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: crate::message::chat::request::AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled,
        goal_mode_enabled,
        history: Vec::new(),
    }
}

#[test]
fn gateway_request_options_include_input_source() {
    let request = sample_agent_request(false, true, None);
    let rpc_id = super::desktop_stream_request_id(&request);
    let options = super::gateway_request_options(&request, &rpc_id, "America/New_York")
        .expect("request options");

    assert_eq!(
        options["_vw_input_source"],
        serde_json::json!({
            "kind": "user",
            "rpcId": rpc_id,
            "clientTimeZone": "America/New_York",
        })
    );
}

#[test]
fn gateway_request_options_preserve_stored_session_full_access() {
    let mut request = sample_agent_request(false, false, None);
    request.full_access_enabled = None;
    let options = super::gateway_request_options(&request, "rpc", "UTC").unwrap();
    assert!(options.get("full_access").is_none());

    request.full_access_enabled = Some(false);
    let options = super::gateway_request_options(&request, "rpc", "UTC").unwrap();
    assert_eq!(options["full_access"], false);
}

#[test]
fn goal_only_does_not_activate_task_plan_run() {
    assert!(!super::task_plan_run_active(false, false), "goal alone must not enter task_plan_run");
    let request = sample_agent_request(false, true, None);
    let plan_run = super::build_task_plan_run_request(&request)
        .expect("goal-only without root must not demand project root");
    assert!(plan_run.is_none(), "goal-only must stay on ordinary chat");
    assert!(super::lightweight_goal_active(false, false));
    assert!(!super::lightweight_goal_active(true, false));
}

#[test]
fn lightweight_goal_gate_is_structural_and_language_agnostic() {
    let mut request = sample_agent_request(false, true, None);
    for query in ["帮我分析一下", "Please take a look", "これを見て", "حلّل هذا"]
    {
        request.query = query.to_string();
        assert!(
            super::lightweight_goal_enabled_for_request(&request),
            "goal mode must be enabled independently of query language: {query}"
        );
    }

    request.goal_mode_enabled = false;
    assert!(!super::lightweight_goal_enabled_for_request(&request));
    request.goal_mode_enabled = true;
    request.workflow_mode_enabled = true;
    assert!(!super::lightweight_goal_enabled_for_request(&request));
    request.workflow_mode_enabled = false;
    request.resume_history_only = true;
    assert!(!super::lightweight_goal_enabled_for_request(&request));
}

#[test]
fn lightweight_goal_mode_finishes_without_secondary_evaluation() {
    let request = sample_agent_request(false, true, Some("/tmp/project"));
    let options = super::gateway_request_options(&request, "desktop-goal-request", "Asia/Shanghai")
        .expect("goal mode options");

    assert_eq!(options.get("goal_mode").and_then(|value| value.as_bool()), Some(true));
    assert_eq!(
        SOURCE.matches("gateway_chat_stream::stream_chat").count(),
        1,
        "ordinary goal mode must send only the main chat request"
    );
    assert!(SOURCE.contains("AgentStreamDone"));
    assert!(
        !SOURCE.contains("\"goal_evaluation\": true")
            && !SOURCE.contains("独立会话决策器")
            && !SOURCE.contains("build_lightweight_goal_continuation_prompt"),
        "ordinary goal mode must not send an evaluator request or a continuation prompt"
    );
}

#[cfg(any())]
#[test]
fn lightweight_goal_continues_until_evaluation_passes() {
    let rejected = super::resolve_lightweight_goal_turn(
        "已改代码，但还没跑测试",
        r#"{"status":"continue","reason":"缺少验证退出码证据"}"#,
    );
    assert!(matches!(
        rejected,
        super::LightweightGoalNext::Continue { reason } if reason.contains("缺少验证退出码")
    ));

    let continuation =
        super::build_lightweight_goal_continuation_prompt("修复登录超时", "缺少验证退出码证据");
    assert!(continuation.contains("目标续轮"));
    assert!(continuation.contains("修复登录超时"));
    assert!(!continuation.contains("编号任务文件"));

    let passed = super::resolve_lightweight_goal_turn(
        "验证通过，exit 0",
        r#"{"status":"complete","reason":"验证退出码为 0"}"#,
    );
    assert!(matches!(
        passed,
        super::LightweightGoalNext::Complete { reason } if reason.contains("验证退出码")
    ));

    let fenced = super::resolve_lightweight_goal_turn(
        "验证通过，exit 0",
        "```json\n{\"status\":\"complete\",\"reason\":\"验证退出码为 0\"}\n```",
    );
    assert!(matches!(
        fenced,
        super::LightweightGoalNext::Complete { reason } if reason.contains("验证退出码")
    ));

    let needs_input = super::resolve_lightweight_goal_turn(
        "请上传需要分析的图片。",
        r#"{"status":"needs_input","reason":"缺少用户要分析的图片"}"#,
    );
    assert!(matches!(
        needs_input,
        super::LightweightGoalNext::NeedsInput { reason } if reason.contains("图片")
    ));

    let empty = super::resolve_lightweight_goal_turn("已执行一轮", "");
    assert!(matches!(
        empty,
        super::LightweightGoalNext::Continue { reason }
            if reason.contains("独立验收未返回结论")
                && !reason.contains("目标验收基础设施错误")
    ));

    let mut last_error = None;
    let mut repeated = 0_u8;
    let first = super::lightweight_goal_infrastructure_continue(
        "gateway stream failed: 500",
        &mut last_error,
        &mut repeated,
    );
    assert!(matches!(
        first,
        super::LightweightGoalNext::Continue { reason }
            if reason.contains("目标验收基础设施错误：")
    ));
    let second = super::lightweight_goal_infrastructure_continue(
        "gateway stream failed: 500",
        &mut last_error,
        &mut repeated,
    );
    assert!(matches!(second, super::LightweightGoalNext::Continue { .. }));
    let third = super::lightweight_goal_infrastructure_continue(
        "gateway stream failed: 500",
        &mut last_error,
        &mut repeated,
    );
    assert!(matches!(
        third,
        super::LightweightGoalNext::Blocked { reason }
            if reason.contains("连续三轮出现相同基础设施错误")
    ));

    let mut last_evaluation_error = None;
    let mut repeated_evaluation_errors = 0_u8;
    let skipped_evaluation = super::resolve_lightweight_goal_turn_with_infrastructure_guard(
        "已执行一轮",
        "模型返回了说明文字而不是 JSON",
        &mut last_evaluation_error,
        &mut repeated_evaluation_errors,
    );
    assert!(matches!(
        skipped_evaluation,
        super::LightweightGoalNext::Skipped { reason } if reason.contains("目标验收已跳过")
    ));
    assert_eq!(repeated_evaluation_errors, 0);

    for _ in 0..2 {
        let next = super::resolve_lightweight_goal_turn_with_infrastructure_guard(
            "已执行一轮",
            "```json\n{\"status\":\"unknown\",\"reason\":\"无效状态\"}\n```",
            &mut last_evaluation_error,
            &mut repeated_evaluation_errors,
        );
        assert!(matches!(
            next,
            super::LightweightGoalNext::Continue { reason }
                if reason.contains("目标评估器 status 无效")
        ));
    }
    let blocked_evaluation = super::resolve_lightweight_goal_turn_with_infrastructure_guard(
        "已执行一轮",
        "```json\n{\"status\":\"unknown\",\"reason\":\"无效状态\"}\n```",
        &mut last_evaluation_error,
        &mut repeated_evaluation_errors,
    );
    assert!(matches!(
        blocked_evaluation,
        super::LightweightGoalNext::Blocked { reason }
            if reason.contains("连续三轮出现相同基础设施错误")
    ));

    assert!(
        SOURCE.contains("desktop_stream_request_id_for_turn")
            && SOURCE.contains("lightweight_goal_infrastructure_continue")
            && SOURCE.contains("resolve_lightweight_goal_turn_with_infrastructure_guard")
            && SOURCE.contains("collect_lightweight_goal_evaluation")
            && SOURCE.contains("\"disable_tools\": true")
            && SOURCE.contains("\"max_output_tokens\": 256")
            && SOURCE.contains("goal_terminal_sent")
            && !SOURCE.contains("[目标续轮] {reason}")
            && !SOURCE.contains("目标验收失败：{error}"),
        "goal eval must guard invalid JSON, disable tools, and always emit a terminal event"
    );

    let request = sample_agent_request(false, true, Some("/tmp/project"));
    let options = super::gateway_request_options(&request, "desktop-goal-request", "Asia/Shanghai")
        .expect("goal-only options");
    assert_eq!(options.get("goal_mode").and_then(|value| value.as_bool()), Some(true));
    assert!(
        super::build_task_plan_run_request(&request).expect("goal-only").is_none(),
        "goal-only continuation must not create task_plan_run / plan directory"
    );
}

#[cfg(any())]
#[test]
fn lightweight_goal_stops_on_explicit_blocker() {
    let blocked = super::resolve_lightweight_goal_turn(
        "状态：已阻塞\n阻塞原因：缺少部署凭据，需要用户输入\n",
        r#"{"status":"continue","reason":"不应再评估"}"#,
    );
    assert!(matches!(
        blocked,
        super::LightweightGoalNext::Blocked { reason } if reason.contains("缺少部署凭据")
    ));

    assert!(matches!(
        super::lightweight_goal_next_action(
            super::LightweightGoalEvaluation::Continue,
            "还差一步",
            Some("需要用户提供 API key")
        ),
        super::LightweightGoalNext::Blocked { reason } if reason.contains("API key")
    ));
}

#[test]
fn workflow_enabled_builds_plan_run_request_without_mode() {
    assert!(super::task_plan_run_active(true, false));
    assert!(!super::task_plan_run_active(true, true));
    assert!(!super::task_plan_run_active(false, false));

    let with_goal = sample_agent_request(true, true, Some("/tmp/project"));
    let plan_run = super::build_task_plan_run_request(&with_goal)
        .expect("workflow+goal with root should build plan-run")
        .expect("workflow+goal must construct TaskPlanRunRequest");
    assert_eq!(plan_run.query, with_goal.query);
    assert_eq!(plan_run.root, "/tmp/project");

    let without_goal = sample_agent_request(true, false, Some("/tmp/project"));
    let plan_run = super::build_task_plan_run_request(&without_goal)
        .expect("workflow with root should build plan-run")
        .expect("workflow must construct TaskPlanRunRequest");
    assert_eq!(plan_run.query, without_goal.query);
    assert_eq!(plan_run.root, "/tmp/project");
}

#[test]
fn parse_usage_defaults_invalid_and_partial_values() {
    let partial = super::parse_usage(Some(&serde_json::json!({
        "prompt_tokens": "invalid",
        "total_tokens": 99
    })));
    assert_eq!(partial.input_tokens, 0);
    assert_eq!(partial.output_tokens, 0);
    assert_eq!(partial.cached_tokens, 0);
    assert_eq!(partial.reasoning_tokens, 0);

    let invalid_desktop = super::parse_usage(Some(&serde_json::json!({"input_tokens": "invalid"})));
    assert_eq!(invalid_desktop, session_ui_types::TokenUsage::default());
}

#[test]
fn recovery_notice_gateway_payload_keeps_request_and_rejects_other_session() {
    let payload = serde_json::json!({"type":"chat.model_recovery", "session_id":"notice", "phase":"waiting", "attempt":1, "max_attempts":3, "wait_ms":500, "reason":"配置暂时不可读", "next_action":"检查模型配置"});
    let Some(
        super::StreamMessage::AgentModelRecovery(id, event)) = super::chat_model_recovery_message(42, "notice", &payload)
    else {
        panic!("expected recovery message");
    };
    assert_eq!(id, 42);
    assert_eq!(event.reason, "配置暂时不可读");
    assert!(super::chat_model_recovery_message(42, "other", &payload).is_none());
    assert!(super::chat_model_recovery_message(42, "notice", &serde_json::json!({})).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn committed_stream_error_delivers_confirmed_ids_to_desktop() {
    use iced::futures::StreamExt;
    use super::StreamMessage;

    let request = sample_agent_request(false, false, None);
    let (endpoint, server) = spawn_workflow_stream_response(
        "200 OK",
        concat!(
            "id: 1\ndata: {\"type\":\"chat.failed_turn_persisted\",\"session_id\":\"route-session\",\"message_id\":\"assistant-id\",\"parent_message_id\":\"user-id\"}\n\n",
            "id: 2\ndata: {\"type\":\"chat.error\",\"error\":\"model failed\"}\n\n",
        ).into(),
    );
    let config = desktop_config::ConfigAccess::new(
        gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1), None,
    );
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        super::agent_stream(&request, config, endpoint).collect::<Vec<_>>(),
    )
    .await
    .expect("gateway should deliver the terminal error");
    server.join().unwrap();

    assert!(matches!(
        output.as_slice(),
        [StreamMessage::AgentStreamTurnFailed { id, error, assistant_id, user_id }]
            if *id == request.id && error == "model failed"
                && assistant_id == "assistant-id" && user_id == "user-id"
    ), "{output:?}");
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn pending_guide_handoff_keeps_streaming_until_desktop_releases_request() {
    use iced::futures::StreamExt;
    use std::time::Duration;
    use super::StreamMessage;
    use crate::session::agent::{clear_pending_guide_handoff, mark_pending_guide_handoff};

    let mut request = sample_agent_request(false, false, None);
    request.id = 78_001;
    let (endpoint, server) = spawn_workflow_stream_response(
        "200 OK",
        concat!(
            "id: 1\ndata: {\"type\":\"chat.post_tool_round\",\"step_index\":1}\n\n",
            "id: 2\ndata: {\"type\":\"chat.delta\",\"delta\":\"background reply\"}\n\n",
            "id: 3\ndata: {\"type\":\"chat.done\",\"message_id\":\"assistant-id\"}\n\n",
        ).into(),
    );
    let config = desktop_config::ConfigAccess::new(
        gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1), None,
    );
    mark_pending_guide_handoff(request.id);
    let output = tokio::time::timeout(
        Duration::from_secs(5),
        super::agent_stream(&request, config, endpoint).collect::<Vec<_>>(),
    ).await;
    clear_pending_guide_handoff(request.id);
    let output = output.expect("gateway should finish the original stream");
    server.join().unwrap();

    assert!(output.iter().any(|event| matches!(event, StreamMessage::AgentPostToolRound(78_001, _, 1))));
    assert!(output.iter().any(|event| matches!(
        event, StreamMessage::AgentStreamDelta(78_001, reply) if reply == "background reply"
    )));
    assert!(matches!(output.last(), Some(StreamMessage::AgentStreamDone(78_001, ..))));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn chat_knowledge_request_queue_and_retry() {
    use crate::message::chat::{
        request::ChatSendBehavior,
        send_input::{SendInputEffect, prepare_send_input},
    };
    use desktop_chat_tools::state::KnowledgeEntry;
    let mut runtime = crate::session::agent::SessionRuntimeState::<()>::default();
    let endpoint = gateway_endpoint::GatewayEndpoint::new("localhost", 1234);
    let scope = crate::session::runtime::knowledge_scope(&endpoint);
    let selection = &mut runtime.tool_selector.knowledge;
    selection.restore(&scope, "draft-id", vec!["kb".into(), "gone".into()]);
    assert!(selection.validated_snapshot().is_none());
    let refresh = selection.begin_refresh();
    selection.finish_refresh(
        &refresh,
        Some(vec![KnowledgeEntry {
            document_count: 0,
            chunk_count: 0,
            id: "kb".into(),
            name: "private title".into(),
            description: "private content".into(),
        }]),
    );
    let snapshot = selection.validated_snapshot().unwrap();
    let _ = selection.confirm_draft(snapshot, "Use the selected knowledge base.".into());
    assert!(selection.snapshot().is_empty());
    runtime.input_editor = iced::widget::text_editor::Content::with_text("first");
    let SendInputEffect::Send(item) = prepare_send_input(
        &mut runtime,
        &mut vec![],
        None,
        None,
        false,
        ChatSendBehavior::Queue,
        1,
    ) else {
        panic!("expected queued turn")
    };
    assert!(runtime.tool_selector.knowledge.take_draft().is_none());
    runtime.tool_selector.knowledge.restore(&scope, "other", vec!["other-id".into()]);
    let query = item.query.clone();
    assert_eq!(query, "first");
    let req = item.into_request(1, "draft-id".into(), query, vec![], None);
    let mut body = gateway_chat_stream::GatewayChatStreamRequest {
        session_id: Some("draft-id".to_string().into()),
        messages: vec![serde_json::json!({"role": "user", "content": req.query})],
        ..Default::default()
    };
    super::apply_knowledge(&mut body, &req, &endpoint, false).unwrap();
    let first = capture_replay(body).await;
    let json: serde_json::Value =
        serde_json::from_str(first.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(json["options"]["knowledge_dataset_ids"], serde_json::json!(["kb"]));
    assert_eq!(json["messages"][0]["content"], "first");
    assert!(!first.contains("private"));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn desktop_first_response_disconnect_replays_the_same_request_and_session() {
    let first = capture_replay(gateway_chat_stream::GatewayChatStreamRequest {
        session_id: Some("draft-id".to_string().into()),
        messages: vec![serde_json::json!({"role": "user", "content": "first"})],
        ..Default::default()
    })
    .await;
    assert!(!first.contains("knowledge_dataset_ids"));
}

#[cfg(not(target_arch = "wasm32"))]
async fn capture_replay(body: gateway_chat_stream::GatewayChatStreamRequest) -> String {
    use gateway_chat_stream::GatewayChatStreamEvent;
    use vw_gateway_client::GatewayClient;
    let mut reconnect = super::GatewayReconnectState::new("draft-turn".to_string());
    let (endpoint, first_request) = spawn_workflow_stream_response(
        "200 OK",
        "id: 1\ndata: {\"type\":\"chat.delta\",\"delta\":\"partial\"}\n\n".into(),
    );
    let mut cursor = None;
    let result = GatewayClient::stream_chat_resumable(
        &endpoint,
        Some("/project/worktree"),
        &body,
        &reconnect.resume(),
        |event| {
            cursor = Some(event.id);
            true
        },
    )
    .await;
    assert!(matches!(
        reconnect.finish_attempt(result, cursor.is_some(), cursor, None),
        super::GatewayStreamNext::Retry(_)
    ));
    assert_eq!(cursor, Some(1));

    let (endpoint, replay_request) = spawn_workflow_stream_response(
        "200 OK",
        "id: 2\ndata: {\"type\":\"chat.done\",\"message_id\":\"assistant-id\"}\n\n".into(),
    );
    let mut done = false;
    let result = GatewayClient::stream_chat_resumable(
        &endpoint,
        Some("/project/worktree"),
        &body,
        &reconnect.resume(),
        |event| {
            done = matches!(event.event, GatewayChatStreamEvent::Done { .. });
            true
        },
    )
    .await;
    assert_eq!(
        reconnect.finish_attempt(result, done, Some(2), None),
        super::GatewayStreamNext::Terminal
    );
    assert!(done);

    let first = first_request.join().unwrap().to_ascii_lowercase();
    let replay = replay_request.join().unwrap().to_ascii_lowercase();
    assert!(first.contains("x-vw-stream-request-id: draft-turn"));
    assert!(replay.contains("x-vw-stream-request-id: draft-turn"));
    assert!(!first.contains("last-event-id:"));
    assert!(replay.contains("last-event-id: 1"));
    assert!(first.contains(r#""session_id":"draft-id""#));
    assert!(replay.contains(r#""session_id":"draft-id""#));
    assert_eq!(first.split_once("\r\n\r\n").unwrap().1, replay.split_once("\r\n\r\n").unwrap().1);
    first
}

#[test]
fn chat_knowledge_request_mode_and_account_isolation() {
    let endpoint = gateway_endpoint::GatewayEndpoint::new("localhost", 1234);
    for mode in ["employee", "acp", "history", "workflow", "account", "profile", "session"] {
        let mut req = sample_agent_request(mode == "workflow", false, None);
        req.knowledge = Some(desktop_chat_tools::state::KnowledgeSnapshot {
            scope: crate::session::runtime::knowledge_scope(&endpoint),
            session: req.session.clone(),
            ids: vec!["kb".into()],
        });
        if mode == "session" {
            req.session = "other".into();
        }
        req.acp_test = mode == "acp";
        req.resume_history_only = mode == "history";
        if mode == "profile" {
            req.agent = Some(crate::session::agent::EMPLOYEE_CHAT_PROFILE.into());
        }
        let mut target = endpoint.clone();
        if mode == "account" {
            target = target.with_user_id(vw_api_transport::id::UserId::new("other").unwrap());
        }
        let mut body = gateway_chat_stream::GatewayChatStreamRequest::default();
        super::apply_knowledge(&mut body, &req, &target, mode == "employee").unwrap();
        assert!(body.options.is_none(), "{mode}");
    }
}

#[test]
fn chat_knowledge_request_preferences_restore_and_clear() {
    use crate::session::runtime::{knowledge_key, knowledge_preferences};
    use desktop_chat_tools::state::{KnowledgeEntry, KnowledgeRefresh, KnowledgeSelection};
    let a = knowledge_key("tenant", "a");
    let b = knowledge_key("tenant", "b");
    let other = knowledge_key("other", "a");
    let cfg = serde_json::json!({
        "session_knowledge_dataset_ids": {(a.clone()): ["one"], (b.clone()): ["two"], (other.clone()): ["three"]}
    });
    let saved = knowledge_preferences(&cfg);
    let mut selection = KnowledgeSelection::default();
    for (scope, session, key, id) in [
        ("tenant", "a", &a, "one"),
        ("tenant", "b", &b, "two"),
        ("other", "a", &other, "three"),
        ("tenant", "a", &a, "one"),
    ] {
        selection.restore(scope, session, saved[key].clone());
        let pending = selection.begin_refresh();
        assert_eq!(selection.finish_refresh(&pending, None), KnowledgeRefresh::Failed);
        assert!(selection.validated_snapshot().is_none());
        let pending = selection.begin_refresh();
        selection.finish_refresh(
            &pending,
            Some(vec![KnowledgeEntry {
                document_count: 0,
                chunk_count: 0,
                id: id.into(),
                name: "same".into(),
                description: String::new(),
            }]),
        );
        let snapshot = selection.validated_snapshot().unwrap();
        assert_eq!(snapshot.scope, scope);
        assert_eq!(snapshot.session, session);
        assert_eq!(snapshot.ids, vec![id]);
        selection.clear();
        assert!(selection.validated_snapshot().is_none());
    }
}

#[test]
fn acp_native_17_gateway_stream_keeps_typed_values_and_omits_inheritance() {
    use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::*};
    let mut request = sample_agent_request(false, false, Some("/repo"));
    request.model = None;
    request.acp_test = true;
    request.acp_model_source = AcpModelSource::CliLocal;
    request.acp_agent = Some("local".into());
    assert!(super::gateway_request_options(&request, "rpc", "UTC").unwrap().get("acp_native_selection").is_none());
    request.acp_native_selection = Some(AcpNativeSelection {
        backend: "local".into(),
        values: vec![AcpNativeEntry {
            address: AcpNativeAddress::Config("fast".into()), value: AcpNativeValue::Boolean(false),
        }],
    });
    let options = super::gateway_request_options(&request, "rpc", "UTC").unwrap();
    assert_eq!(options["acp_native_selection"]["values"][0]["value"], false);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn collab_29_wire_body_replay_corruption_and_plain_chat() {
    use super::StreamMessage;
    use iced::futures::StreamExt;
    use serde_json::{Value, json};
    let mut req = sample_agent_request(false, false, Some("/repo"));
    req.query = "/collab 请@甲 看图".into();
    req.collaboration = Some(crate::message::chat::request::CollaborationSend {
        mode: vw_api_session::CollaborationMode::Plan,
        nonce: 5,
        new_parent: false,
        draft: session_ui_types::CollaborationDraftSnapshot {
            body: req.query.clone(),
            mentions: vec![vw_api_session::CollaborationMention {
                key: "a".into(),
                label: "@甲".into(),
                start: "/collab 请".len(),
                end: "/collab 请@甲".len(),
            }],
            ..Default::default()
        },
        attachments: vec!["图.png".into()],
        layout: None,
        skills: vec!["review".into()],
        tools: vec![],
        shiju_skills: vec![],
    });
    let rpc = super::desktop_stream_request_id(&req);
    let frame = json!({"type":"chat.collaboration","request_id":rpc,"parent_session_id":req.session,
        "parent_message_id":"user","run_id":"r","seq":1,"plan_version":1,"status":"running",
        "created_at_ms":1,"updated_at_ms":1,"summary":"","actions":[],"changed_attempts":[]});
    for plain in [false, true] {
        if plain {
            req.collaboration = None;
            req.query = "请@甲 看图".into();
        }
        let data = if plain {
            "id: 1\ndata: {\"type\":\"chat.done\"}\n\n".to_string()
        } else {
            format!(
                "id: 1\ndata: {frame}\n\nid: 2\ndata: {frame}\n\nid: 3\ndata: {{\"type\":\"chat.collaboration\"}}\n\n"
            )
        };
        let (endpoint, server) = spawn_workflow_stream_response("200 OK", data);
        let config = desktop_config::ConfigAccess::new(
            gateway_endpoint::GatewayEndpoint::new("127.0.0.1", 1),
            None,
        );
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            super::agent_stream(&req, config, endpoint).collect::<Vec<_>>(),
        )
        .await
        .unwrap();
        let raw = server.join().unwrap();
        let (headers, payload) = raw.split_once("\r\n\r\n").unwrap();
        let body: Value = serde_json::from_str(payload).unwrap();
        if plain {
            assert!(headers.starts_with("POST /v1/chat/stream"));
            assert!(body["options"].get("collaboration").is_none());
            continue;
        }
        assert!(headers.starts_with("POST /v1/chat/collaboration/stream"));
        assert!(headers.contains(&rpc));
        assert_eq!(body["messages"][0]["content"][0]["text"], req.query);
        assert!(payload.contains("[IMAGE:图.png]") && payload.contains("review"));
        assert_eq!(
            body["options"]["collaboration"]["selection"]["mentions"][0]["start"],
            "/collab 请".len()
        );
        assert!(body["options"].get("_vw_input_source").is_none());
        assert!(
            matches!(&output[..], [StreamMessage::AgentCollaboration(_, snapshot), StreamMessage::AgentStreamError(..)]
            if snapshot.run.parent_message_id == "user" && snapshot.run.request_id == rpc)
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn collab_29_gap_requires_authorized_snapshot_before_advancing() {
    use serde_json::json;
    use session_ui_types::{CollaborationUpdate, CollaborationView};
    let delta: vw_api_session::CollaborationDelta = serde_json::from_value(json!({
        "request_id":"req", "parent_session_id":"s", "parent_message_id":"m",
        "run_id":"run", "seq":3, "plan_version":1, "status":"running",
        "created_at_ms":1, "updated_at_ms":3, "summary":"", "actions":[], "changed_attempts":[]
    }))
    .unwrap();
    let mut view = CollaborationView::default();
    assert_eq!(view.apply_delta(delta.clone()), CollaborationUpdate::RequestSnapshot);
    let (endpoint, server) = spawn_workflow_stream_response("403 Forbidden", "{}".into());
    assert_eq!(
        super::repair_collaboration(&endpoint, Some("/repo"), &delta.run, &mut view).await,
        Err("denied")
    );
    assert!(server.join().unwrap().starts_with("GET /v1/session/s/collaborations/run"));
    assert_eq!(view.seq(), 0);
    let mut prior = delta.run.clone();
    prior.seq = 2;
    let body = serde_json::to_string(&vw_api_session::CollaborationSnapshot {
        run: prior,
        attempts: vec![],
    })
    .unwrap();
    let (endpoint, server) = spawn_workflow_stream_response("200 OK", body);
    let repaired =
        super::repair_collaboration(&endpoint, Some("/repo"), &delta.run, &mut view).await.unwrap();
    server.join().unwrap();
    assert_eq!(repaired.run.seq, 3);
    assert_eq!(view.apply_delta(delta), CollaborationUpdate::Ignored);
}
