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
