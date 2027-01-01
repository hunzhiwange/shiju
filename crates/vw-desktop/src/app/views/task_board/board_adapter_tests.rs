use crate::app::message::TaskBoardMessage;
use crate::app::task::{Task, TaskStatus};
use crate::app::{App, Screen};
use desktop_task_board::work_views::{
    BuiltinWorkView, KanbanCardField, SIDEBAR_TASK_PAGE_SIZE, SidebarProjectPreview,
    SidebarWorkView, TaskBoardViewMode, WorkDisplay, WorkProjectTab, WorkSort,
};
fn dispatch(app: &mut App, message: TaskBoardMessage) {
    let _ = crate::app::message::task_board::update(app, message);
}

#[test]
fn inactive_board_keeps_its_own_tasks_and_hides_edit_controls() {
    let app = App::new().0;
    let mut board = desktop_task_board::state::State::new(&serde_json::Value::Null, 0);
    board.task_board_tasks = (0..25).map(|_| Task::new(20)).collect();
    board.task_board_context_menu = Some(("first".into(), 1.0, 2.0));
    let surface = super::Surface { app: &app, board: &board, path: "/project", focused: false };
    let view = super::view(surface);
    assert_eq!(view.task_board_tasks.len(), 25);
    assert!(view.task_board_context_menu.is_none());
    assert!(view.slots.list_cell_editor.is_none());
    assert!(view.slots.table_column_picker.is_none());
    let _ = super::build(surface);
}

#[test]
fn kanban_uses_shared_bulk_selection_and_delete_confirmation() {
    use crate::app::message::task_board::list_bulk_delete_count;
    use desktop_task_board::bulk::ListBulkPicker;
    use desktop_task_board::work_views::KanbanGrouping;

    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some("/project-a".into());
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Kanban));
    let mut pool = Task::new(20);
    pool.status = TaskStatus::Pool;
    let mut pending = Task::new(20);
    pending.status = TaskStatus::Pending;
    pending.assignee = "another-assignee".into();
    let mut archived = Task::new(20);
    archived.archived = true;
    let pool_id = pool.id.clone();
    let pending_id = pending.id.clone();
    let archived_id = archived.id.clone();
    app.task_board.task_board_tasks = vec![pool, pending, archived];

    for grouping in [KanbanGrouping::Status, KanbanGrouping::Assignee] {
        let mut display = app.task_board.work_display_options().clone();
        display.kanban_grouping = grouping;
        dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(display));
        for id in [&pool_id, &pending_id, &archived_id] {
            dispatch(
                &mut app,
                TaskBoardMessage::SetListTaskSelection {
                    task_ids: vec![id.clone()],
                    selected: true,
                },
            );
        }
        let selected = &app.task_board.task_board_selected_tasks;
        assert_eq!(selected.len(), 2);
        assert!(selected.contains(&pool_id));
        assert!(selected.contains(&pending_id));
        let _ = super::build_kanban_board(&app);
        dispatch(&mut app, TaskBoardMessage::ShowListBulkPicker(Some(ListBulkPicker::Delete)));
        assert_eq!(list_bulk_delete_count(&app), 2);
        dispatch(&mut app, TaskBoardMessage::ClearListTaskSelection);
        assert!(app.task_board.task_board_selected_tasks.is_empty());
        assert_eq!(list_bulk_delete_count(&app), 0);
    }
}

#[test]
fn list_cell_edit_requires_the_open_task_and_field_and_keeps_bulk_selection() {
    use desktop_task_board::bulk::{ListBulkAction, ListBulkPicker, ListBulkResult};

    let (mut app, _) = App::new();
    let project_path = "/project-a".to_owned();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some(project_path.clone());
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::List));
    let task = Task::new(20);
    let other = Task::new(20);
    let task_id = task.id.clone();
    let other_id = other.id.clone();
    app.task_board.task_board_tasks = vec![task, other];
    app.task_board.task_board_selected_tasks.extend([task_id.clone(), other_id.clone()]);

    dispatch(
        &mut app,
        TaskBoardMessage::ShowListCellPicker {
            task_id: task_id.clone(),
            picker: ListBulkPicker::Priority,
        },
    );
    assert_eq!(app.task_board.list_cell_picker, Some((task_id.clone(), ListBulkPicker::Priority)));
    for (id, action) in [
        (other_id.clone(), ListBulkAction::SetPriority(100)),
        (task_id.clone(), ListBulkAction::SetAssignee("someone".into())),
    ] {
        dispatch(&mut app, TaskBoardMessage::ApplyListCellAction { task_id: id, action });
        assert!(app.task_board.list_bulk_pending.is_none());
    }

    dispatch(
        &mut app,
        TaskBoardMessage::ApplyListCellAction {
            task_id: task_id.clone(),
            action: ListBulkAction::SetPriority(100),
        },
    );
    let generation = app.task_board.list_bulk_pending.expect("cell edit was submitted");
    dispatch(
        &mut app,
        TaskBoardMessage::ListBulkActionCompleted {
            project_path,
            generation,
            assignee: None,
            deleted: false,
            single: true,
            result: Ok(ListBulkResult {
                succeeded: vec![task_id.clone()],
                failed: 0,
                updated_task: None,
            }),
        },
    );
    assert!(app.task_board.list_cell_picker.is_none());
    assert!(app.task_board.list_bulk_pending.is_none());
    let selected = &app.task_board.task_board_selected_tasks;
    assert_eq!(selected.len(), 2);
    assert!(selected.contains(&task_id) && selected.contains(&other_id));
}

