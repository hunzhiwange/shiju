use super::{
    CustomSectionDragState, CustomSectionItemKind, CustomSectionSortMode, CustomSectionsCatalog,
    SECTION_HEADER_DROP_PREFIX, SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, SPACE_GROUP_PINNED_KEY,
    SPACE_GROUP_PROJECTS_KEY, SPACE_GROUP_UNSECTIONED_KEY,
};

#[test]
fn custom_sections_crud_assignment_and_cleanup_round_trip() {
    let mut catalog = CustomSectionsCatalog::default();
    assert_eq!(catalog.create_section("   "), None);

    let first = catalog.create_section("  你好  ").expect("valid section");
    let second = catalog.create_section("你好222").expect("second section");
    assert_ne!(first, second);
    assert_eq!(catalog.section_name(&first), Some("你好"));
    assert_eq!(catalog.sort_mode(&first), CustomSectionSortMode::Updated);

    assert!(catalog.assign_session("s-1", Some(&first)));
    assert!(!catalog.assign_session("s-1", Some(&first)));
    assert!(catalog.assign_project("/workspace/vibe", Some(&first)));
    catalog.toggle_work_task_section(&first);
    catalog.toggle_code_task_section(&second);
    catalog.toggle_work_space_section(SPACE_GROUP_PROJECTS_KEY);
    catalog.toggle_space_inner_section("/workspace/vibe", &first);

    assert_eq!(catalog.section_id_for_session("s-1"), Some(first.as_str()));
    assert_eq!(catalog.section_id_for_project("/workspace/vibe"), Some(first.as_str()));

    assert!(catalog.rename_section(&first, "核心音频"));
    assert_eq!(catalog.section_name(&first), Some("核心音频"));

    let cfg = serde_json::json!({
        (SIDEBAR_CUSTOM_SECTIONS_PREF_KEY): catalog.to_json(),
    });
    let mut restored = CustomSectionsCatalog::from_config(&cfg).expect("restored catalog");
    assert_eq!(restored, catalog);

    assert!(restored.delete_section(&first));
    assert_eq!(restored.section_id_for_session("s-1"), None);
    assert_eq!(restored.section_id_for_project("/workspace/vibe"), None);
    assert!(!restored.collapsed_work_task_sections.contains(&first));
    assert!(restored.collapsed_space_inner_sections.is_empty());
    assert!(restored.collapsed_work_space_sections.contains(SPACE_GROUP_PROJECTS_KEY));
}

#[test]
fn custom_sections_manual_sort_seeds_reorders_and_cleans_up_assignments() {
    let mut catalog = CustomSectionsCatalog::default();
    let sec = catalog.create_section("你好").expect("section");
    let other = catalog.create_section("其他").expect("other");

    for sid in ["s-1", "s-2", "s-3"] {
        assert!(catalog.assign_session(sid, Some(&sec)));
    }
    for path in ["/p/a", "/p/b"] {
        assert!(catalog.assign_project(path, Some(&sec)));
    }

    assert!(catalog.set_sort_mode(
        &sec,
        CustomSectionSortMode::Manual,
        &["s-3".into(), "s-2".into(), "s-1".into()],
        &["/p/b".into(), "/p/a".into()],
    ));
    assert_eq!(catalog.sort_mode(&sec), CustomSectionSortMode::Manual);
    assert_eq!(
        catalog.section(&sec).unwrap().manual_session_order,
        vec!["s-3", "s-2", "s-1"]
    );

    let visible = vec!["s-3".into(), "s-2".into(), "s-1".into()];
    assert!(catalog.move_session_in_section(&sec, &visible, "s-1", "s-3"));
    assert_eq!(
        catalog.section(&sec).unwrap().manual_session_order,
        vec!["s-1", "s-3", "s-2"]
    );

    // Newly assigned chat in Manual mode prepends to top
    assert!(catalog.assign_session("s-new", Some(&sec)));
    assert_eq!(
        catalog.section(&sec).unwrap().manual_session_order,
        vec!["s-new", "s-1", "s-3", "s-2"]
    );

    // Moving a session to another section removes it from the old manual order
    assert!(catalog.assign_session("s-3", Some(&other)));
    assert_eq!(
        catalog.section(&sec).unwrap().manual_session_order,
        vec!["s-new", "s-1", "s-2"]
    );

    let visible_projects = vec!["/p/b".into(), "/p/a".into()];
    assert!(catalog.move_project_in_section(&sec, &visible_projects, "/p/a", "/p/b"));
    let mut items = vec!["/p/b", "/p/a"];
    catalog.sort_projects_in_section(&sec, &mut items, |p| *p);
    assert_eq!(items, vec!["/p/a", "/p/b"]);

    let cfg = serde_json::json!({
        (SIDEBAR_CUSTOM_SECTIONS_PREF_KEY): catalog.to_json(),
    });
    let restored = CustomSectionsCatalog::from_config(&cfg).expect("restored");
    assert_eq!(restored, catalog);
}

