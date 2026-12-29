use super::*;

#[test]
fn stale_subagent_response_cannot_replace_the_current_request() {
    let mut state = Load { value: Some("previous"), pending: Some(2), failed: false };
    state.finish(1, Some("stale"));
    assert_eq!(state.pending, Some(2));
    assert_eq!(state.value, Some("previous"));

    state.finish(2, None);
    assert!(state.failed);
    assert_eq!(state.value, Some("previous"));
    assert_eq!(state.pending, None);
}

#[test]
fn work_roster_opens_child_alongside_the_current_chat() {
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/project".into());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.mobile_layout.select(crate::app::state::LayoutPreference::Desktop);
    app.session_state.active_session_id = Some("parent".into());

    let _ = update(&mut app, Event::OpenRoster);
    assert!(app.navigation_workspace.work_resources_visible);
    assert_eq!(app.navigation_workspace.work_resource_mode, WorkResourceMode::Subagents);
    assert!(app.subagents.selected.is_none());

    let _ = update(&mut app, Event::Open("child".into()));
    assert_eq!(app.subagents.selected.as_ref().map(|detail| detail.id.as_str()), Some("child"));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));

    app.session_state.active_session_id = Some("other-parent".into());
    assert!(!app.subagents.is_current(&app));
    let _ = update(&mut app, Event::Tick);
    assert!(app.subagents.selected.is_none());
}

#[test]
fn chat_summary_and_animation_follow_the_current_roster() {
    use crate::app::state::LayoutPreference;

    let complete = |app: &mut App, rows| {
        let _ = refresh_visible(app);
        let request = app.subagents.roster.pending.expect("roster request");
        let _ = update(app, Event::RosterLoaded(request, Some(rows)));
    };
    for (mode, layout) in [
        (WorkspaceMode::Work, LayoutPreference::Desktop),
        (WorkspaceMode::Code, LayoutPreference::Desktop),
        (WorkspaceMode::Work, LayoutPreference::Mobile),
    ] {
        let (mut app, _) = App::new();
        app.navigation_tabs.screen = Screen::Project;
        app.navigation_mode.workspace_mode = mode;
        app.mobile_layout.select(layout);
        app.navigation_workspace.work_resources_visible = false;
        app.session_state.active_session_id = Some("parent".into());

        assert!(should_poll(&app));
        assert!(!detail_visible(&app));
        assert!(summary(&app).is_none());
        assert!(!is_roster_active(&app));

        let mut unknown = finished_subagent();
        unknown.status = GatewaySubagentStatus::Unknown;
        complete(&mut app, vec![unknown.clone()]);
        assert!(summary(&app).is_some());
        assert!(!is_roster_active(&app));
        let entry = &roster(&app)[0];
        assert_eq!(entry.status, Status::Unknown);
        assert!(!entry.status.is_finished());
        assert_eq!(entry.finished_ms, None);

        unknown.initializing = true;
        unknown.started_at_ms = None;
        unknown.finished_at_ms = None;
        complete(&mut app, vec![unknown]);
        assert_eq!(roster(&app)[0].status, Status::Initializing);
        assert!(is_roster_active(&app));

        for status in [GatewaySubagentStatus::Queued, GatewaySubagentStatus::Running] {
            let mut active = finished_subagent();
            active.status = status;
            complete(&mut app, vec![active]);
            assert!(summary(&app).is_some());
            assert!(is_roster_active(&app));
        }

        complete(&mut app, vec![finished_subagent()]);
        assert!(summary(&app).is_some());
        assert!(!is_roster_active(&app));
        complete(&mut app, vec![]);
        assert!(summary(&app).is_none());

        let mut active = finished_subagent();
        active.status = GatewaySubagentStatus::Running;
        complete(&mut app, vec![active]);
        app.session_state.active_session_id = Some("other-parent".into());
        assert!(summary(&app).is_none());
        assert!(!is_roster_active(&app));
    }
}

