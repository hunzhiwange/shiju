use super::*;
use serde_json::json;
use vw_api_session::CollaborationModelSource;

fn agent(key: &str, display_name: &str) -> CollaborationAgent {
    CollaborationAgent {
        key: key.into(),
        display_name: display_name.into(),
        runtime: "local".into(),
        effective_model: None,
        model_source: CollaborationModelSource::Inherited,
        unavailable_reason: None,
    }
}

fn trace(d: &CollaborationDraft, body: &str, tags: &[(&str, usize, usize)]) {
    assert_eq!(d.body(), body);
    assert_eq!(
        d.mentions().iter().map(|m| (m.key.as_str(), m.start, m.end)).collect::<Vec<_>>(),
        tags
    );
}

#[test]
fn collab_07_mixed_edit_trace_and_request() {
    let a = agent("a", "审 查");
    let b = agent("b", "审 查");
    let mut d = CollaborationDraft::default();
    d.paste("@\"a b\" $skill\n").unwrap();
    trace(&d, "@\"a b\" $skill\n", &[]);
    d.insert_agent(&a).unwrap();
    trace(&d, "@\"a b\" $skill\n@审 查", &[("a", 14, 22)]);
    d.paste("🙂").unwrap();
    trace(&d, "@\"a b\" $skill\n@审 查🙂", &[("a", 14, 22)]);
    d.insert_agent(&b).unwrap();
    trace(&d, "@\"a b\" $skill\n@审 查🙂@审 查", &[("a", 14, 22), ("b", 26, 34)]);
    d.select_chars(0..0).unwrap();
    d.insert_agent(&a).unwrap();
    trace(
        &d,
        "@审 查@\"a b\" $skill\n@审 查🙂@审 查",
        &[("a", 0, 8), ("a", 22, 30), ("b", 34, 42)],
    );
    let intent = d.intent(CollaborationMode::Direct, &[a, b]).unwrap();
    assert_eq!(
        serde_json::to_value(intent).unwrap(),
        json!({
            "body":"@审 查@\"a b\" $skill\n@审 查🙂@审 查","mode":"direct",
            "selection":{"mentions":[
                {"key":"a","label":"@审 查","start":0,"end":8},
                {"key":"a","label":"@审 查","start":22,"end":30},
                {"key":"b","label":"@审 查","start":34,"end":42}
            ]}
        })
    );
}

#[test]
fn collab_07_grapheme_selection_atomic_delete_and_history() {
    let mut d = CollaborationDraft::default();
    d.paste("e\u{301}👩‍💻").unwrap();
    assert_eq!(d.char_to_byte(1), None);
    assert_eq!(d.byte_to_char(2), None);
    assert_eq!(d.byte_to_char(3), Some(2));
    assert!(d.select_chars(2..4).is_err());
    d.backspace().unwrap();
    assert_eq!(d.body(), "e\u{301}");
    d.insert_agent(&agent("a", "中文")).unwrap();
    d.select_chars(3..4).unwrap();
    assert_eq!(d.selection_chars(), 2..5);
    let before = d.snapshot();
    d.backspace().unwrap();
    trace(&d, "e\u{301}", &[]);
    assert!(d.undo());
    assert!(d.snapshot() == before);
    assert!(d.redo());
    d.backspace().unwrap();
    assert_eq!(d.body(), "");
    assert!(d.undo());
    d.paste("x").unwrap();
    assert!(!d.redo());
}

#[test]
fn collab_07_rebuild_matches_known_edit_and_restores_selection() {
    let mut d = CollaborationDraft::default();
    d.paste("先").unwrap();
    d.insert_agent(&agent("a", "A")).unwrap();
    d.paste("。").unwrap();
    let generation = d.begin_candidates();
    let mut rebuilt = d.clone();
    d.select_chars(0..1).unwrap();
    assert!(!d.is_current(generation));
    d.paste("🙂再").unwrap();
    rebuilt.rebuild("🙂再@A。").unwrap();
    assert!(d.snapshot() == rebuilt.snapshot());
    let wire = serde_json::to_string(&d.snapshot()).unwrap();
    let restored = CollaborationDraft::restore(serde_json::from_str(&wire).unwrap()).unwrap();
    assert!(restored.snapshot() == d.snapshot());
    let mut forged = d.snapshot();
    forged.mentions[0].start = 1;
    assert!(CollaborationDraft::restore(forged).is_err());
}