#[test]
fn table_property_cell_edits_keep_the_open_field_and_task_scope() {
    use desktop_task_board::bulk::{ListBulkAction, ListBulkPicker};
    use desktop_task_board::work_views::WorkTableColumnsAnchor;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyKind as Kind,
        AgentSchedulerTaskPropertyValue as Value,
    };

    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some("/project-a".into());
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Table));
    let header = WorkTableColumnsAnchor::Header(None);
    dispatch(&mut app, TaskBoardMessage::ShowWorkTableColumns(Some(header.clone())));
    dispatch(&mut app, TaskBoardMessage::SearchWorkTableColumns("estimate".into()));
    assert_eq!(app.task_board.work_table_columns_menu, Some((header, "estimate".into())));

    let field_id = "estimate".to_owned();
    app.task_board.task_properties.push(AgentSchedulerTaskPropertyDto {
        id: field_id.clone(),
        name: "Estimate".to_owned(),
        kind: Kind::Number,
        icon: Default::default(),
        description: String::new(),
        options: Vec::new(),
        archived: false,
    });
    let mut options = app.task_board.work_display_options().clone();
    options.table_property_ids.push(field_id.clone());
    dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(options));
    let task = Task::new(999);
    let task_id = task.id.clone();
    app.task_board.task_board_tasks.push(task);
    dispatch(
        &mut app,
        TaskBoardMessage::ShowListCellPicker {
            task_id: task_id.clone(),
            picker: ListBulkPicker::Property(field_id.clone()),
        },
    );
    assert!(app.task_board.work_table_columns_menu.is_none());
    dispatch(
        &mut app,
        TaskBoardMessage::ApplyListCellAction {
            task_id,
            action: ListBulkAction::SetProperty { field_id: "other".into(), value: None },
        },
    );
    assert!(app.task_board.list_bulk_pending.is_none());
    dispatch(&mut app, TaskBoardMessage::DraftListBulkProperty(Some(Value::Number("2.5".into()))));
    dispatch(&mut app, TaskBoardMessage::SubmitListBulkProperty);
    assert!(app.task_board.list_bulk_pending.is_some());
    assert!(app.task_board.task_board_selected_tasks.is_empty());
}

#[test]
fn work_sidebar_personal_marks_are_project_scoped() {
    let (mut app, _) = App::new();
    app.navigation_tabs.project_path = Some("/project-a".into());
    let task = Task::new(20);
    app.task_board.task_board_tasks = vec![task.clone()];
    dispatch(&mut app, TaskBoardMessage::TogglePersonalTask(task.id.clone()));
    dispatch(&mut app, TaskBoardMessage::SelectWorkView(BuiltinWorkView::MyTasks));
    assert!(app.task_board.work_task_visible("/project-a", &task, false));
    assert!(!app.task_board.work_task_visible("/project-b", &task, false));
    dispatch(&mut app, TaskBoardMessage::TogglePersonalTask(task.id.clone()));
    assert!(!app.task_board.work_task_visible("/project-a", &task, false));
}

#[test]
fn work_project_filter_is_unrestricted_until_a_project_is_selected() {
    use desktop_task_board::state::WorkProjectSnapshot;
    use desktop_task_board::work_views::{WorkScopeField, WorkScopeSelection};

    let (mut app, _) = App::new();
    app.navigation_tabs.project_path = Some("/project-a".into());
    app.task_board.work_snapshot_project_id = Some("project-a".into());
    let task = Task::new(20);
    app.task_board.work_project_snapshots.push(WorkProjectSnapshot {
        project_id: "project-b".into(),
        directory: "/project-b".into(),
        name: Some("Project B".into()),
        settings: Default::default(),
        tasks: vec![task.clone()],
        task_parent_ids: Default::default(),
        read_model: Default::default(),
        read_task_ids: Default::default(),
        viewed_at_ms: Default::default(),
        personal_task_ids: Default::default(),
        subscribed_task_ids: Default::default(),
    });
    assert_eq!(
        crate::app::views::task_board::work_filter_scope::project_ids(&app).collect::<Vec<_>>(),
        ["project-a", "project-b"],
    );
    let board = &mut app.task_board;
    let visible = |board: &desktop_task_board::state::State| {
        let project = &board.work_project_snapshots[0];
        (
            board.work_task_visible("/project-a", &task, false),
            board.work_project_task_visible(project, &project.tasks[0], false),
        )
    };
    assert_eq!(visible(board), (true, true));

    for (excluded, expected) in [(false, (false, true)), (true, (true, false))] {
        board.work_filter.scopes.insert(
            WorkScopeField::Project,
            WorkScopeSelection { values: ["project-b".into()].into(), excluded },
        );
        assert_eq!(visible(board), expected);
    }
    board.work_filter.scopes.clear();
    assert_eq!(visible(board), (true, true));
}
#[test]
fn work_sidebar_switch_clears_transient_selection() {
    let (mut app, _) = App::new();
    app.task_board.task_board_selected_tasks.insert("hidden".into());
    app.task_board.task_board_dragging = Some(("hidden".into(), TaskStatus::Pending));
    dispatch(&mut app, TaskBoardMessage::SelectWorkView(BuiltinWorkView::MyTasks));
    assert!(app.task_board.task_board_selected_tasks.is_empty());
    assert!(app.task_board.task_board_dragging.is_none());
}

#[test]
fn project_selection_follows_explicit_project_and_saved_view() {
    use crate::app::views::task_board::project::selected_project_path;
    use desktop_task_board::work_views::{
        SavedWorkView, WorkScopeField, WorkScopeSelection, WorkViewFilter,
    };

    let (mut app, _) = App::new();
    let path = "/project-a";
    app.navigation_tabs.project_path = Some(path.into());
    app.task_board.work_prefs_project = Some(path.into());
    app.task_board.work_snapshot_project_id = Some("project-a".into());
    app.task_board.saved_work_views.push(SavedWorkView {
        id: "project-tasks".into(),
        name: "Project tasks".into(),
        filter: WorkViewFilter {
            scopes: [(
                WorkScopeField::Project,
                WorkScopeSelection { values: ["project-a".into()].into(), excluded: false },
            )]
            .into(),
            ..Default::default()
        },
        display: None,
        preset: None,
    });

    for view in [BuiltinWorkView::MyTasks, BuiltinWorkView::AllTasks] {
        app.task_board.work_project = Some(Default::default());
        assert_eq!(selected_project_path(&app), Some(path));
        dispatch(&mut app, TaskBoardMessage::SelectWorkView(view));
        assert_eq!(selected_project_path(&app), None);

        dispatch(&mut app, TaskBoardMessage::OpenSavedWorkView("project-tasks".into()));
        assert_eq!(selected_project_path(&app), Some(path));
        dispatch(&mut app, TaskBoardMessage::SelectWorkView(view));
        assert_eq!(selected_project_path(&app), None);
    }
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path));
}

