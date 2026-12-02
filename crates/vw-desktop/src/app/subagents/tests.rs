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
fn subagent_elapsed_uses_terminal_time_only_when_known() {
    let mut summary = GatewaySubagentSummary {
        session_id: String::from("child"),
        title: String::new(),
        agent: None,
        task: None,
        status: GatewaySubagentStatus::Succeeded,
        created_at_ms: 25_000,
        updated_at_ms: 50_000,
        started_at_ms: Some(30_000),
        finished_at_ms: Some(50_000),
    };
    assert_eq!(projected(&summary, 80_000).elapsed, Some(20));
    summary.finished_at_ms = None;
    assert_eq!(projected(&summary, 80_000).elapsed, None);
    summary.status = GatewaySubagentStatus::Running;
    assert_eq!(projected(&summary, 80_000).elapsed, Some(50));
}

#[test]
fn transcript_projects_visible_text_and_tool_state_without_internal_content() {
    fn chat(role: ChatRole, content: &str) -> ChatMessage {
        ChatMessage {
            role,
            content: content.to_owned(),
            model: None,
            think_timing: vec![],
            processing_timing: None,
        }
    }

    let messages = transcript(vec![
        chat(ChatRole::User, "review checkout"),
        chat(ChatRole::Developer, "internal instruction"),
        chat(ChatRole::Assistant, "<think>internal</think>\nReview complete."),
        chat(ChatRole::Tool, "tool read\n{\"status\":\"completed\",\"output\":\"raw\"}"),
    ]);
    assert!(matches!(
        messages.as_ref(),
        [TranscriptItem::Text { role: ChatRole::User, body: user },
            TranscriptItem::Text { role: ChatRole::Assistant, body: answer },
            TranscriptItem::Tool { name, status }]
            if user == "review checkout" && answer.trim() == "Review complete."
                && name == "read" && status == "completed"
    ));
}