#[test]
fn switching_subagents_preserves_each_draft_and_rejects_events_from_the_previous_detail() {
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::Project;
    app.session_state.active_session_id = Some("parent".into());

    let _ = update(&mut app, Event::Open("first".into()));
    let first = app.subagents.selected.as_ref().unwrap().scroll.clone();
    let edit = |c| {
        composer::Action::Input(
            desktop_chat_input::input_panel::slice_message::Message::InputEditorAction(
                iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(c)),
            ),
        )
    };
    let _ = update(&mut app, Event::Composer(first.clone(), edit('A')));

    let _ = update(&mut app, Event::Open("second".into()));
    let _ = update(&mut app, Event::Composer(first, edit('X')));
    let second = app.subagents.selected.as_ref().unwrap().scroll.clone();
    let _ = update(&mut app, Event::Composer(second, edit('B')));

    let _ = update(&mut app, Event::Open("first".into()));
    assert_eq!(app.subagents.composers["first"].prompt().as_deref(), Some("A"));
    assert_eq!(app.subagents.composers["second"].prompt().as_deref(), Some("B"));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));

    let first = app.subagents.selected.as_ref().unwrap().scroll.clone();
    let _ = update(&mut app, Event::Composer(first, composer::Action::Context(
        composer_context::Action::Selection(
            desktop_chat_tools::selector_input::Message::SessionSkillSelected("review".into()),
        ),
    )));
    let first_draft = app.subagents.composers.get_mut("first").unwrap();
    first_draft.context.files.push("/repo/notes.txt".into());
    let prompt = first_draft.prompt().unwrap();
    assert!(prompt.contains("技能：review"));
    assert!(prompt.contains("[DOCUMENT:/repo/notes.txt]"));
    assert_eq!(app.subagents.composers["second"].prompt().as_deref(), Some("B"));
    assert!(app.session_state.files.is_empty());
}

fn finished_subagent() -> GatewaySubagentSummary {
    GatewaySubagentSummary {
        plan_run: false,
        session_id: String::from("child"),
        title: String::new(),
        agent: None,
        task: None,
        status: GatewaySubagentStatus::Succeeded,
        initializing: false,
        created_at_ms: 25_000,
        updated_at_ms: 50_000,
        started_at_ms: Some(30_000),
        finished_at_ms: Some(50_000),
        turn: None,
        can_followup: false,
        can_interrupt: false,
    }
}

fn echo_mcp_tool() -> SessionMcpTool {
    SessionMcpTool {
        id: "mcp__selected__echo".into(),
        display_name: "selected: Echo Tool".into(),
        description: "Echo a message".into(),
    }
}

#[test]
fn subagent_tool_search_ignores_an_earlier_catalog_response() {
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/project".into());
    app.session_state.active_session_id = Some("parent".into());
    let _ = update(&mut app, Event::Open("child".into()));

    let detail = app.subagents.selected.as_mut().unwrap();
    let mut summary = finished_subagent();
    summary.agent = Some("reviewer".into());
    summary.can_followup = true;
    detail.summary.value = Some(summary);
    let editor = detail.scroll.clone();
    let open_tools = Event::Composer(
        editor,
        composer::Action::Context(composer_context::Action::Menu(Some(
            composer_context::Menu::Tools,
        ))),
    );
    let _ = update(&mut app, open_tools.clone());
    let first = visible_detail(&app).unwrap().mcp_tools.pending.unwrap();
    let _ = update(&mut app, open_tools);
    let latest = visible_detail(&app).unwrap().mcp_tools.pending.unwrap();

    let scope = SessionMcpToolsQuery {
        directory: Some("/project".into()),
        session_id: Some("child".into()),
        agent: "reviewer".into(),
    };
    let _ = update(&mut app, Event::McpToolsLoaded(first, scope.clone(), Ok(Vec::new())));
    assert_eq!(visible_detail(&app).unwrap().mcp_tools.pending, Some(latest));

    let catalog = vec![echo_mcp_tool()];
    let _ = update(&mut app, Event::McpToolsLoaded(latest, scope.clone(), Ok(catalog.clone())));
    assert_eq!(visible_detail(&app).unwrap().mcp_tools.value, Some((scope, catalog)));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));
}

#[test]
fn workflow_child_uses_live_output_until_stored_history_arrives() {
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::Project;
    app.session_state.active_session_id = Some("parent".into());
    let _ = update(&mut app, Event::Open("child".into()));

    let reply = |content: &str| ChatMessage {
        role: ChatRole::Assistant,
        content: content.to_owned(),
        model: None,
        think_timing: vec![],
        processing_timing: None,
    };
    let chat = crate::app::session::shared_chat_messages(vec![reply("partial")]);
    app.store_session_chat_snapshot("child".into(), chat, vec![None]);
    app.get_session_runtime_mut("child").request_lifecycle.is_requesting = true;
    assert!(!update_plan_run_projection(&mut app, "child"));

    let mut summary = finished_subagent();
    summary.plan_run = true;
    summary.status = GatewaySubagentStatus::Running;
    let request = app.subagents.selected.as_ref().unwrap().summary.pending.unwrap();
    let _ = update(&mut app, Event::DetailLoaded(request, Some(summary)));
    let detail = app.subagents.selected.as_ref().unwrap();
    assert_eq!(detail.displayed_history().unwrap().chat[0].content, "partial");

    let request = detail.history.pending.unwrap();
    app.get_session_runtime_mut("child").request_lifecycle.is_requesting = false;
    let stored = Arc::new(Transcript::new(vec![reply("complete")]));
    let _ = update(&mut app, Event::HistoryLoaded(request, Some(stored)));
    let detail = app.subagents.selected.as_ref().unwrap();
    assert_eq!(detail.displayed_history().unwrap().chat[0].content, "complete");
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));
}