#[test]
fn work_sidebar_subscribed_view_matches_the_current_viewer_and_expands_independently() {
    let (mut app, _) = App::new();
    let task = Task::new(20);
    let board = &mut app.task_board;
    board.work_viewer_id = Some("viewer-a".into());
    board.work_subscriptions.insert("viewer-a".into(), [task.id.clone()].into());
    let view = SidebarWorkView::Builtin(BuiltinWorkView::Subscribed);
    dispatch(&mut app, TaskBoardMessage::ToggleWorkSidebarView(view.clone()));
    assert!(app.task_board.work_sidebar_view_expanded(&view));
    assert_eq!(app.task_board.work_view, BuiltinWorkView::AllTasks);
    dispatch(&mut app, TaskBoardMessage::SelectWorkView(BuiltinWorkView::Subscribed));
    assert!(app.task_board.work_task_visible("/project-a", &task, false));
    app.task_board.work_viewer_id = Some("viewer-b".into());
    assert!(!app.task_board.work_task_visible("/project-a", &task, false));
}
#[test]
fn work_sidebar_select_all_excludes_hidden_tasks() {
    let (mut app, _) = App::new();
    app.navigation_tabs.project_path = Some("/project-a".into());
    let visible = Task::new(20);
    let mut hidden = visible.clone();
    hidden.id = "hidden".into();
    app.task_board.task_board_tasks = vec![visible.clone(), hidden.clone()];
    dispatch(&mut app, TaskBoardMessage::TogglePersonalTask(visible.id.clone()));
    dispatch(&mut app, TaskBoardMessage::SelectWorkView(BuiltinWorkView::MyTasks));
    dispatch(&mut app, TaskBoardMessage::SelectAllTasksInStatus(visible.status));
    assert!(app.task_board.task_board_selected_tasks.contains(&visible.id));
    assert!(!app.task_board.task_board_selected_tasks.contains(&hidden.id));
}
#[test]
fn work_sidebar_project_message_opens_work_and_clears_snapshot() {
    let (mut app, _) = App::new();
    let path = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    app.navigation_tabs.project_path = Some("/previous-project".into());
    app.task_board.task_board_tasks = vec![Task::new(20)];
    dispatch(&mut app, TaskBoardMessage::OpenWorkProjectTasks(path.clone()));
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path.as_str()));
    assert!(app.task_board.show_task_board);
    assert_eq!(app.navigation_tabs.screen, crate::app::Screen::TaskBoard);
    assert!(app.task_board.task_board_tasks.is_empty());
    assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Tasks);
    assert_eq!(app.task_board.work_display_mode(), TaskBoardViewMode::Detailed);
    assert!(!app.task_board.work_display_options().hide_empty_statuses);
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Table));
    dispatch(&mut app, TaskBoardMessage::SelectWorkProjectTab(WorkProjectTab::Activity));
    dispatch(
        &mut app,
        TaskBoardMessage::OpenWorkProjectTasks("/missing-work-sidebar-project".into()),
    );
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path.as_str()));
    assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Activity);
    dispatch(&mut app, TaskBoardMessage::OpenWorkProjectTasks(path));
    assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Tasks);
    assert_eq!(app.task_board.work_display_mode(), TaskBoardViewMode::Table);
    dispatch(&mut app, TaskBoardMessage::SelectWorkView(BuiltinWorkView::AllTasks));
    assert!(app.task_board.work_project.is_none());
    assert_eq!(app.task_board.work_display_mode(), TaskBoardViewMode::Detailed);
}

#[test]
fn task_detail_breadcrumb_opens_project_tasks() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().to_string_lossy().into_owned();

    for from_project_overview in [true, false] {
        let (mut app, _) = App::new();
        app.navigation_tabs.screen = Screen::TaskBoard;
        app.navigation_tabs.project_path = Some(path.clone());
        if from_project_overview {
            dispatch(&mut app, TaskBoardMessage::OpenWorkProject(path.clone()));
            assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Overview);
        }
        let task = Task::new(20);
        let task_id = task.id.clone();
        app.task_board.task_board_tasks = vec![task];
        dispatch(
            &mut app,
            TaskBoardMessage::OpenTaskDetail { project_path: path.clone(), task_id },
        );
        assert!(app.task_board.task_board_viewing_logs.is_some());
        assert!(!app.task_board.work_detail_inline);

        dispatch(&mut app, TaskBoardMessage::BackToProjectTasks);

        assert_eq!(app.navigation_tabs.project_path.as_ref(), Some(&path));
        assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Tasks);
        assert!(
            app.task_board.task_board_viewing_logs.is_none() || app.task_board.work_detail_inline
        );
    }
}

