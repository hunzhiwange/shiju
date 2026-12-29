use super::{BottomPane, BottomPaneParams};
use tui_contracts::action::{V3Action, V3FileSearchMatch, V3FooterData, V3SelectionItem};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn type_char(pane: &mut BottomPane, ch: char, query: Option<&str>, action: V3Action) {
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(pane.handle_key_event(key(KeyCode::Char(ch))), action);
    let deadline = pane.composer().next_paste_flush_deadline().expect("pending ASCII input");
    std::thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
    assert!(pane.flush_paste_burst_if_due(std::time::Instant::now()));
    assert_eq!(pane.composer().active_file_search_query(), query);
    assert_eq!(pane.file_search_visible(), query.is_some());
}

#[test]
fn typing_at_requests_search_and_selecting_inserts_path() {
    let mut pane = BottomPane::new(BottomPaneParams {
        footer_data: V3FooterData::default(),
        placeholder: "Compose a ShiJu task".into(),
    });
    pane.set_command_palette_items(vec![V3SelectionItem::new("search", "Search")]);

    type_char(&mut pane, '@', Some(""), V3Action::None);
    assert!(!pane.command_palette_visible());
    type_char(&mut pane, 's', Some("s"), V3Action::None);
    type_char(&mut pane, 'r', Some("sr"), V3Action::None);

    pane.set_file_search_matches(
        "sr",
        vec![
            V3FileSearchMatch { id: "lib".into(), path: "src/lib.rs".into(), ..Default::default() },
            V3FileSearchMatch {
                id: "main".into(),
                path: "src/main.rs".into(),
                ..Default::default()
            },
        ],
    );
    assert_eq!(pane.handle_key_event(key(KeyCode::Down)), V3Action::None);
    assert_eq!(
        pane.handle_key_event(key(KeyCode::Enter)),
        V3Action::FileSearchQueryChanged { query: None }
    );
    assert_eq!(pane.draft(), "@src/main.rs ");
    assert!(!pane.file_search_visible());

    type_char(&mut pane, '@', Some(""), V3Action::None);
    assert_eq!(
        pane.handle_key_event(key(KeyCode::Esc)),
        V3Action::FileSearchQueryChanged { query: None }
    );
    assert_eq!(pane.draft(), "@src/main.rs @");
    assert!(!pane.file_search_visible());

    type_char(
        &mut pane,
        '!',
        None,
        V3Action::FileSearchQueryChanged { query: Some(String::new()) },
    );
    assert_eq!(pane.draft(), "@src/main.rs @!");
}

#[test]
fn collab_22_same_label_ime_selection_and_empty_escape() {
    use tui_contracts::event::{CollaborationAgent, CollaborationModelSource};
    let mut pane = BottomPane::new(BottomPaneParams {
        footer_data: V3FooterData::default(),
        placeholder: String::new(),
    });
    let agents = ["first", "second"].map(|key| CollaborationAgent {
        key: key.into(),
        display_name: "审查".into(),
        runtime: "local".into(),
        effective_model: None,
        model_source: CollaborationModelSource::Inherited,
        unavailable_reason: None,
    });
    pane.handle_paste("请@审".into());
    pane.set_agent_matches("审", &agents);
    pane.set_file_search_matches(
        "审",
        vec![V3FileSearchMatch { path: "审查".into(), ..Default::default() }],
    );
    assert_eq!(pane.draft(), "请@审");
    pane.handle_key_event(key(KeyCode::Down));
    assert_eq!(
        pane.handle_key_event(key(KeyCode::Enter)),
        V3Action::FileSearchQueryChanged { query: None }
    );
    assert_eq!(pane.draft(), "请@审查");
    pane.handle_paste("方案".into());
    let V3Action::BoundPrompt { message, queue: false } =
        pane.handle_key_event(key(KeyCode::Enter))
    else {
        panic!("submit")
    };
    assert_eq!(message.text, "请@审查方案");
    assert_eq!(message.mentions[0].key, "second");
    assert_eq!(message.mentions[0].start, "请".len());
    pane.handle_paste("@空".into());
    pane.set_agent_matches("空", &[]);
    assert_eq!(
        pane.handle_key_event(key(KeyCode::Esc)),
        V3Action::FileSearchQueryChanged { query: None }
    );
    assert_eq!(pane.draft(), "@空");
}

#[test]
fn collab_22_skill_shortcut_stays_a_command() {
    let mut pane = BottomPane::new(BottomPaneParams {
        footer_data: V3FooterData::default(),
        placeholder: String::new(),
    });
    pane.set_command_palette_items(vec![V3SelectionItem::new(
        "integration:skill:review",
        "/skill:review",
    )]);
    pane.handle_paste("/skill:review".into());
    assert_eq!(
        pane.handle_key_event(key(KeyCode::Enter)),
        V3Action::Select {
            surface: "command_palette".into(),
            item_id: "integration:skill:review".into()
        }
    );
    assert!(pane.composer().collaboration_draft().unwrap().mentions().is_empty());
}
