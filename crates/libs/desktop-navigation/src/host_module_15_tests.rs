use crate::panel::work_sidebar::{Message, State, update};
use crate::presentation::*;

#[test]
fn work_sidebar_filter_messages_select_and_reset_real_filters() {
    let mut app = State::default();

    let _task = update(&mut app, Message::WorkSidebarFilterToggled);
    assert!(app.work_sidebar_filter_open);

    let _task = update(
        &mut app,
        Message::WorkSidebarFilterScopeSelected(WorkSidebarFilterScope::CurrentProject),
    );
    let _task = update(
        &mut app,
        Message::WorkSidebarFilterStatusSelected(WorkSidebarFilterStatus::InProgress),
    );
    let _task = update(
        &mut app,
        Message::WorkSidebarFilterTimeSelected(WorkSidebarFilterTime::LastSevenDays),
    );
    assert_eq!(app.work_sidebar_filter_scope, WorkSidebarFilterScope::CurrentProject);
    assert_eq!(app.work_sidebar_filter_status, WorkSidebarFilterStatus::InProgress);
    assert_eq!(app.work_sidebar_filter_time, WorkSidebarFilterTime::LastSevenDays);

    let _task = update(&mut app, Message::WorkSidebarFilterReset);
    assert_eq!(app.work_sidebar_filter_scope, WorkSidebarFilterScope::All);
    assert_eq!(app.work_sidebar_filter_status, WorkSidebarFilterStatus::All);
    assert_eq!(app.work_sidebar_filter_time, WorkSidebarFilterTime::All);

    let _task = update(&mut app, Message::WorkSidebarFilterClosed);
    assert!(!app.work_sidebar_filter_open);
}

#[test]
fn work_sidebar_tabs_and_load_more_keep_independent_limits() {
    let mut app = State::default();
    assert_eq!(app.work_sidebar_tab, WorkSidebarTab::Tasks);
    assert_eq!(app.work_sidebar_visible_tasks, WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS);
    assert_eq!(app.work_sidebar_visible_spaces, 100);

    let _task = update(&mut app, Message::WorkSidebarLoadMorePressed);
    assert_eq!(
        app.work_sidebar_visible_tasks,
        WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS + WORK_SIDEBAR_LOAD_MORE_STEP
    );
    assert_eq!(app.work_sidebar_visible_spaces, 100);

    let _task = update(&mut app, Message::WorkSidebarTabSelected(WorkSidebarTab::Spaces));
    let _task = update(&mut app, Message::WorkSidebarLoadMorePressed);
    assert_eq!(
        app.work_sidebar_visible_spaces,
        100 + WORK_SIDEBAR_LOAD_MORE_STEP
    );

    let _task = update(
        &mut app,
        Message::WorkSidebarFilterStatusSelected(WorkSidebarFilterStatus::Completed),
    );
    assert_eq!(app.work_sidebar_visible_tasks, WORK_SIDEBAR_INITIAL_VISIBLE_ITEMS);
    assert_eq!(app.work_sidebar_visible_spaces, 100);
}

#[test]
fn work_sidebar_space_tasks_load_more_increments_per_space_and_resets_on_filter() {
    let mut app = State::default();
    let path = "/workspace/alpha".to_string();

    let _task = update(&mut app, Message::WorkSidebarSpaceTasksLoadMorePressed(path.clone()));
    assert_eq!(
        app.work_sidebar_space_task_visible.get(&path),
        Some(&(WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE + WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP))
    );

    let _task = update(&mut app, Message::WorkSidebarSpaceTasksLoadMorePressed(path.clone()));
    assert_eq!(
        app.work_sidebar_space_task_visible.get(&path),
        Some(
            &(WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE
                + WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP * 2)
        )
    );

    let other = "/workspace/beta".to_string();
    let _task = update(&mut app, Message::WorkSidebarSpaceTasksLoadMorePressed(other.clone()));
    assert_eq!(
        app.work_sidebar_space_task_visible.get(&other),
        Some(&(WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE + WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP))
    );
    assert_eq!(
        app.work_sidebar_space_task_visible.get(&path),
        Some(
            &(WORK_SIDEBAR_SPACE_TASKS_INITIAL_VISIBLE
                + WORK_SIDEBAR_SPACE_TASKS_LOAD_MORE_STEP * 2)
        )
    );

    let _task = update(&mut app, Message::WorkSidebarFilterReset);
    assert!(app.work_sidebar_space_task_visible.is_empty());
}

