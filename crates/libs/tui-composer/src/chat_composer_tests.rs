use super::*;
use insta::assert_snapshot;
use tui_contracts::action::V3Action;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn render(composer: &ChatComposer, width: u16) -> String {
    let height = composer.desired_height(width).max(1);
    let mut buf = Buffer::empty(Rect::new(0, 0, width, height));
    composer.render(Rect::new(0, 0, width, height), &mut buf);
    format!("{buf:?}")
}

#[test]
fn v3_composer_emits_actions_without_owning_runtime() {
    let mut composer = ChatComposer::new();
    let now = std::time::Instant::now();
    composer.handle_key_event_at(key(KeyCode::Char('h')), now);
    composer.handle_key_event_at(key(KeyCode::Char('i')), now);
    assert_eq!(
        composer.handle_key_event_at(key(KeyCode::Enter), now + std::time::Duration::from_secs(1)),
        V3Action::Submit { text: "hi".into(), attachments: Vec::new() }
    );

    composer.set_task_running(true);
    assert_eq!(composer.handle_key_event(key(KeyCode::Char('c'))), V3Action::None);
    assert_eq!(
        composer.handle_key_event(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        V3Action::Interrupt
    );
}

#[test]
fn composer_footer_snapshots() {
    let empty = ChatComposer::new();
    assert_snapshot!("empty_40", render(&empty, 40));

    let mut multiline = ChatComposer::new();
    multiline.handle_paste("one\ntwo\nthree".into());
    assert_snapshot!("multiline_80", render(&multiline, 80));

    let mut working = ChatComposer::new();
    working.set_task_running(true);
    assert_snapshot!("working_120", render(&working, 120));

    let mut queued = ChatComposer::new();
    queued.set_task_running(true);
    queued.handle_paste("queued".into());
    assert_snapshot!("queued_80", render(&queued, 80));

    assert_snapshot!("narrow_40", render(&empty, 12));
}

fn collab_agent() -> CollaborationAgent {
    CollaborationAgent {
        key: "review".into(),
        display_name: "审e\u{301}".into(),
        runtime: "local".into(),
        effective_model: None,
        model_source: vw_api_session::CollaborationModelSource::Inherited,
        unavailable_reason: None,
    }
}

#[test]
fn collab_15_columns_jump_delete_and_undo() {
    let mut c = ChatComposer::new();
    c.replace_text("中@审");
    assert!(c.replace_agent_search_token(&collab_agent()));
    assert_eq!(c.text(), "中@审e\u{301}");
    assert_eq!(c.cursor_pos(Rect::new(0, 0, 30, 10)), Some((8, 0)));
    assert!(c.cursor_pos(Rect::new(0, 0, 6, 10)).unwrap().1 > 0);
    assert_eq!(c.active_file_search_query(), None);
    c.handle_key_event(key(KeyCode::Left));
    assert_eq!(c.textarea.cursor(), 3);
    c.handle_key_event(key(KeyCode::Right));
    c.handle_key_event(key(KeyCode::Backspace));
    assert_eq!(c.text(), "中");
    assert!(c.collaboration_draft().unwrap().mentions().is_empty());
    c.handle_key_event(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    assert_eq!(c.collaboration_draft().unwrap().mentions()[0].start, 3);
    c.handle_key_event(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
    c.handle_paste("@审e\u{301}".into());
    assert_eq!(c.text(), "中@审e\u{301}");
    assert!(c.collaboration_draft().unwrap().mentions().is_empty());
}

#[test]
fn collab_15_expanded_offsets_repeated_keys_and_history() {
    let mut c = ChatComposer::new();
    let payload = "中".repeat(1001);
    c.handle_paste(payload.clone());
    c.handle_paste("@a".into());
    assert!(c.replace_file_search_token("a b.rs"));
    assert!(!c.replace_agent_search_token(&collab_agent()));
    let prefix = format!("{payload}@\"a b.rs\" ");
    for _ in 0..2 {
        c.handle_paste("@".into());
        assert!(c.replace_agent_search_token(&collab_agent()));
    }
    let draft = c.collaboration_draft().unwrap();
    assert_eq!(draft.body(), format!("{prefix}@审e\u{301}@审e\u{301}"));
    assert_eq!(
        draft.mentions().iter().map(|m| (m.key.as_str(), m.start)).collect::<Vec<_>>(),
        [("review", prefix.len()), ("review", prefix.len() + 7)]
    );
    assert!(matches!(
        c.handle_key_event(key(KeyCode::Enter)),
        V3Action::BoundPrompt { queue: false, .. }
    ));
    assert!(c.collaboration_draft().unwrap().mentions().is_empty());
    assert_eq!(c.handle_key_event(key(KeyCode::Up)), V3Action::HistoryPrevious);
    assert_eq!(c.collaboration_draft().unwrap().mentions(), draft.mentions());
    assert_eq!(c.handle_key_event(key(KeyCode::Enter)), V3Action::None);
    assert!(!c.revalidate_agents(&[]));
    assert!(c.revalidate_agents(&[collab_agent()]));
    assert_eq!(c.handle_key_event(key(KeyCode::Down)), V3Action::HistoryNext);
    assert!(c.is_empty());
}

#[test]
fn collab_15_vim_delete_and_plain_restore_never_infer_identity() {
    let mut c = ChatComposer::new();
    c.replace_text("@");
    assert!(c.replace_agent_search_token(&collab_agent()));
    let body = c.text().to_owned();
    c.submit_or_queue(false);
    c.restore_submission(&body, vec![]);
    assert!(c.collaboration_draft().unwrap().mentions().is_empty());
    c.replace_text("@");
    assert!(c.replace_agent_search_token(&collab_agent()));
    c.set_vim_enabled(true);
    c.handle_key_event(key(KeyCode::Esc));
    c.handle_key_event(key(KeyCode::Char('0')));
    c.handle_key_event(key(KeyCode::Char('x')));
    assert!(c.is_empty());
    assert!(c.collaboration_draft().unwrap().mentions().is_empty());
}

#[test]
fn collab_15_selection_delete_keeps_attachment_and_shifts_remaining_tag() {
    let mut c = ChatComposer::new();
    let attachment = V3Attachment {
        kind: tui_contracts::event::V3AttachmentKind::Image,
        label: "sample".into(),
        path: None,
        media_type: None,
        text: None,
        bytes: Some(vec![1]),
    };
    c.add_attachment(attachment.clone());
    for _ in 0..2 {
        c.handle_paste("@".into());
        assert!(c.replace_agent_search_token(&collab_agent()));
    }
    c.handle_key_event(key(KeyCode::Left));
    c.handle_key_event(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
    c.handle_key_event(key(KeyCode::Delete));
    let draft = c.collaboration_draft().unwrap();
    assert_eq!(draft.body(), "@审e\u{301}");
    assert_eq!(draft.mentions().len(), 1);
    assert_eq!(draft.mentions()[0].start, 0);
    assert_eq!(c.attachments(), &[attachment]);
    c.clear();
    c.handle_paste("@审e\u{301}".into());
    assert!(c.collaboration_draft().unwrap().mentions().is_empty());
    assert!(
        matches!(c.handle_key_event(key(KeyCode::Enter)), V3Action::Submit { text, .. } if text == "@审e\u{301}")
    );
}