#[test]
fn collab_07_plain_paste_and_stale_catalog_never_rebind() {
    let mut d = CollaborationDraft::default();
    d.insert_agent(&agent("a", "file")).unwrap();
    d.paste(" @file user@mail\n@\"a b\" $skill").unwrap();
    assert_eq!(d.file_scan_body(), "      @file user@mail\n@\"a b\" $skill");
    for candidate in [agent("b", "file"), agent("a", "renamed")] {
        assert!(matches!(
            d.intent(CollaborationMode::Direct, &[candidate]),
            Err(DraftError::LostBinding)
        ));
    }
    d.select_chars(0..5).unwrap();
    d.paste("@file").unwrap();
    assert!(d.mentions().is_empty());
    assert_eq!(d.file_scan_body(), d.body());
    assert!(d.undo());
    assert_eq!(d.rebuild("@fXle @file user@mail\n@\"a b\" $skill"), Err(DraftError::LostBinding));
    assert!(d.mentions().is_empty());
    assert_eq!(d.file_scan_body(), "      @file user@mail\n@\"a b\" $skill");
    assert!(d.intent(CollaborationMode::Plan, &[]).is_err());
    d.select_chars(0..5).unwrap();
    d.paste("text").unwrap();
    assert!(d.intent(CollaborationMode::Plan, &[]).is_ok());
}

#[test]
fn collab_07_ambiguous_rebuild_does_not_guess_identity() {
    let mut d = CollaborationDraft::default();
    d.insert_agent(&agent("a", "A")).unwrap();
    d.insert_agent(&agent("b", "A")).unwrap();
    assert_eq!(d.rebuild("@A"), Err(DraftError::LostBinding));
    assert_eq!(d.file_scan_body(), "  ");
    assert!(d.mentions().is_empty());
    assert!(d.undo());
    d.backspace().unwrap();
    trace(&d, "@A", &[("a", 0, 2)]);
}

#[test]
fn collab_07_whole_selection_paste_is_plain_and_invalidates_candidates() {
    let mut d = CollaborationDraft::default();
    d.insert_agent(&agent("a", "A")).unwrap();
    d.select_chars(1..1).unwrap();
    assert_eq!(d.selection_chars(), 2..2);
    d.select_chars(0..2).unwrap();
    let first = d.begin_candidates();
    let second = d.begin_candidates();
    assert!(!d.is_current(first));
    assert!(d.is_current(second));
    d.paste("@A").unwrap();
    trace(&d, "@A", &[]);
    assert!(!d.is_current(second));
    assert!(d.undo());
    trace(&d, "@A", &[("a", 0, 2)]);
    let mut unavailable = agent("a", "A");
    unavailable.unavailable_reason = Some(vw_api_session::CollaborationError::Denied);
    assert!(d.intent(CollaborationMode::Direct, &[unavailable]).is_err());
}

#[test]
fn workbench_bindings_follow_edits_and_do_not_alias_native_roles() {
    let target = WorkbenchTarget {
        project: "project".into(),
        directory: "/repo".into(),
        runtime: WorkbenchRuntime::Tui,
    };
    let mut draft = CollaborationDraft::default();
    let role = agent("same", "Nova");
    draft.insert_agent(&role).unwrap();
    draft.paste(" 和 ").unwrap();
    draft.insert_workbench("same", "Nova", target.clone()).unwrap();
    draft.select_chars(0..0).unwrap();
    draft.paste("请").unwrap();
    let offset = "请@Nova 和 ".len();
    assert_eq!(draft.workbench().get(&offset), Some(&target));
    assert!(!draft.file_scan_body().contains('@'));
    assert!(draft.intent(CollaborationMode::Plan, std::slice::from_ref(&role)).is_err());
    let saved = serde_json::to_string(&draft.snapshot()).unwrap();
    let mut restored = CollaborationDraft::restore(serde_json::from_str(&saved).unwrap()).unwrap();
    let end = restored.body().chars().count();
    restored.select_chars(end..end).unwrap();
    restored.backspace().unwrap();
    assert!(restored.workbench().is_empty());
    assert!(restored.undo());
    assert_eq!(restored.workbench().get(&offset), Some(&target));
    assert!(restored.validate_roles(&[]).is_err());
    assert!(restored.validate_roles(&[role]).is_ok());
    assert_eq!(restored.body(), "请@Nova 和 @Nova");
    assert!(restored.redo());
    restored.paste("@Nova").unwrap();
    assert!(restored.workbench().is_empty());
}

#[test]
fn send_check_survives_caret_motion_but_not_edits_retries_or_replay() {
    let mut draft = CollaborationDraft::default();
    draft.insert_agent(&agent("review", "审查")).unwrap();
    draft.paste(" 看这里").unwrap();
    let submitted = draft.snapshot();
    let first = draft.begin_send_check();
    draft.select_chars(0..0).unwrap();
    assert!(!draft.is_current(first));
    assert!(draft.accept_send_check(first, &submitted));
    assert!(!draft.accept_send_check(first, &submitted));

    let old = draft.begin_send_check();
    let current = draft.begin_send_check();
    assert!(!draft.accept_send_check(old, &submitted));
    draft.paste("请").unwrap();
    assert!(draft.undo());
    assert!(!draft.accept_send_check(current, &submitted));
}
