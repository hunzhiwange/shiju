fn find_tab(id: &str) -> desktop_file_tree::state::FindInFolderTab {
    desktop_file_tree::state::FindInFolderTab {
        id: id.to_string(),
        title: "查找".to_string(),
        scope_path: "/tmp/project".to_string(),
        query_input: String::new(),
        replace_input: String::new(),
        show_replace: true,
        multiline: true,
        query_editor: iced::widget::text_editor::Content::new(),
        replace_editor: iced::widget::text_editor::Content::new(),
        query: String::new(),
        replace_text: String::new(),
        replace_state: Default::default(),
        case_sensitive: false,
        whole_word: false,
        use_regex: false,
        running: false,
        error: None,
        limit_reached: false,
        matches: Vec::new(),
        localized_error: None,
        results_page: 0,
    }
}

#[test]
fn query_editor_action_syncs_input_and_clears_error() {
    let mut app = super::FindState::default();
    let mut tab = find_tab("a");
    tab.error = Some("old error".to_string());
    app.find_results_tabs.push(tab);

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindQueryEditorAction(
            "a".to_string(),
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(
                std::sync::Arc::new("needle".to_string()),
            )),
        ),
    );

    let tab = &app.find_results_tabs[0];
    assert_eq!(tab.query_input, "needle");
    assert_eq!(tab.query_editor.text(), "needle");
    assert!(tab.error.is_none());
}

#[test]
fn replace_editor_action_syncs_input_for_matching_tab_only() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));
    app.find_results_tabs.push(find_tab("b"));

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindReplaceEditorAction(
            "a".to_string(),
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(
                std::sync::Arc::new("replacement".to_string()),
            )),
        ),
    );

    assert_eq!(app.find_results_tabs[0].replace_input, "replacement");
    assert_eq!(app.find_results_tabs[0].replace_editor.text(), "replacement");
    assert!(app.find_results_tabs[1].replace_input.is_empty());
}

#[test]
fn editor_actions_for_missing_tab_leave_existing_tab_unchanged() {
    let mut app = super::FindState::default();
    let mut tab = find_tab("a");
    tab.query_input = "query".to_string();
    tab.replace_input = "replace".to_string();
    tab.error = Some("keep".to_string());
    app.find_results_tabs.push(tab);

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindQueryEditorAction(
            "missing".to_string(),
            iced::widget::text_editor::Action::SelectAll,
        ),
    );
    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindReplaceEditorAction(
            "missing".to_string(),
            iced::widget::text_editor::Action::SelectAll,
        ),
    );

    let tab = &app.find_results_tabs[0];
    assert_eq!(tab.query_input, "query");
    assert_eq!(tab.replace_input, "replace");
    assert_eq!(tab.error.as_deref(), Some("keep"));
}

#[test]
fn option_toggles_update_matching_tab_only() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));
    app.find_results_tabs.push(find_tab("b"));

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindCaseSensitiveToggled(
            "a".to_string(),
            true,
        ),
    );
    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindWholeWordToggled(
            "a".to_string(),
            true,
        ),
    );
    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRegexToggled(
            "a".to_string(),
            true,
        ),
    );

    assert!(app.find_results_tabs[0].case_sensitive);
    assert!(app.find_results_tabs[0].whole_word);
    assert!(app.find_results_tabs[0].use_regex);
    assert!(!app.find_results_tabs[1].case_sensitive);
    assert!(!app.find_results_tabs[1].whole_word);
    assert!(!app.find_results_tabs[1].use_regex);
}

#[test]
fn option_toggles_for_missing_tab_leave_existing_options_unchanged() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindCaseSensitiveToggled(
            "missing".to_string(),
            true,
        ),
    );
    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindWholeWordToggled(
            "missing".to_string(),
            true,
        ),
    );
    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRegexToggled(
            "missing".to_string(),
            true,
        ),
    );

    let tab = &app.find_results_tabs[0];
    assert!(!tab.case_sensitive);
    assert!(!tab.whole_word);
    assert!(!tab.use_regex);
}