#[test]
fn work_space_picker_messages_open_and_close_popover() {
    let mut app = State::default();

    let _task = update(&mut app, Message::WorkSpacePickerToggled);
    assert!(app.work_space_picker_open);

    update(&mut app, Message::WorkSpacePickerQueryChanged("src".into()));
    assert_eq!(app.work_space_picker_query, "src");
    let _task = update(&mut app, Message::WorkSpacePickerClosed);
    assert!(!app.work_space_picker_open);
    assert!(app.work_space_picker_query.is_empty());
}

#[test]
fn work_sidebar_more_and_filter_popovers_are_mutually_exclusive() {
    let mut app = State::default();

    let _task = update(&mut app, Message::WorkSidebarMoreOpened);
    assert!(app.work_sidebar_more_open);
    assert!(!app.work_sidebar_filter_open);

    let _task = update(&mut app, Message::WorkSidebarFilterToggled);
    assert!(!app.work_sidebar_more_open);
    assert!(app.work_sidebar_filter_open);

    let _task = update(&mut app, Message::WorkSidebarMoreOpened);
    let _task = update(&mut app, Message::WorkSidebarMoreClosed);
    assert!(!app.work_sidebar_more_open);
}

#[test]
fn work_sidebar_project_nav_hover_shows_create_entry_and_clears_on_collapse() {
    let mut app = State::default();
    assert!(!app.work_sidebar_project_nav_hovered);

    let _task = update(&mut app, Message::WorkSidebarProjectNavHovered(true));
    assert!(app.work_sidebar_project_nav_hovered);

    let _task = update(&mut app, Message::WorkSidebarProjectNavHovered(false));
    assert!(!app.work_sidebar_project_nav_hovered);

    let _task = update(&mut app, Message::WorkSidebarProjectNavHovered(true));
    let _task = update(&mut app, Message::WorkSidebarToggled);
    assert!(app.work_sidebar_collapsed);
    assert!(!app.work_sidebar_project_nav_hovered);
}