#[test]
fn task_execution_uses_the_shared_composer_without_switching_the_parent_chat() {
    use crate::app::message::TaskBoardMessage;
    use crate::app::state::TaskBoardDetailTab;
    use desktop_task_board::execution_sessions::Event as ExecutionEvent;
    #[cfg(target_arch = "wasm32")]
    use desktop_chat_input::input_panel::slice_message::Message as Input;
    #[cfg(target_arch = "wasm32")]
    use iced::widget::text_editor::{Action as EditorAction, Edit};
    use vw_api_agent_scheduler::AgentSchedulerTaskExecutionDto;
    use vw_api_transport::common::TimestampMs;

    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some("/project".into());
    app.session_state.active_session_id = Some("parent-chat".into());
    let mut task = crate::app::task::Task::new(1);
    task.id = "ISSUE-5".into();
    app.task_board.task_board_viewing_logs = Some(task);
    let state = &mut app.task_board.execution_sessions;
    state.scope = Some(("/project".into(), "ISSUE-5".into(), app.session_state.gateway_user_generation));
    let session = "agent-scheduler-ISSUE-5-run";
    let directory = "/execution-worktree";
    state.runs.push(AgentSchedulerTaskExecutionDto {
        run_id: "run".into(), session_id: session.into(), directory: Some(directory.into()),
        stage: "succeeded".into(), started_at_ms: TimestampMs(10), model: None,
        agent_binding: None, duration_ms: None, steps: Vec::new(),
    });

    let _ = crate::app::message::task_board::update(
        &mut app,
        TaskBoardMessage::ExecutionSessions(ExecutionEvent::OpenFromHistory {
            task_id: "ISSUE-5".into(),
            run_id: "run".into(),
        }),
    );
    assert_eq!(app.task_board.task_board_detail_tab, TaskBoardDetailTab::Logs);
    let detail = visible_detail(&app).expect("task execution");
    let request = detail.history.pending.expect("execution history request");
    let editor = detail.scroll.clone();
    let history = Arc::new(Transcript::new(vec![ChatMessage {
        role: ChatRole::Assistant, content: "Execution result".into(), model: None,
        think_timing: Vec::new(), processing_timing: None,
    }]));
    let _ = update(&mut app, Event::ExecutionHistoryLoaded(request, Some(history), Some("main".into())));
    for action in [
        composer_context::Action::Menu(Some(composer_context::Menu::Add)),
        composer_context::Action::Section(Some(desktop_chat_input::popovers::FileMenuSection::Tools)),
    ] {
        let _ = update(&mut app, Event::Composer(editor.clone(), composer::Action::Context(action)));
    }
    let request = visible_detail(&app).unwrap().mcp_tools.pending.unwrap();
    let scope = SessionMcpToolsQuery {
        directory: Some(directory.into()),
        session_id: Some(session.into()),
        agent: "main".into(),
    };
    let catalog = vec![echo_mcp_tool()];
    let _ = update(&mut app, Event::McpToolsLoaded(request, scope.clone(), Ok(catalog.clone())));
    assert_eq!(visible_detail(&app).unwrap().mcp_tools.value, Some((scope, catalog)));

    #[cfg(not(target_arch = "wasm32"))]
    let dictation = dictation_target(&app, session).expect("task dictation target");
    #[cfg(not(target_arch = "wasm32"))]
    paste_dictation(&mut app, &dictation, None, "语音草稿".into());
    #[cfg(target_arch = "wasm32")]
    let _ = update(&mut app, Event::Composer(editor.clone(), composer::Action::Input(
        Input::InputEditorAction(EditorAction::Edit(Edit::Paste(Arc::new("语音草稿".into())))),
    )));

    assert_eq!(app.subagents.composers[session].prompt().as_deref(), Some("语音草稿"));
    let _ = update(&mut app, Event::Composer(editor.clone(), composer::Action::Send));
    assert!(app.subagents.composers[session].is_sending());
    let (request, _) = app.subagents.composers[session].pending.unwrap();
    let started = vw_gateway_client::GatewayChatStreamEvent::Other(serde_json::json!({
        "type": "chat.started",
        "message_id": "reply",
        "parent_message_id": "followup",
        "query": "语音草稿",
        "started_ms": 20,
    }));
    let _ = update(
        &mut app,
        Event::ExecutionLive(editor.clone(), request, live::Action::Frame(1, started)),
    );
    let delta = vw_gateway_client::GatewayChatStreamEvent::Delta("增量正文".into());
    let _ = update(&mut app, Event::ExecutionLive(editor, request, live::Action::Frame(2, delta)));
    let detail = visible_detail(&app).unwrap();
    assert_eq!(detail.displayed_history().unwrap().chat.last().unwrap().content, "增量正文");
    assert_eq!(detail.history.value.as_ref().unwrap().chat.len(), 1);
    assert!(execution::is_streaming(&app));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent-chat"));
    assert!(app.subagents.selected.is_none());
    execution::close(&mut app);
    assert!(visible_detail(&app).is_none());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = execution::open(&mut app, "run");
        assert!(dictation_editor(&app, &dictation).is_none());
    }
}