#[test]
fn option_shortcuts_toggle_active_tab_only() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));
    app.find_results_tabs.push(find_tab("b"));
    app.active_find_results_tab_id = Some("a".to_string());

    for message in [
        super::FindMessage::FileTreeFindCaseSensitiveShortcut,
        super::FindMessage::FileTreeFindWholeWordShortcut,
        super::FindMessage::FileTreeFindRegexShortcut,
    ] {
        let _ = super::handle(&mut app, None, Vec::new(), message);
    }

    assert!(app.find_results_tabs[0].case_sensitive);
    assert!(app.find_results_tabs[0].whole_word);
    assert!(app.find_results_tabs[0].use_regex);
    assert!(!app.find_results_tabs[1].case_sensitive);
    assert!(!app.find_results_tabs[1].whole_word);
    assert!(!app.find_results_tabs[1].use_regex);
}

#[test]
fn option_shortcuts_without_active_tab_leave_options_unchanged() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));

    for message in [
        super::FindMessage::FileTreeFindCaseSensitiveShortcut,
        super::FindMessage::FileTreeFindWholeWordShortcut,
        super::FindMessage::FileTreeFindRegexShortcut,
    ] {
        let _ = super::handle(&mut app, None, Vec::new(), message);
    }

    let tab = &app.find_results_tabs[0];
    assert!(!tab.case_sensitive);
    assert!(!tab.whole_word);
    assert!(!tab.use_regex);
}

#[test]
fn results_page_change_clamps_to_available_matches() {
    let mut app = super::FindState::default();
    let mut tab = find_tab("a");
    tab.matches = (0..205).map(|index| find_match(&format!("match {index}"))).collect();
    app.find_results_tabs.push(tab);

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindResultsPageChanged(
            "a".to_string(),
            usize::MAX,
        ),
    );

    assert_eq!(app.find_results_tabs[0].results_page, 8);
}

#[test]
fn find_run_with_empty_query_sets_error_without_running() {
    let mut app = super::FindState::default();
    let mut tab = find_tab("a");
    tab.query_input = "  \n\t ".to_string();
    app.find_results_tabs.push(tab);

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRun("a".to_string()),
    );

    let tab = &app.find_results_tabs[0];
    assert_eq!(tab.error.as_deref(), Some("请输入查找关键字"));
    assert!(!tab.running);
}

#[test]
fn find_run_for_missing_tab_is_a_noop() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRun("missing".to_string()),
    );

    assert!(!app.find_results_tabs[0].running);
    assert!(app.find_results_tabs[0].error.is_none());
}

#[test]
fn find_run_with_nonempty_query_marks_tab_running_and_clears_stale_state() {
    let mut app = super::FindState::default();
    let mut tab = find_tab("a");
    tab.query_input = "  needle  ".to_string();
    tab.error = Some("old error".to_string());
    tab.limit_reached = true;
    app.find_results_tabs.push(tab);

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRun("a".to_string()),
    );

    let tab = &app.find_results_tabs[0];
    assert!(tab.running);
    assert!(tab.error.is_none());
    assert!(!tab.limit_reached);
    assert_eq!(tab.query_input, "  needle  ");
}

#[test]
fn refresh_active_with_empty_query_sets_error() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));
    app.active_find_results_tab_id = Some("a".to_string());

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRefreshActive,
    );

    assert_eq!(app.find_results_tabs[0].error.as_deref(), Some("请输入查找关键字"));
}

#[test]
fn refresh_without_active_tab_is_a_noop() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRefreshActive,
    );

    assert!(!app.find_results_tabs[0].running);
    assert!(app.find_results_tabs[0].error.is_none());
}

#[test]
fn refresh_with_missing_active_tab_is_a_noop() {
    let mut app = super::FindState::default();
    app.find_results_tabs.push(find_tab("a"));
    app.active_find_results_tab_id = Some("missing".to_string());

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRefreshActive,
    );

    assert!(!app.find_results_tabs[0].running);
    assert!(app.find_results_tabs[0].error.is_none());
}

#[test]
fn refresh_with_nonempty_query_marks_active_tab_running() {
    let mut app = super::FindState::default();
    let mut tab = find_tab("a");
    tab.query_input = "needle".to_string();
    tab.error = Some("old error".to_string());
    tab.limit_reached = true;
    app.find_results_tabs.push(tab);
    app.active_find_results_tab_id = Some("a".to_string());

    let _ = super::handle(
        &mut app, None, Vec::new(),
        super::FindMessage::FileTreeFindRefreshActive,
    );

    let tab = &app.find_results_tabs[0];
    assert!(tab.running);
    assert!(tab.error.is_none());
    assert!(!tab.limit_reached);
}