#[test]
fn all_tasks_detailed_keeps_both_projects_visible_on_first_cross_project_click() {
    use desktop_task_board::state::WorkProjectSnapshot;

    let workspace = tempfile::tempdir().unwrap();
    let first = workspace.path().join("first");
    let second = workspace.path().join("second");
    std::fs::create_dir(&first).unwrap();
    std::fs::create_dir(&second).unwrap();
    let first = first.to_string_lossy().into_owned();
    let second = second.to_string_lossy().into_owned();
    let mut first_task = Task::new(20);
    first_task.id = "first-task".into();
    let mut second_task = Task::new(20);
    second_task.id = "second-task".into();

    let (mut app, _) = App::new();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some(first.clone());
    app.task_board.work_prefs_project = Some(first.clone());
    app.task_board.work_snapshot_project_id = Some("first".into());
    app.task_board.work_viewer_id = None;
    app.task_board.task_board_worktree_pixel_office = false;
    app.task_board.switch_work_view(BuiltinWorkView::AllTasks);
    *app.task_board.work_display_mode_mut() = TaskBoardViewMode::Detailed;
    app.task_board.work_filter.priority_min = Some(0);
    let all_tasks = SidebarWorkView::Builtin(BuiltinWorkView::AllTasks);
    app.task_board.work_sidebar_view_expansion.insert(all_tasks.clone(), true);
    app.task_board.work_read_task_ids.insert(first_task.id.clone());
    app.task_board.task_board_tasks = vec![first_task.clone()];
    app.task_board.work_project_snapshots = vec![WorkProjectSnapshot {
        project_id: "second".into(),
        directory: second.clone(),
        name: None,
        settings: Default::default(),
        tasks: vec![second_task.clone()],
        task_parent_ids: Default::default(),
        read_model: Default::default(),
        read_task_ids: [second_task.id.clone()].into(),
        viewed_at_ms: Default::default(),
        personal_task_ids: Default::default(),
        subscribed_task_ids: Default::default(),
    }];

    for (project_path, task_id, message) in [
        (
            &second,
            &second_task.id,
            TaskBoardMessage::SelectWorkDetailedTask {
                project_path: second.clone(),
                task_id: second_task.id.clone(),
            },
        ),
        (
            &first,
            &first_task.id,
            TaskBoardMessage::OpenSidebarProjectTask {
                project_path: first.clone(),
                task_id: first_task.id.clone(),
            },
        ),
    ] {
        dispatch(&mut app, message);

        let board = &app.task_board;
        assert_eq!(app.navigation_tabs.project_path.as_ref(), Some(project_path));
        assert!(board.work_project.is_none());
        assert_eq!(board.work_view, BuiltinWorkView::AllTasks);
        assert_eq!(board.work_filter.priority_min, Some(0));
        assert!(board.work_sidebar_view_expanded(&all_tasks));
        assert!(board.work_detail_inline);
        assert_eq!(&board.detail.project, project_path);
        assert_eq!(&board.detail.task_id, task_id);
        assert!(super::detailed_task_visible(&app, &first, &first_task.id));
        assert!(super::detailed_task_visible(&app, &second, &second_task.id));
    }
}

#[test]
fn project_display_switch_preserves_independent_board_and_list_options() {
    let (mut app, _) = App::new();
    app.task_board.work_project = Some(Default::default());
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Kanban));
    let kanban = WorkDisplay {
        sort: WorkSort::Title,
        ascending: true,
        show_subtasks: false,
        hidden_statuses: vec![TaskStatus::Pending],
        card_fields: vec![KanbanCardField::DueDate],
        ..Default::default()
    };
    dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(kanban.clone()));

    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::List));
    let mut list = app.task_board.work_display_options().clone();
    assert_eq!(list.sort, WorkSort::Created);
    assert!(list.show_subtasks);
    assert!(list.hidden_statuses.is_empty());
    list.sort = WorkSort::Updated;
    list.hidden_statuses.push(TaskStatus::Pool);
    list.card_fields = vec![KanbanCardField::Labels];
    dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(list.clone()));

    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Kanban));
    assert_eq!(app.task_board.work_display_options(), &kanban);
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::List));
    assert_eq!(app.task_board.work_display_options(), &list);
}

#[test]
fn task_board_display_preferences_restore_in_a_fresh_app() {
    use desktop_task_board::work_views::{TableColumn, TableGrouping};

    let _process_state = crate::app::TEST_PROCESS_STATE_LOCK.lock().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().to_string_lossy().into_owned();
    let open_board = || {
        let (mut app, _) = App::new();
        app.navigation_tabs.screen = Screen::TaskBoard;
        app.navigation_tabs.project_path = Some(path.clone());
        dispatch(&mut app, TaskBoardMessage::LoadTasks);
        app
    };

    let mut app = open_board();
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::List));
    let mut list = app.task_board.work_display_options().clone();
    list.sort = WorkSort::Title;
    dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(list.clone()));

    dispatch(&mut app, TaskBoardMessage::OpenWorkProjectTasks(path.clone()));
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Table));
    let mut table = app.task_board.work_display_options().clone();
    table.table_columns = vec![TableColumn::Number, TableColumn::Assignee];
    table.table_grouping = TableGrouping::Assignee;
    dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(table.clone()));

    let recent = BuiltinWorkView::RecentlyViewed;
    dispatch(&mut app, TaskBoardMessage::SelectWorkView(recent));
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Kanban));
    dispatch(&mut app, TaskBoardMessage::ShowWorkSidebarCounts(false));
    drop(app);

    let mut restored = open_board();
    assert_eq!(restored.task_board.work_display_mode(), TaskBoardViewMode::List);
    assert_eq!(restored.task_board.work_display_options(), &list);
    dispatch(&mut restored, TaskBoardMessage::OpenWorkProjectTasks(path));
    assert_eq!(restored.task_board.work_display_mode(), TaskBoardViewMode::Table);
    assert_eq!(restored.task_board.work_display_options(), &table);
    dispatch(&mut restored, TaskBoardMessage::SelectWorkView(recent));
    assert_eq!(restored.task_board.work_display_mode(), TaskBoardViewMode::Kanban);
}

#[test]
fn swimlane_column_visibility_yields_to_the_status_filter() {
    let (mut app, _) = App::new();
    app.task_board.work_project = Some(Default::default());
    let mut task = Task::new(20);
    task.status = TaskStatus::Pool;
    let path = "/project-a";

    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Swimlane));
    let mut options = app.task_board.work_display_options().clone();
    options.hidden_statuses.push(task.status);
    dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(options));
    assert!(!app.task_board.work_task_visible(path, &task, false));

    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Kanban));
    assert!(app.task_board.work_task_visible(path, &task, false));
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Swimlane));
    let key =
        desktop_task_model::default_task_workflow().status_definition(task.status).unwrap().key;
    app.task_board.work_filter.status_keys.push(key.to_owned());
    assert!(app.task_board.work_task_visible(path, &task, false));
    assert_eq!(app.task_board.work_display_options().hidden_statuses, [task.status]);
}

#[test]
fn gantt_view_visibility_uses_task_dates_and_its_own_completed_setting() {
    let (mut app, _) = App::new();
    app.task_board.work_project = Some(Default::default());
    let mut task = Task::new(20);
    let path = "/project-a";

    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Gantt));
    assert!(!app.task_board.work_task_visible(path, &task, false));
    task.due_date = Some("2026-12-03".into());
    assert!(app.task_board.work_task_visible(path, &task, false));
    task.status = TaskStatus::Completed;
    assert!(!app.task_board.work_task_visible(path, &task, false));

    let mut options = app.task_board.work_display_options().clone();
    options.gantt_show_completed = true;
    dispatch(&mut app, TaskBoardMessage::ChangeWorkDisplay(options));
    assert!(app.task_board.work_task_visible(path, &task, false));
    dispatch(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::Table));
    assert!(!app.task_board.work_display_options().gantt_show_completed);
}