#[test]
fn cross_section_session_drag_moves_into_headers_manual_rows_pinned_and_unsectioned() {
    let mut catalog = CustomSectionsCatalog::default();
    let sec_a = catalog.create_section("我的分支33").expect("sec a");
    let sec_b = catalog.create_section("高级分区").expect("sec b");

    assert!(catalog.assign_session("s-in-a", Some(&sec_a)));
    assert!(catalog.assign_session("s-b-1", Some(&sec_b)));
    assert!(catalog.assign_session("s-b-2", Some(&sec_b)));

    // 1. Drag unsectioned session onto collapsed/empty custom section header
    let header_b = format!("{SECTION_HEADER_DROP_PREFIX}{sec_b}");
    let drag_from_unsectioned = CustomSectionDragState {
        scope: "work_tasks".into(),
        section_id: SPACE_GROUP_UNSECTIONED_KEY.into(),
        kind: CustomSectionItemKind::Session,
        visible: vec!["s-free".into()],
        source: "s-free".into(),
        target: Some(header_b.clone()),
        target_section_id: Some(sec_b.clone()),
        target_visible: Vec::new(),
    };
    assert!(catalog.can_accept_session_drop(&drag_from_unsectioned, &sec_b, Some(&header_b)));
    assert!(!catalog.can_accept_session_drop(
        &drag_from_unsectioned,
        SPACE_GROUP_UNSECTIONED_KEY,
        Some(&format!("{SECTION_HEADER_DROP_PREFIX}status:completed")),
    ));
    assert!(catalog.apply_session_drop(&drag_from_unsectioned));
    assert_eq!(catalog.section_id_for_session("s-free"), Some(sec_b.as_str()));

    // 2. Drag from sec_a onto a specific row inside manual-sorted sec_b
    assert!(catalog.set_sort_mode(
        &sec_b,
        CustomSectionSortMode::Manual,
        &["s-b-1".into(), "s-b-2".into(), "s-free".into()],
        &[],
    ));
    let drag_a_to_b_row = CustomSectionDragState {
        scope: "work_tasks".into(),
        section_id: sec_a.clone(),
        kind: CustomSectionItemKind::Session,
        visible: vec!["s-in-a".into()],
        source: "s-in-a".into(),
        target: Some("s-b-2".into()),
        target_section_id: Some(sec_b.clone()),
        target_visible: vec!["s-b-1".into(), "s-b-2".into(), "s-free".into()],
    };
    // Own section header is rejected; target section row is accepted
    assert!(!catalog.can_accept_session_drop(
        &drag_a_to_b_row,
        &sec_a,
        Some(&format!("{SECTION_HEADER_DROP_PREFIX}{sec_a}")),
    ));
    assert!(catalog.can_accept_session_drop(&drag_a_to_b_row, &sec_b, Some("s-b-2")));
    assert!(catalog.apply_session_drop(&drag_a_to_b_row));
    assert_eq!(catalog.section_id_for_session("s-in-a"), Some(sec_b.as_str()));
    assert_eq!(
        catalog.section(&sec_b).unwrap().manual_session_order,
        vec!["s-b-1", "s-in-a", "s-b-2", "s-free"]
    );

    // 3. Drag out of sec_b onto status group header -> removes from custom section
    let status_header = format!("{SECTION_HEADER_DROP_PREFIX}status:completed");
    let drag_to_unsectioned = CustomSectionDragState {
        scope: "work_tasks".into(),
        section_id: sec_b.clone(),
        kind: CustomSectionItemKind::Session,
        visible: vec!["s-in-a".into()],
        source: "s-in-a".into(),
        target: Some(status_header.clone()),
        target_section_id: Some(SPACE_GROUP_UNSECTIONED_KEY.into()),
        target_visible: Vec::new(),
    };
    assert!(catalog.apply_session_drop(&drag_to_unsectioned));
    assert_eq!(catalog.section_id_for_session("s-in-a"), None);
}