#[test]
fn cancelled_search_completion_cannot_replace_a_new_search_or_reopen_a_closed_tab() {
    use super::{FindEffect, FindMessage, FindState, handle};

    let mut app = FindState::default();
    app.open_scope("/tmp/project".into(), "a".into());
    app.find_results_tabs[0].query_input = "needle".into();

    let start = |app: &mut FindState| {
        let effects = handle(app, None, Vec::new(), FindMessage::FileTreeFindRun("a".into()));
        let [FindEffect::Search { request_id, .. }] = effects.as_slice() else {
            panic!("expected one search");
        };
        let _task = app.track_search("a".into(), *request_id, iced::Task::<()>::none());
        *request_id
    };
    let complete = |app: &mut FindState, request_id| {
        handle(
            app,
            None,
            Vec::new(),
            FindMessage::FileTreeFindCompleted {
                request_id: Some(request_id),
                tab_id: "a".into(),
                title: "Search".into(),
                scope_path: "/tmp/project".into(),
                query: "needle".into(),
                replace_text: String::new(),
                case_sensitive: false,
                whole_word: false,
                use_regex: false,
                matches: Vec::new(),
                error: Some("old error".into()),
                localized_error: None,
                limit_reached: false,
            },
        )
    };

    let cancelled = start(&mut app);
    let _ = handle(&mut app, None, Vec::new(), FindMessage::FileTreeFindCancel("a".into()));
    assert!(!app.find_results_tabs[0].running);

    let restarted = start(&mut app);
    assert_ne!(restarted, cancelled);
    let _ = complete(&mut app, cancelled);
    assert!(app.find_results_tabs[0].running);
    assert!(app.find_results_tabs[0].error.is_none());

    let _ = handle(&mut app, None, Vec::new(), FindMessage::FileTreeFindTabClosed("a".into()));
    let _ = complete(&mut app, restarted);
    assert!(app.find_results_tabs.is_empty());
}

fn find_match(preview: &str) -> desktop_file_tree::state::FindInFolderMatch {
    desktop_file_tree::state::FindInFolderMatch {
        path: "/tmp/project/a.rs".to_string(),
        line: 1,
        column: 2,
        preview: preview.to_string(),
        match_len: preview.len(),
    }
}

#[test]
fn replace_requires_confirmation_uses_all_pages_and_refreshes() {
    use super::{FindEffect, FindMessage, FindState, ReplaceAction, ReplaceState, handle};
    let mut state = FindState::default();
    state.open_scope("/tmp/project".into(), "a".into());
    let tab = &mut state.find_results_tabs[0];
    tab.query = "old".into();
    tab.query_input = "old".into();
    tab.replace_input = "new".into();
    tab.replace_state = ReplaceState::Ready;
    tab.matches = (1..=31)
        .map(|line| desktop_file_tree::state::FindInFolderMatch {
            line,
            column: 1,
            ..find_match("old")
        })
        .collect();
    tab.results_page = 1;
    let mut send = |action| {
        handle(
            &mut state,
            Some("/tmp/project"),
            Vec::new(),
            FindMessage::FileTreeFindReplace("a".into(), action),
        )
    };
    assert!(matches!(send(ReplaceAction::Confirm).as_slice(), [FindEffect::None]));
    assert!(matches!(send(ReplaceAction::Request).as_slice(), [FindEffect::None]));
    let _ = send(ReplaceAction::Cancel);
    assert!(matches!(send(ReplaceAction::Confirm).as_slice(), [FindEffect::None]));
    let _ = send(ReplaceAction::Request);
    let effects = send(ReplaceAction::Confirm);
    let [FindEffect::Replace { matches, replacement, .. }] = effects.as_slice() else {
        panic!("expected one replacement");
    };
    assert_eq!(matches.len(), 31);
    assert_eq!(replacement, "new");
    assert!(matches!(send(ReplaceAction::Confirm).as_slice(), [FindEffect::None]));
    assert!(matches!(
        send(ReplaceAction::Finished(Ok(31))).as_slice(),
        [FindEffect::Search { query, .. }] if query == "old"
    ));
    assert_eq!(state.find_results_tabs[0].replace_state, ReplaceState::Completed(31));
}