#[test]
fn project_previews_disclose_independently_and_discard_stale_results() {
    let (mut app, _) = App::new();
    let current = "/current-project".to_owned();
    let other = "/another-project".to_owned();
    app.navigation_tabs.project_path = Some(current.clone());
    app.workspace_state.recent_projects = vec![current.clone(), other.clone()];
    dispatch(&mut app, TaskBoardMessage::ToggleSidebarProject(current.clone()));
    dispatch(&mut app, TaskBoardMessage::ToggleSidebarProject(other.clone()));
    let Some(SidebarProjectPreview::Loading(first_request)) =
        app.task_board.work_sidebar_projects[&other].preview.as_ref()
    else {
        panic!("expanding an inactive project should start a preview request");
    };
    let first_request = *first_request;
    dispatch(&mut app, TaskBoardMessage::LoadMoreSidebarProjectTasks(other.clone()));
    assert_eq!(app.task_board.work_sidebar_projects[&other].limit, SIDEBAR_TASK_PAGE_SIZE * 2);
    assert_eq!(app.task_board.work_sidebar_projects[&current].limit, SIDEBAR_TASK_PAGE_SIZE);
    dispatch(&mut app, TaskBoardMessage::ToggleSidebarProject(other.clone()));
    dispatch(&mut app, TaskBoardMessage::ToggleSidebarProject(other.clone()));
    dispatch(
        &mut app,
        TaskBoardMessage::SidebarProjectTasksLoaded {
            project_path: other.clone(),
            generation: first_request,
            result: None,
        },
    );
    assert!(matches!(
        app.task_board.work_sidebar_projects[&other].preview.as_ref(),
        Some(SidebarProjectPreview::Loading(request)) if *request != first_request
    ));
    assert_eq!(app.navigation_tabs.project_path, Some(current));
}

#[test]
fn sidebar_create_preselects_its_project_without_navigating() {
    let (mut app, _) = App::new();
    let current = "/current-project".to_owned();
    let other = "/another-project".to_owned();
    app.navigation_tabs.screen = crate::app::Screen::TaskBoard;
    app.navigation_tabs.project_path = Some(current.clone());
    app.workspace_state.recent_projects = vec![current.clone(), other.clone()];
    dispatch(&mut app, TaskBoardMessage::CreateTaskInProject(other.clone()));
    assert!(app.task_board.task_board_create_modal_open);
    assert_eq!(app.task_board.create.project_path, Some(other));
    assert_eq!(app.navigation_tabs.project_path, Some(current));
}

#[test]
fn create_completion_opens_detail_before_refresh_unless_continuing() {
    use crate::app::message::task_board::next_agent_scheduler_status_generation;
    use desktop_task_board::creation::Event;
    use vw_api_agent_scheduler::AgentSchedulerTaskBoardStatusResponse;

    let (mut app, _) = App::new();
    let project = "/test-project".to_owned();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some(project.clone());
    app.task_board.task_board_worktree_pixel_office = false;
    let mut created = Task::new(20);
    created.id = "TEST-42".into();
    let stale_generation = next_agent_scheduler_status_generation();

    for close_after_create in [false, true] {
        app.task_board.task_board_create_modal_open = true;
        app.task_board.task_board_close_after_create = close_after_create;
        app.task_board.create.project_path = Some(project.clone());
        app.task_board.create.submitting = true;
        app.task_board.create.submit_request = 1;
        dispatch(
            &mut app,
            TaskBoardMessage::Creation(Event::Submitted {
                generation: 1,
                result: Ok(Box::new((created.clone(), Default::default()))),
            }),
        );

        assert_eq!(app.task_board.task_board_create_modal_open, !close_after_create);
        assert!(!app.task_board.create.submitting);
        if close_after_create {
            assert_eq!(app.task_board.detail.task_id, created.id);
            assert_eq!(app.task_board.detail.project, project);
        } else {
            assert!(app.task_board.task_board_viewing_logs.is_none());
            assert_eq!(app.task_board.create.project_path.as_ref(), Some(&project));
        }
    }

    dispatch(
        &mut app,
        TaskBoardMessage::AgentSchedulerStatusLoaded {
            project_path: project,
            generation: stale_generation,
            result: Ok(AgentSchedulerTaskBoardStatusResponse {
                project_id: "test-project".into(),
                read_model: Default::default(),
                tasks: Vec::new(),
            }),
        },
    );
    assert_eq!(app.task_board.detail.task_id, created.id);
}

#[test]
fn create_completion_opens_detail_in_the_selected_project() {
    use desktop_task_board::creation::Event;

    let (mut app, _) = App::new();
    let project = "/selected-project".to_owned();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some("/another-project".into());
    app.task_board.task_board_worktree_pixel_office = false;
    app.task_board.task_board_create_modal_open = true;
    app.task_board.task_board_close_after_create = true;
    app.task_board.create.project_path = Some(project.clone());
    app.task_board.create.submitting = true;
    app.task_board.create.submit_request = 1;
    let mut created = Task::new(20);
    created.id = "TEST-42".into();

    dispatch(
        &mut app,
        TaskBoardMessage::Creation(Event::Submitted {
            generation: 1,
            result: Ok(Box::new((created, Default::default()))),
        }),
    );

    assert_eq!(app.navigation_tabs.screen, Screen::TaskBoard);
    assert_eq!(app.navigation_tabs.project_path.as_ref(), Some(&project));
    assert_eq!(app.task_board.detail.project, project);
    assert_eq!(app.task_board.detail.task_id, "TEST-42");
}