#[test]
fn subagent_elapsed_uses_terminal_time_only_when_known() {
    let mut summary = finished_subagent();
    assert_eq!(projected(&summary, 80_000).elapsed, Some(20));
    summary.finished_at_ms = None;
    assert_eq!(projected(&summary, 80_000).elapsed, None);
    summary.status = GatewaySubagentStatus::Running;
    assert_eq!(projected(&summary, 80_000).elapsed, Some(50));
}

#[test]
fn transcript_projects_visible_text_and_tool_state_without_internal_content() {
    use desktop_chat_view::message_view::ParsedChatBlock;

    fn chat(role: ChatRole, content: &str) -> ChatMessage {
        ChatMessage {
            role,
            content: content.to_owned(),
            model: None,
            think_timing: vec![],
            processing_timing: None,
        }
    }

    let history = Transcript::new(vec![
        chat(ChatRole::User, "review checkout"),
        chat(ChatRole::Developer, "internal instruction"),
        chat(ChatRole::Assistant, "<think>internal</think>\n**Review complete.**"),
        chat(ChatRole::Tool, "tool read\n{\"status\":\"completed\",\"output\":\"raw\"}"),
        chat(ChatRole::Tool, "private tool trace"),
    ]);
    let roles: Vec<_> = history.chat.iter().map(|message| message.role).collect();
    assert_eq!(roles, [ChatRole::User, ChatRole::Assistant, ChatRole::Tool]);
    assert!(history.chat[1].content.contains("<think>internal</think>"));
    assert_eq!(history.visible_texts[1].as_deref(), Some("**Review complete.**"));
    assert_eq!(history.visible_texts[2].as_deref(), Some(""));
    assert!(matches!(
        history.cache[&2].blocks.as_slice(),
        [ParsedChatBlock::Tool { raw }] if raw.starts_with("tool read\n")
    ));
}

fn collab_36_snapshot(turn: &str, seq: u64) -> vw_api_session::CollaborationSnapshot {
    serde_json::from_value(serde_json::json!({
        "parent_session_id":"parent", "parent_message_id":turn, "request_id":turn,
        "run_id":format!("run-{turn}"), "seq":seq, "plan_version":1,
        "created_at_ms":1, "updated_at_ms":seq, "summary":"ok", "status":"running",
        "actions":["stop"], "attempts":[{
            "step_id":"review","agent_key":"Astra","phase":"review","attempt":1,"version":1,
            "dependencies":[],"status":"running","summary":"","evidence_refs":[],
            "child_session_id":format!("child-{turn}"),"actions":["open_session"]
        }]
    }))
    .unwrap()
}

#[test]
fn collab_36_pages_replay_and_stop_target_are_bound_to_turn() {
    use desktop_session::session::agent::CollaborationCards;
    let mut cards = CollaborationCards::default();
    assert!(cards.merge("parent", collab_36_snapshot("b", 2).into(), false));
    cards.rows.get_mut("b").unwrap().expanded = true;
    assert!(cards.merge("parent", collab_36_snapshot("a", 1).into(), true));
    assert!(!cards.merge("parent", collab_36_snapshot("b", 1).into(), true));
    assert!(!cards.merge("other", collab_36_snapshot("b", 3).into(), false));
    assert_eq!(cards.rows.len(), 2);
    for (turn, run, child) in [("a", "run-a", "child-a"), ("b", "run-b", "child-b")] {
        let card = &cards.rows[turn];
        assert_eq!(card.stop_target().unwrap().0, run);
        assert_eq!(card.snapshot.attempts[0].child_session_id.as_deref(), Some(child));
    }
    assert!(cards.merge("parent", collab_36_snapshot("b", 3).into(), false));
    let card = cards.rows.get_mut("b").unwrap();
    assert!(card.expanded);
    card.stopping = true;
    assert!(card.stop_target().is_none());
    let generation = cards.generation;
    cards.reset();
    assert_ne!(cards.generation, generation);
    assert!(cards.rows.is_empty());
}