#[test]
fn task_status_collapsed_groups_and_expanded_spaces_round_trip_through_config() {
    use crate::panel::work_sidebar::TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY;
    use crate::panel::work_workspace::{
        Message as WorkspaceMessage, WORK_EXPANDED_SPACES_PREF_KEY, update as update_workspace,
    };

    let mut sidebar = State::default();
    assert!(sidebar.work_task_collapsed_groups.is_empty());
    assert!(sidebar.code_task_collapsed_groups.is_empty());
    assert!(sidebar.work_space_collapsed_groups.is_empty());

    let saved = update(&mut sidebar, Message::WorkTaskGroupToggled(TaskStatusGroup::Completed))
        .expect("toggling work task group should emit preference patch");
    assert_eq!(saved.0, TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY);
    assert!(sidebar.work_task_collapsed_groups.contains(&TaskStatusGroup::Completed));

    let _ = update(
        &mut sidebar,
        Message::WorkSpaceTaskGroupToggled("/workspace/a".into(), TaskStatusGroup::Unread),
    );
    let saved = update(&mut sidebar, Message::CodeTaskGroupToggled(TaskStatusGroup::Pinned))
        .expect("toggling code task group should emit preference patch");

    let mut workspace = crate::app_init::work_workspace();
    update_workspace(&mut workspace, WorkspaceMessage::WorkSpaceToggled("/workspace/a".into()));
    let cfg = serde_json::json!({
        (TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY): saved.1,
        (WORK_EXPANDED_SPACES_PREF_KEY): workspace.expanded_spaces_json(),
    });

    let restored_sidebar = crate::app_init::sidebar(&cfg);
    assert!(restored_sidebar.work_task_collapsed_groups.contains(&TaskStatusGroup::Completed));
    assert!(restored_sidebar.code_task_collapsed_groups.contains(&TaskStatusGroup::Pinned));
    assert!(
        restored_sidebar
            .work_space_collapsed_groups
            .get("/workspace/a")
            .is_some_and(|groups| groups.contains(&TaskStatusGroup::Unread))
    );

    let restored_workspace = crate::app_init::work_workspace_from_config(&cfg);
    assert!(restored_workspace.work_expanded_spaces.contains("/workspace/a"));

    let _ = update(
        &mut sidebar,
        Message::WorkSpaceTaskGroupToggled("/workspace/a".into(), TaskStatusGroup::Unread),
    );
    assert!(!sidebar.work_space_collapsed_groups.contains_key("/workspace/a"));

    let _ = update(
        &mut sidebar,
        Message::OpenCreateCustomSectionModal(Some(CustomSectionTarget::Project {
            path: "/workspace/a".into(),
        })),
    );
    let _ = update(&mut sidebar, Message::CustomSectionModalNameChanged("你好222".into()));
    let custom_saved = update(&mut sidebar, Message::CustomSectionModalSubmitted)
        .expect("submitting custom section modal should emit preference patch");
    assert_eq!(custom_saved.0, SIDEBAR_CUSTOM_SECTIONS_PREF_KEY);
    let sec_id = sidebar.custom_sections.sections[0].id.clone();
    assert_eq!(sidebar.custom_sections.section_id_for_project("/workspace/a"), Some(sec_id.as_str()));

    let restored_custom = crate::app_init::sidebar(&serde_json::json!({
        (SIDEBAR_CUSTOM_SECTIONS_PREF_KEY): custom_saved.1,
    }));
    assert_eq!(restored_custom.custom_sections.sections[0].name, "你好222");
    assert_eq!(
        restored_custom.custom_sections.section_id_for_project("/workspace/a"),
        Some(sec_id.as_str())
    );

    let menu_key = CustomSectionMenuKey {
        scope: "work_tasks".into(),
        section_id: sec_id.clone(),
    };
    let _ = update(&mut sidebar, Message::CustomSectionMenuToggled(menu_key.clone()));
    assert_eq!(sidebar.custom_section_menu.as_ref(), Some(&menu_key));
    let _ = update(&mut sidebar, Message::CustomSectionMenuToggled(menu_key.clone()));
    assert!(sidebar.custom_section_menu.is_none());

    let _ = update(
        &mut sidebar,
        Message::OpenArchiveCustomSectionChatsModal {
            section_id: sec_id.clone(),
            chat_count: 0,
            project_path: None,
            fallback_name: None,
        },
    );
    assert!(sidebar.custom_section_modal.is_none());

    let _ = update(&mut sidebar, Message::CustomSectionMenuToggled(menu_key));
    let _ = update(
        &mut sidebar,
        Message::OpenArchiveCustomSectionChatsModal {
            section_id: sec_id.clone(),
            chat_count: 2,
            project_path: None,
            fallback_name: None,
        },
    );
    assert!(sidebar.custom_section_menu.is_none());
    assert_eq!(
        sidebar.custom_section_modal,
        Some(crate::presentation::CustomSectionModalState {
            mode: crate::presentation::CustomSectionModalMode::ArchiveChats {
                section_id: sec_id.clone(),
                chat_count: 2,
                project_path: None,
            },
            name: "你好222".into(),
        })
    );
    let _ = update(&mut sidebar, Message::CustomSectionModalCancelled);
    assert!(sidebar.custom_section_modal.is_none());

    // Built-in section rename and archive confirmation modal
    let completed_key = crate::presentation::STATUS_GROUP_COMPLETED_KEY.to_owned();
    let _ = update(
        &mut sidebar,
        Message::OpenRenameCustomSectionModal {
            section_id: completed_key.clone(),
            fallback_name: Some("Completed".into()),
        },
    );
    assert_eq!(
        sidebar.custom_section_modal,
        Some(crate::presentation::CustomSectionModalState {
            mode: crate::presentation::CustomSectionModalMode::Rename {
                section_id: completed_key.clone(),
            },
            name: "Completed".into(),
        })
    );
    let _ = update(&mut sidebar, Message::CustomSectionModalNameChanged("归档前".into()));
    let rename_saved = update(&mut sidebar, Message::CustomSectionModalSubmitted);
    assert!(rename_saved.is_some());
    assert_eq!(
        sidebar.custom_sections.section_display_name(&completed_key, "已完成"),
        "归档前"
    );
    let _ = update(
        &mut sidebar,
        Message::OpenArchiveCustomSectionChatsModal {
            section_id: completed_key.clone(),
            chat_count: 3,
            project_path: Some("/workspace/a".into()),
            fallback_name: Some("已完成".into()),
        },
    );
    assert_eq!(
        sidebar.custom_section_modal,
        Some(crate::presentation::CustomSectionModalState {
            mode: crate::presentation::CustomSectionModalMode::ArchiveChats {
                section_id: completed_key,
                chat_count: 3,
                project_path: Some("/workspace/a".into()),
            },
            name: "归档前".into(),
        })
    );
    let _ = update(&mut sidebar, Message::CustomSectionModalCancelled);
    assert!(sidebar.custom_section_modal.is_none());

    assert!(sidebar.custom_sections.set_sort_mode(&sec_id, CustomSectionSortMode::Updated, &[], &[]));
    let _ = update(
        &mut sidebar,
        Message::AssignSessionCustomSection {
            session_id: "s-a".into(),
            section_id: Some(sec_id.clone()),
        },
    );
    let _ = update(
        &mut sidebar,
        Message::AssignSessionCustomSection {
            session_id: "s-b".into(),
            section_id: Some(sec_id.clone()),
        },
    );
    let sort_saved = update(
        &mut sidebar,
        Message::SetCustomSectionSortMode {
            section_id: sec_id.clone(),
            sort_mode: CustomSectionSortMode::Manual,
            seed_sessions: vec!["s-a".into(), "s-b".into()],
            seed_projects: vec!["/workspace/a".into()],
        },
    );
    assert!(sort_saved.is_some());
    assert_eq!(sidebar.custom_sections.sort_mode(&sec_id), CustomSectionSortMode::Manual);

    let _ = update(
        &mut sidebar,
        Message::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_id.clone(),
            kind: CustomSectionItemKind::Session,
            visible: vec!["s-a".into(), "s-b".into()],
            event: desktop_workspace::project_order::view::DragEvent::Start("s-b".into()),
        },
    );
    let _ = update(
        &mut sidebar,
        Message::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_id.clone(),
            kind: CustomSectionItemKind::Session,
            visible: vec!["s-a".into(), "s-b".into()],
            event: desktop_workspace::project_order::view::DragEvent::Hover("s-a".into()),
        },
    );
    let drop_saved = update(
        &mut sidebar,
        Message::CustomSectionFinishDrag(desktop_workspace::project_order::view::DragEvent::Drop),
    );
    assert!(drop_saved.is_some());
    assert_eq!(
        sidebar.custom_sections.section(&sec_id).unwrap().manual_session_order,
        vec!["s-b", ""]
    );

    // Dragging an unsectioned conversation onto another custom section header works without manual sort
    update(
        &mut sidebar,
        Message::OpenCreateCustomSectionModal(None),
    );
    update(
        &mut sidebar,
        Message::CustomSectionModalNameChanged("高级分区".into()),
    );
    let _ = update(&mut sidebar, Message::CustomSectionModalSubmitted);
    let sec_advanced = sidebar.custom_sections.sections[1].id.clone();
    assert!(sidebar.custom_sections.set_sort_mode(
        &sec_advanced,
        CustomSectionSortMode::Updated,
        &[],
        &[],
    ));
    assert_eq!(sidebar.custom_sections.sort_mode(&sec_advanced), CustomSectionSortMode::Updated);

    let _ = update(
        &mut sidebar,
        Message::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: crate::presentation::SPACE_GROUP_UNSECTIONED_KEY.into(),
            kind: CustomSectionItemKind::Session,
            visible: vec!["s-free".into()],
            event: desktop_workspace::project_order::view::DragEvent::Start("s-free".into()),
        },
    );
    let _ = update(
        &mut sidebar,
        Message::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_advanced.clone(),
            kind: CustomSectionItemKind::Session,
            visible: Vec::new(),
            event: desktop_workspace::project_order::view::DragEvent::Hover(format!(
                "{}{sec_advanced}",
                crate::presentation::SECTION_HEADER_DROP_PREFIX
            )),
        },
    );
    let cross_drop_saved = update(
        &mut sidebar,
        Message::CustomSectionFinishDrag(desktop_workspace::project_order::view::DragEvent::Drop),
    );
    assert!(cross_drop_saved.is_some());
    assert_eq!(
        sidebar.custom_sections.section_id_for_session("s-free"),
        Some(sec_advanced.as_str())
    );
}

mod layout;

mod popovers;

mod tabs;
mod settings;

mod update;

mod geometry;
mod file_hover;

mod notifications;

mod external;

mod mobile;