#[test]
fn new_task_keeps_status_selected_before_project() {
    use desktop_task_board::creation::{Event, Field};
    use vw_api_agent_scheduler::AgentSchedulerTaskBoardStatusResponse;

    let (mut app, _) = App::new();
    let path = "/test-project".to_owned();
    app.navigation_tabs.project_path = None;
    app.workspace_state.recent_projects = vec![path.clone()];
    app.task_board.task_board_settings = Default::default();

    dispatch(&mut app, TaskBoardMessage::CreateTask);
    assert!(app.task_board.create.project_path.is_none());
    dispatch(&mut app, TaskBoardMessage::Creation(Event::EditField(Some(Field::Status))));
    dispatch(&mut app, TaskBoardMessage::Creation(Event::PickStatus(TaskStatus::Completed)));
    assert_eq!(app.task_board.create.status, Some(TaskStatus::Completed));

    dispatch(&mut app, TaskBoardMessage::Creation(Event::PickProject(path)));
    let generation = app.task_board.create.project_request;
    dispatch(
        &mut app,
        TaskBoardMessage::Creation(Event::ProjectLoaded {
            generation,
            result: Ok(Box::new(AgentSchedulerTaskBoardStatusResponse {
                project_id: "test-project".into(),
                read_model: Default::default(),
                tasks: Vec::new(),
            })),
        }),
    );
    app.task_board.task_board_draft.description = "Already completed".into();
    dispatch(&mut app, TaskBoardMessage::CreateTaskSubmitted);
    let request = app.task_board.create.retry_request.as_ref().expect("create request");
    assert_eq!(request.metadata["task_board.status_key"], "completed");
}

#[test]
fn task_pool_reuses_its_main_tab_and_restores_its_project() {
    use crate::app::Message;
    use crate::app::message::{ViewMessage, task_board};

    let (mut app, _) = App::new();
    let path = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    dispatch(&mut app, TaskBoardMessage::OpenWorkProject(path.clone()));
    dispatch(&mut app, TaskBoardMessage::ToggleBoard);
    let id = task_board::TAB_ID;
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(id));
    assert_eq!(app.navigation_tabs.open_tabs.iter().filter(|tab| tab.id == id).count(), 1);

    let (project_tab_id, _) = desktop_workspace::projects::project_tab(&path);
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(project_tab_id))));
    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert!(!app.task_board.show_task_board);
    assert!(app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == id));

    let _ = app.update(Message::View(Box::new(ViewMessage::GoHome)));
    assert!(app.navigation_tabs.project_path.is_none());
    let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(id.into()))));
    assert_eq!(app.navigation_tabs.screen, Screen::TaskBoard);
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path.as_str()));

    let _ = app.update(Message::View(Box::new(ViewMessage::TabClosed(id.into()))));
    assert_ne!(app.navigation_tabs.screen, Screen::TaskBoard);
    assert!(!app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == id));
}

pub(in crate::app::views::task_board) fn ai_create_fixture(app: &mut App, acp: bool) {
    use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
    use desktop_task_board::creation::{AiAgent, AiDirectory, AiEvent, Event};
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

    app.task_board.task_board_create_modal_open = true;
    app.task_board.create.project_path = Some("/project-a".into());
    app.task_board.create.settings = Some(Default::default());
    app.task_board.task_board_close_after_create = false;
    app.task_board.task_board_clear_prompt_after_create = true;
    app.task_board.task_board_draft.description = "Original title".into();
    app.task_board.task_board_draft.prompt = "Original description".into();
    dispatch(app, TaskBoardMessage::Creation(Event::Ai(AiEvent::UseAgent(true))));
    let generation = app.task_board.create.ai.as_ref().unwrap().directory_request.unwrap();
    let agent = AiAgent { id: "fixture-agent".into(), label: "Fixture agent".into() };
    let directory = AiDirectory {
        agents: vec![agent.clone()],
        selected: agent,
        default_model: (!acp).then(|| "fixture/model".into()),
        acp_backend: acp.then(|| "codex".into()),
        acp_sources: acp.then(|| {
            vec![
                AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
                AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel },
            ]
        }),
        models: Some(vec![ProviderModelsSummary {
            id: "fixture".into(),
            name: "Fixture provider".into(),
            models: vec![ModelSummary {
                id: "model".into(),
                name: "Fixture model".into(),
                enabled: true,
                toolcall: true,
                attachment: false,
                context_limit: 1024,
                detail: serde_json::json!({
                    "api": {"id": "o3", "adapter": "openai-compatible"},
                    "capabilities": {
                        "reasoning": acp,
                        "reasoning_options": [{"type": "effort", "values": ["low", "high"]}]
                    }
                }),
            }],
        }]),
    };
    dispatch(
        app,
        TaskBoardMessage::Creation(Event::Ai(AiEvent::DirectoryLoaded {
            generation,
            result: Ok((directory, Default::default())),
        })),
    );
}

#[test]
fn task_board_handoff_e2e_task_board_ai_create_switches_while_preserving_the_manual_form() {
    use desktop_task_board::creation::{AiEvent, Event};

    let (mut app, _) = App::new();
    ai_create_fixture(&mut app, false);
    dispatch(&mut app, TaskBoardMessage::Creation(Event::Ai(AiEvent::UsePlanSkill(true))));
    dispatch(&mut app, TaskBoardMessage::Creation(Event::Ai(AiEvent::UseAgent(false))));
    assert!(app.task_board.create.ai.is_none());
    assert_eq!(app.task_board.create.project_path.as_deref(), Some("/project-a"));
    assert_eq!(app.task_board.task_board_draft.description, "Original title");
    assert_eq!(app.task_board.task_board_draft.prompt, "Original description");
    assert!(!app.task_board.task_board_close_after_create);
    dispatch(&mut app, TaskBoardMessage::CreateTaskSubmitted);
    let request = app.task_board.create.retry_request.as_ref().unwrap();
    assert_eq!(request.title, "Original title");
    assert_eq!(request.metadata["prompt"], "Original description");
}