#[test]
fn collab_36_no_child_authority_and_no_hidden_history() {
    let mut snapshot = collab_36_snapshot("b", 1);
    snapshot.attempts[0].actions.clear();
    let mut view = session_ui_types::CollaborationView::default();
    view.apply_snapshot(snapshot);
    assert_eq!(view.detail("review", 1), None);
    assert_eq!(collaboration::public_text("<think>private</think>report"), "report");
}

#[test]
fn collab_36_old_page_click_and_reconnect_cannot_cross_sessions() {
    use collaboration::{Event as CardEvent, Scope as CardScope};
    use desktop_chat_view::collaboration::{GraphAction, NodeId, Target};
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/project".into());
    app.session_state.active_session_id = Some("parent".into());
    app.chat_view.chat.push(ChatMessage {
        role: ChatRole::User,
        content: "review".into(),
        model: None,
        think_timing: vec![],
        processing_timing: None,
    });
    app.chat_view.chat_message_ids.push(Some("a".into()));
    app.get_session_runtime_mut("parent").collaboration_cards.history_request = 2;
    let scope = CardScope {
        context: crate::app::message::chat::stream::changes::context(&app).unwrap(),
        generation: 0,
        window: app.main_window_id,
    };
    let page = |request| {
        CardEvent::Page(scope.clone(), request, vec![(collab_36_snapshot("a", 1).into(), true)])
    };
    let click = |target| {
        CardEvent::Click(scope.clone(), "a".into(), GraphAction { run_id: "run-a".into(), target })
    };
    let _ = collaboration::update(&mut app, page(1));
    assert!(app.current_session_runtime_ref().unwrap().collaboration_cards.rows.is_empty());
    let _ = collaboration::update(&mut app, page(2));
    let _ = collaboration::update(&mut app, click(Target::Expand(true)));
    let _ = collaboration::update(
        &mut app,
        click(Target::Details(NodeId { step: "review".into(), attempt: 1 })),
    );
    assert_eq!(app.subagents.selected.as_ref().unwrap().id, "child-a");
    assert!(collaboration::controlled(&app, "child-a"));
    assert!(collaboration::may_open(&app, "child-a"));
    let mut denied = collab_36_snapshot("a", 1);
    denied.attempts[0].actions.clear();
    let _ = collaboration::update(
        &mut app,
        CardEvent::Page(scope.clone(), 2, vec![(denied.into(), true)]),
    );
    assert!(!collaboration::may_open(&app, "child-a"));
    let _ = collaboration::update(&mut app, click(Target::Stop));
    let card = &app.current_session_runtime_ref().unwrap().collaboration_cards.rows["a"];
    assert!(card.expanded && card.stopping);
    let ticket = card.reading;
    let mut terminal = collab_36_snapshot("a", 2);
    terminal.run.status = vw_api_session::CollaborationStatus::Cancelled;
    let result = |ticket| {
        CardEvent::Detail(
            scope.clone(),
            "a".into(),
            "run-a".into(),
            ticket,
            true,
            Some(terminal.clone().into()),
        )
    };
    let _ = collaboration::update(&mut app, result(ticket - 1));
    assert!(app.current_session_runtime_ref().unwrap().collaboration_cards.rows["a"].stopping);
    let _ = collaboration::update(&mut app, result(ticket));
    let card = &app.current_session_runtime_ref().unwrap().collaboration_cards.rows["a"];
    assert!(!card.stopping && card.terminal());
    app.session_state.active_session_id = Some("another".into());
    let _ = collaboration::update(&mut app, click(Target::Expand(false)));
    assert!(app.get_session_runtime("parent").collaboration_cards.rows["a"].expanded);
    app.session_state.active_session_id = Some("parent".into());
    app.get_session_runtime_mut("parent").collaboration_cards.reset();
    let _ = collaboration::update(&mut app, page(2));
    assert!(app.current_session_runtime_ref().unwrap().collaboration_cards.rows.is_empty());
}