#[test]
fn pinned_section_sort_mode_manual_order_and_pin_recording_round_trip() {
    let mut catalog = CustomSectionsCatalog::default();
    assert_eq!(catalog.sort_mode(SPACE_GROUP_PINNED_KEY), CustomSectionSortMode::Updated);
    assert_eq!(catalog.pinned_manual_order_when_active(), None);

    let seed = vec!["p-2".into(), "p-1".into()];
    assert!(catalog.set_sort_mode(
        SPACE_GROUP_PINNED_KEY,
        CustomSectionSortMode::Manual,
        &seed,
        &[],
    ));
    assert_eq!(catalog.sort_mode(SPACE_GROUP_PINNED_KEY), CustomSectionSortMode::Manual);
    assert_eq!(catalog.pinned_manual_order_when_active(), Some(seed.as_slice()));

    assert!(catalog.move_session_in_section(SPACE_GROUP_PINNED_KEY, &seed, "p-1", "p-2"));
    assert_eq!(catalog.pinned_manual_session_order, vec!["p-1", "p-2"]);

    assert!(catalog.record_pinned_session("p-new", true));
    assert_eq!(catalog.pinned_manual_session_order, vec!["p-new", "p-1", "p-2"]);
    assert!(catalog.record_pinned_session("p-1", false));
    assert_eq!(catalog.pinned_manual_session_order, vec!["p-new", "p-2"]);

    let cfg = serde_json::json!({
        (SIDEBAR_CUSTOM_SECTIONS_PREF_KEY): catalog.to_json(),
    });
    let restored = CustomSectionsCatalog::from_config(&cfg).expect("restored");
    assert_eq!(restored, catalog);
}

#[test]
fn cross_section_session_drag_moves_into_headers_manual_rows_pinned_and_unsectioned() {
    let mut catalog = CustomSectionsCatalog::default();
    let sec_a = catalog.create_section("我的分支33").expect("sec a");
    let sec_b = catalog.create_section("高级分区").expect("sec b");

    assert!(catalog.assign_session("s-in-a", Some(&sec_a)));
    assert!(catalog.assign_session("s-b-1", Some(&sec_b)));
    assert!(catalog.assign_session("s-b-2", Some(&sec_b)));

    // 1. Drag unsectioned session onto collapsed/empty custom section header
    let header_b = format!("{SECTION_HEADER_DROP_PREFIX}{sec_b}");
    let drag_from_unsectioned = CustomSectionDragState {
        scope: "work_tasks".into(),
        section_id: SPACE_GROUP_UNSECTIONED_KEY.into(),
        kind: CustomSectionItemKind::Session,
        visible: vec!["s-free".into()],
        source: "s-free".into(),
        target: Some(header_b.clone()),
        target_section_id: Some(sec_b.clone()),
        target_visible: Vec::new(),
    };
    assert!(catalog.can_accept_session_drop(&drag_from_unsectioned, &sec_b, Some(&header_b)));
    assert!(!catalog.can_accept_session_drop(
        &drag_from_unsectioned,
        SPACE_GROUP_UNSECTIONED_KEY,
        Some(&format!("{SECTION_HEADER_DROP_PREFIX}status:completed")),
    ));
    assert!(catalog.apply_session_drop(&drag_from_unsectioned));
    assert_eq!(catalog.section_id_for_session("s-free"), Some(sec_b.as_str()));

    // 2. Drag from sec_a onto a specific row inside manual-sorted sec_b
    assert!(catalog.set_sort_mode(
        &sec_b,
        CustomSectionSortMode::Manual,
        &["s-b-1".into(), "s-b-2".into(), "s-free".into()],
        &[],
    ));
    let drag_a_to_b_row = CustomSectionDragState {
        scope: "work_tasks".into(),
        section_id: sec_a.clone(),
        kind: CustomSectionItemKind::Session,
        visible: vec!["s-in-a".into()],
        source: "s-in-a".into(),
        target: Some("s-b-2".into()),
        target_section_id: Some(sec_b.clone()),
        target_visible: vec!["s-b-1".into(), "s-b-2".into(), "s-free".into()],
    };
    // Own section header is rejected; target section row is accepted
    assert!(!catalog.can_accept_session_drop(
        &drag_a_to_b_row,
        &sec_a,
        Some(&format!("{SECTION_HEADER_DROP_PREFIX}{sec_a}")),
    ));
    assert!(catalog.can_accept_session_drop(&drag_a_to_b_row, &sec_b, Some("s-b-2")));
    assert!(catalog.apply_session_drop(&drag_a_to_b_row));
    assert_eq!(catalog.section_id_for_session("s-in-a"), Some(sec_b.as_str()));
    assert_eq!(
        catalog.section(&sec_b).unwrap().manual_session_order,
        vec!["s-b-1", "s-in-a", "s-b-2", "s-free"]
    );

    // 3. Drag out of sec_b onto status group header -> removes from custom section
    let status_header = format!("{SECTION_HEADER_DROP_PREFIX}status:completed");
    let drag_to_unsectioned = CustomSectionDragState {
        scope: "work_tasks".into(),
        section_id: sec_b.clone(),
        kind: CustomSectionItemKind::Session,
        visible: vec!["s-in-a".into()],
        source: "s-in-a".into(),
        target: Some(status_header.clone()),
        target_section_id: Some(SPACE_GROUP_UNSECTIONED_KEY.into()),
        target_visible: Vec::new(),
    };
    assert!(catalog.apply_session_drop(&drag_to_unsectioned));
    assert_eq!(catalog.section_id_for_session("s-in-a"), None);
}