#[test]
fn task_board_handoff_e2e_task_board_ai_create_uses_client_model_and_ignores_late_responses() {
    use desktop_chat_input::input_panel::execution_model_picker::Action;
    use desktop_task_board::creation::{AiEvent, Event};
    use vw_api_acp_model::acp_model_source::AcpModelSource;
    use vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft;

    let (mut app, _) = App::new();
    ai_create_fixture(&mut app, true);
    let send = |app: &mut App, value| dispatch(app, TaskBoardMessage::Creation(Event::Ai(value)));
    let request = |app: &App| {
        let board = &app.task_board;
        board
            .create
            .ai
            .as_ref()
            .unwrap()
            .draft_request(&board.task_board_draft.description, &board.task_board_draft.prompt)
    };
    assert!(request(&app).is_none());
    send(
        &mut app,
        AiEvent::Model(Action::Model { provider_id: "fixture".into(), model: "model".into() }),
    );
    send(&mut app, AiEvent::UsePlanSkill(true));
    let shiju = request(&app).unwrap();
    assert_eq!(shiju.model_source, AcpModelSource::SessionModel);
    assert_eq!(shiju.model.as_deref(), Some("fixture/model"));
    assert_eq!(shiju.text, "Original title\n\nOriginal description");
    assert!(shiju.use_plan_skill);

    send(&mut app, AiEvent::Generate);
    let generation = app.task_board.create.ai.as_ref().unwrap().generation.as_ref().unwrap().0;
    let cancellation =
        app.task_board.create.ai.as_ref().unwrap().generation.as_ref().unwrap().1.clone();
    send(&mut app, AiEvent::CancelDraft);
    assert!(app.task_board.create.ai.as_ref().unwrap().generation.is_none());
    assert!(cancellation.is_aborted());
    send(&mut app, AiEvent::Generate);
    send(
        &mut app,
        AiEvent::DraftGenerated {
            generation,
            result: Ok(AgentSchedulerTaskCreationDraft {
                title: "Late".into(),
                description: "Obsolete".into(),
                subtask_phase: None,
                children: Vec::new(),
            }),
        },
    );
    assert!(app.task_board.create.ai.as_ref().unwrap().preview.is_none());
    drop(cancellation);
}

#[test]
fn task_board_handoff_e2e_task_board_ai_create_confirms_edited_single_and_nested_drafts_with_retry()
{
    use desktop_task_board::creation::{AiEvent, Event};
    use vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft as Draft;

    for nested in [false, true] {
        let (mut app, _) = App::new();
        ai_create_fixture(&mut app, false);
        let send =
            |app: &mut App, value| dispatch(app, TaskBoardMessage::Creation(Event::Ai(value)));
        send(&mut app, AiEvent::UsePlanSkill(nested));
        send(&mut app, AiEvent::Generate);
        assert!(app.task_board.create.retry_request.is_none());
        let generation = app.task_board.create.ai.as_ref().unwrap().generation.as_ref().unwrap().0;
        let draft = Draft {
            title: "Root draft".into(),
            description: "Generated instructions".into(),
            subtask_phase: None,
            children: if nested {
                vec![Draft {
                    title: "Child".into(),
                    description: "Child instructions".into(),
                    subtask_phase: Some(1),
                    children: vec![Draft {
                        title: "Grandchild".into(),
                        description: "Grandchild instructions".into(),
                        subtask_phase: Some(2),
                        children: Vec::new(),
                    }],
                }]
            } else {
                Vec::new()
            },
        };
        send(&mut app, AiEvent::DraftGenerated { generation, result: Ok(draft) });
        send(&mut app, AiEvent::Generate);
        assert!(!app.task_board.create.submitting);
        send(&mut app, AiEvent::EditTitle(Vec::new(), "Edited root".into()));
        use iced::widget::text_editor::{Action, Edit};
        send(&mut app, AiEvent::EditDescription(Vec::new(), Action::SelectAll));
        send(
            &mut app,
            AiEvent::EditDescription(
                Vec::new(),
                Action::Edit(Edit::Paste(std::sync::Arc::new("Edited instructions".into()))),
            ),
        );
        if nested {
            send(&mut app, AiEvent::EditTitle(vec![0, 0], "Edited grandchild".into()));
        }
        send(&mut app, AiEvent::Confirm);
        let first = app.task_board.create.retry_request.clone().unwrap();
        assert_eq!(first.title, "Edited root");
        assert_eq!(first.metadata["prompt"], "Edited instructions");
        let wire = serde_json::to_value(&first).unwrap();
        for field in ["agent_id", "model_source", "model", "reasoning_effort", "use_plan_skill"] {
            assert!(wire.get(field).is_none());
            assert!(wire["metadata"].get(field).is_none());
        }
        if nested {
            let tree = app.task_board.create.retry_tree_draft.as_ref().unwrap();
            let grandchild = &tree.children[0].children[0];
            assert_eq!(grandchild.title, "Edited grandchild");
            assert_eq!(grandchild.subtask_phase, Some(2));
        } else {
            assert!(app.task_board.create.retry_tree_draft.is_none());
        }

        let generation = app.task_board.create.submit_request;
        dispatch(
            &mut app,
            TaskBoardMessage::Creation(Event::Submitted {
                generation,
                result: Err("Fixture gateway error".into()),
            }),
        );
        assert!(app.task_board.create.ai.as_ref().unwrap().preview.is_some());
        send(&mut app, AiEvent::Confirm);
        assert_eq!(app.task_board.create.retry_request.as_ref(), Some(&first));
        let generation = app.task_board.create.submit_request;
        dispatch(
            &mut app,
            TaskBoardMessage::Creation(Event::Submitted {
                generation,
                result: Ok(Box::new((
                    Task { id: "new-root".into(), ..Default::default() },
                    Default::default(),
                ))),
            }),
        );
        assert!(app.task_board.task_board_create_modal_open);
        assert!(app.task_board.create.ai.as_ref().unwrap().preview.is_none());
        assert!(app.task_board.task_board_draft.description.is_empty());
    }
}

