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
fn work_overview_opens_child_alongside_the_current_chat() {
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
fn work_resources_only_show_subagents_from_the_current_nonempty_roster() {
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.mobile_layout.select(crate::app::state::LayoutPreference::Desktop);
    app.navigation_workspace.work_resources_visible = true;
    app.navigation_workspace.work_resource_mode = WorkResourceMode::WorkspaceFiles;
    app.session_state.active_session_id = Some("parent".into());

    assert!(!has_subagents(&app));
    assert!(should_poll(&app));
    let complete = |app: &mut App, rows| {
        let _ = refresh_visible(app);
        let request = app.subagents.roster.pending.expect("roster request");
        let _ = update(app, Event::RosterLoaded(request, Some(rows)));
    };
    complete(&mut app, vec![]);
    assert!(!has_subagents(&app));

    complete(&mut app, vec![finished_subagent()]);
    assert!(has_subagents(&app));
    complete(&mut app, vec![]);
    assert!(!has_subagents(&app));

    complete(&mut app, vec![finished_subagent()]);
    app.session_state.active_session_id = Some("other-parent".into());
    assert!(!has_subagents(&app));
}

#[test]
fn switching_subagents_preserves_each_draft_and_rejects_events_from_the_previous_detail() {
    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::Project;
    app.session_state.active_session_id = Some("parent".into());

    let _ = update(&mut app, Event::Open("first".into()));
    let first = app.subagents.selected.as_ref().unwrap().scroll.clone();
    let edit = |c| {
        composer::Action::Edit(iced::widget::text_editor::Action::Edit(
            iced::widget::text_editor::Edit::Insert(c),
        ))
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
}

fn finished_subagent() -> GatewaySubagentSummary {
    GatewaySubagentSummary {
        plan_run: false,
        session_id: String::from("child"),
        title: String::new(),
        agent: None,
        task: None,
        status: GatewaySubagentStatus::Succeeded,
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
    assert_eq!(history.chat[1].content.trim(), "**Review complete.**");
    assert_eq!(history.visible_texts[1].as_deref(), Some("**Review complete.**"));
    assert_eq!(history.visible_texts[2].as_deref(), Some(""));
    assert!(matches!(
        history.cache[&2].blocks.as_slice(),
        [ParsedChatBlock::Tool { raw }] if raw.starts_with("tool read\n")
    ));
}