#[test]
fn incomplete_or_changed_search_cannot_be_replaced() {
    use super::{FindMessage, FindState, ReplaceAction, ReplaceState, handle};
    let mut state = FindState::default();
    state.open_scope("/tmp/project".into(), "a".into());
    let tab = &mut state.find_results_tabs[0];
    tab.query = "old".into();
    tab.query_input = "old".into();
    tab.matches.push(find_match("old"));
    tab.replace_state = ReplaceState::Ready;
    tab.limit_reached = true;
    assert!(!tab.can_replace());
    tab.limit_reached = false;
    assert!(tab.can_replace());
    let _ = handle(
        &mut state,
        Some("/tmp/project"),
        vec![],
        FindMessage::FileTreeFindReplace("a".into(), ReplaceAction::Request),
    );
    assert_eq!(state.find_results_tabs[0].replace_state, ReplaceState::Confirming);
    let _ = handle(
        &mut state,
        Some("/tmp/project"),
        vec![],
        FindMessage::FileTreeFindWholeWordShortcut,
    );
    assert!(!state.find_results_tabs[0].can_replace());
    assert!(state.find_results_tabs[0].matches.is_empty());
}

#[test]
fn compact_search_syncs_editors_and_keeps_modes_local_to_the_tab() {
    use super::FindMessage::*;
    let mut app = super::FindState::default();
    app.find_results_tabs = vec![find_tab("a"), find_tab("b")];
    for event in [
        FileTreeFindToggleMultiline("a".into()),
        FileTreeFindQueryChanged("a".into(), "before".into()),
        FileTreeFindReplacementChanged("a".into(), "after".into()),
        FileTreeFindToggleReplace("a".into()),
    ] {
        let _ = super::handle(&mut app, None, Vec::new(), event);
    }
    assert!(!app.find_results_tabs[0].multiline);
    assert!(!app.find_results_tabs[0].show_replace);
    assert!(app.find_results_tabs[1].multiline);
    assert!(app.find_results_tabs[1].show_replace);
    let _ = super::handle(&mut app, None, Vec::new(), FileTreeFindToggleMultiline("a".into()));
    let tab = &app.find_results_tabs[0];
    assert_eq!(tab.query_editor.text(), "before");
    assert_eq!(tab.replace_editor.text(), "after");
}

#[test]
fn replace_request_searches_first_and_only_confirms_complete_results() {
    use super::{FindEffect, FindMessage, FindState, ReplaceAction, ReplaceState, handle};
    for truncated in [false, true] {
        let root = "/tmp/project";
        let mut app = FindState::default();
        app.open_scope(root.into(), "a".into());
        app.find_results_tabs[0].query_input = "old".into();
        app.find_results_tabs[0].replace_input = "new".into();
        let effects = handle(
            &mut app,
            Some(root),
            vec!["/tmp/project/a.rs".into()],
            FindMessage::FileTreeFindReplace("a".into(), ReplaceAction::Request),
        );
        let [FindEffect::Search { request_id, files, .. }] = effects.as_slice() else {
            panic!("replacement must search before confirmation");
        };
        assert_eq!(files.len(), 1);
        assert_eq!(app.find_results_tabs[0].replace_state, ReplaceState::Searching);
        let _task = app.track_search("a".into(), *request_id, iced::Task::<()>::none());
        let effects = handle(
            &mut app,
            Some(root),
            vec![],
            FindMessage::FileTreeFindCompleted {
                request_id: Some(*request_id),
                tab_id: "a".into(),
                title: "Search".into(),
                scope_path: root.into(),
                query: "old".into(),
                replace_text: "new".into(),
                case_sensitive: false,
                whole_word: false,
                use_regex: false,
                matches: vec![find_match(" old")],
                error: None,
                localized_error: None,
                limit_reached: truncated,
            },
        );
        assert!(!effects.iter().any(|effect| matches!(effect, FindEffect::Replace { .. })));
        let tab = &app.find_results_tabs[0];
        assert_eq!(tab.replace_state == ReplaceState::Confirming, !truncated);
        assert_eq!(tab.can_replace(), !truncated);
    }
}