#[test]
fn task_board_handoff_e2e_task_board_ai_create_project_switch_reloads_and_drops_the_old_preview() {
    use desktop_chat_input::input_panel::execution_model_picker::Action;
    use desktop_task_board::creation::{AiEvent, Event};
    use vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft;

    let (mut app, _) = App::new();
    ai_create_fixture(&mut app, true);
    let send = |app: &mut App, value| dispatch(app, TaskBoardMessage::Creation(Event::Ai(value)));
    send(
        &mut app,
        AiEvent::Model(Action::Model { provider_id: "fixture".into(), model: "model".into() }),
    );
    send(&mut app, AiEvent::UsePlanSkill(true));
    send(&mut app, AiEvent::Generate);
    let old = app.task_board.create.ai.as_ref().unwrap();
    let directory = old.directory.as_ref().unwrap().clone();
    let generation = old.generation.as_ref().unwrap().0;
    app.navigation_tabs.project_path = Some("/project-b".into());
    dispatch(&mut app, TaskBoardMessage::Creation(Event::PickProject("/project-b".into())));
    send(
        &mut app,
        AiEvent::DraftGenerated {
            generation,
            result: Ok(AgentSchedulerTaskCreationDraft {
                title: "Old project".into(),
                description: "Discard this".into(),
                subtask_phase: None,
                children: vec![],
            }),
        },
    );
    let ai = app.task_board.create.ai.as_ref().unwrap();
    assert!(ai.preview.is_none());
    assert!(ai.use_plan_skill);
    assert!(ai.directory.is_none());
    assert_eq!(ai.selected_agent.as_deref(), Some("fixture-agent"));
    let new_generation = ai.directory_request.unwrap();
    send(
        &mut app,
        AiEvent::DirectoryLoaded {
            generation: new_generation,
            result: Ok((directory, Default::default())),
        },
    );
    let ai = app.task_board.create.ai.as_ref().unwrap();
    assert_eq!(ai.directory.as_ref().unwrap().selected.id, "fixture-agent");
    assert_eq!(app.task_board.task_board_draft.description, "Original title");
}

#[test]
fn task_board_handoff_e2e_task_reply_composer_opens_plan_preview_from_a_reply() {
    use desktop_task_board::creation::{AiAgent, AiDirectory, AiEvent, Event as CreateEvent};
    use desktop_task_board::detail::Event;
    use serde_json::json;
    use vw_api_agent_scheduler::{
        AgentSchedulerTaskBoardStatusResponse, AgentSchedulerTaskCreationDraft as Draft,
        TASK_BOARD_CREATE_DETAILS_METADATA_KEY,
    };

    let (mut app, _) = App::new();
    let task = Task {
        prompt: "Original task context".into(),
        description: "Parent task".into(),
        ..Task::new(20)
    };
    let id = task.id.clone();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some("/project-a".into());
    app.task_board.task_board_settings = Default::default();
    app.task_board.detail.project = "/project-a".into();
    app.task_board.detail.task_id = id.clone();
    app.task_board.task_board_viewing_logs = Some(task.clone());
    app.task_board.task_board_tasks.push(task);
    app.task_board.detail.data = Some(serde_json::from_value(json!({
        "created_at_ms": 1, "updated_at_ms": 1,
        "collaboration": {"comments": [{
            "id": "thread", "author": "owner", "body": "Discussion", "created_at_ms": 1
        }, {
            "id": "reply", "reply_to": "thread", "author": "author", "body": "Add coverage", "created_at_ms": 2
        }]}
    })).unwrap());

    dispatch(&mut app, TaskBoardMessage::Detail(Event::CreatePlanFromComment("reply".into())));
    let state = &app.task_board.create;
    assert!(app.task_board.task_board_create_modal_open);
    assert_eq!(state.project_path.as_deref(), Some("/project-a"));
    assert_eq!(state.parent_id.as_deref(), Some(id.as_str()));
    assert_eq!(state.comment_source.as_ref().unwrap().comment_id, "reply");
    let ai = state.ai.as_ref().unwrap();
    assert!(ai.use_plan_skill);
    assert!(ai.generation.is_none());
    assert!(app.task_board.detail.posting_comment.is_none());
    let generation = ai.directory_request.unwrap();
    let project_request = state.project_request;
    let selected = AiAgent { id: "fixture".into(), label: "Fixture".into() };
    let send =
        |app: &mut App, event| dispatch(app, TaskBoardMessage::Creation(CreateEvent::Ai(event)));
    send(
        &mut app,
        AiEvent::DirectoryLoaded {
            generation,
            result: Ok((
                AiDirectory {
                    agents: vec![selected.clone()],
                    selected,
                    default_model: None,
                    acp_backend: None,
                    acp_sources: None,
                    models: Some(vec![]),
                },
                Default::default(),
            )),
        },
    );
    dispatch(
        &mut app,
        TaskBoardMessage::Creation(CreateEvent::ProjectLoaded {
            generation: project_request,
            result: Ok(Box::new(AgentSchedulerTaskBoardStatusResponse {
                project_id: "test-project".into(),
                read_model: Default::default(),
                tasks: Vec::new(),
            })),
        }),
    );
    let board = &app.task_board;
    let request = board
        .create
        .ai
        .as_ref()
        .unwrap()
        .draft_request(&board.task_board_draft.description, &board.task_board_draft.prompt)
        .unwrap();
    assert!(request.text.contains("Add coverage"));
    assert!(request.text.contains("Original task context"));
    assert!(request.use_plan_skill);

    send(&mut app, AiEvent::Generate);
    let generation = app.task_board.create.ai.as_ref().unwrap().generation.as_ref().unwrap().0;
    send(&mut app, AiEvent::CancelDraft);
    assert!(app.task_board.create.ai.as_ref().unwrap().generation.is_none());
    let make = |title: &str, children| Draft {
        title: title.into(),
        description: "Work".into(),
        subtask_phase: None,
        children,
    };
    let response = make("Plan", vec![make("Child", vec![make("Grandchild", vec![])])]);
    send(&mut app, AiEvent::DraftGenerated { generation, result: Ok(response.clone()) });
    assert!(app.task_board.create.ai.as_ref().unwrap().preview.is_none());
    send(&mut app, AiEvent::Generate);
    let generation = app.task_board.create.ai.as_ref().unwrap().generation.as_ref().unwrap().0;
    send(&mut app, AiEvent::DraftGenerated { generation, result: Ok(response) });
    send(&mut app, AiEvent::EditTitle(vec![0, 0], "Edited grandchild".into()));
    send(&mut app, AiEvent::Confirm);
    let state = &app.task_board.create;
    let submitted = state.retry_request.as_ref().unwrap();
    let details = &submitted.metadata[TASK_BOARD_CREATE_DETAILS_METADATA_KEY];
    assert_eq!(details["parent_task_id"], id);
    assert_eq!(details["source_comment_id"], "reply");
    assert_eq!(
        state.retry_tree_draft.as_ref().unwrap().children[0].children[0].title,
        "Edited grandchild"
    );
}
