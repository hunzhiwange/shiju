use super::work_views::*;
use desktop_task_model::{StatusRole, Task, TaskWorkflow, default_task_workflow};

fn workflow() -> TaskWorkflow {
    TaskWorkflow::from(default_task_workflow())
}

fn task() -> Task {
    Task { id: "task-1".into(), priority: 20, ..Task::default() }
}

#[test]
fn work_views_builtin_personal_is_explicit_and_all_excludes_hidden() {
    let workflow = workflow();
    let mut task = task();
    let personal = vec![task.id.clone()];
    let context = WorkFilterContext::default();
    let subscribed = WorkFilterContext { subscribed: true, ..context };
    assert!(!BuiltinWorkView::MyTasks.matches(&task, &workflow, &[], context));
    assert!(BuiltinWorkView::MyTasks.matches(&task, &workflow, &personal, context));
    assert!(BuiltinWorkView::AllTasks.matches(&task, &workflow, &[], context));
    assert!(!BuiltinWorkView::Subscribed.matches(&task, &workflow, &personal, context));
    assert!(BuiltinWorkView::Subscribed.matches(&task, &workflow, &[], subscribed));
    for deleted in [false, true] {
        task.deleted = deleted;
        task.archived = !deleted;
        for view in [
            BuiltinWorkView::MyTasks,
            BuiltinWorkView::AgentExecuting,
            BuiltinWorkView::Subscribed,
            BuiltinWorkView::AllTasks,
        ] {
            assert!(!view.matches(&task, &workflow, &personal, subscribed));
        }
        assert!(!WorkViewFilter::default().matches(&task, &workflow, WorkFilterContext::default()));
    }
}

#[test]
fn work_views_execution_uses_current_workflow_role() {
    let mut workflow = workflow();
    let mut task = task();
    for definition in workflow.statuses.clone() {
        task.status = definition.status;
        assert_eq!(
            BuiltinWorkView::AgentExecuting.matches(&task, &workflow, &[], WorkFilterContext::default()),
            definition.role == StatusRole::Executing
        );
    }
    let definition = &mut workflow.statuses[0];
    task.status = definition.status;
    definition.role = StatusRole::Executing;
    assert!(BuiltinWorkView::AgentExecuting.matches(&task, &workflow, &[], WorkFilterContext::default()));
    workflow.statuses.clear();
    assert!(!BuiltinWorkView::AgentExecuting.matches(&task, &workflow, &[], WorkFilterContext::default()));
}

#[test]
fn builtin_open_and_done_use_workflow_roles_and_personal_views_use_the_viewer() {
    use BuiltinWorkView::*;

    let workflow = workflow();
    let mut task = Task { assignee: "viewer".into(), created_by: Some("creator".into()), ..task() };
    let assigned = WorkFilterContext { viewer_id: Some("viewer"), ..Default::default() };
    let creator = WorkFilterContext { viewer_id: Some("creator"), ..Default::default() };
    assert!(MyOpenTasks.matches(&task, &workflow, &[], assigned));
    assert!(!MyOpenTasks.matches(&task, &workflow, &[], creator));
    assert!(!MyOpenTasks.matches(&task, &workflow, &[task.id.clone()], WorkFilterContext::default()));
    assert!(CreatedByMe.matches(&task, &workflow, &[], creator));
    assert!(!CreatedByMe.matches(&task, &workflow, &[], assigned));

    task.status = workflow.statuses.iter()
        .find(|definition| definition.role == StatusRole::Done).unwrap().status;
    assert!(DoneTasks.matches(&task, &workflow, &[], assigned));
    assert!(!OpenTasks.matches(&task, &workflow, &[], assigned));
    assert!(!MyOpenTasks.matches(&task, &workflow, &[], assigned));
    assert!(CreatedByMe.matches(&task, &workflow, &[], creator));
}

#[test]
fn builtin_recent_views_match_only_their_own_event() {
    use BuiltinWorkView::*;
    use chrono::{Duration, Local};

    let workflow = workflow();
    let now = Local::now();
    let recent = now.timestamp_millis() as u64;
    let old = (now - Duration::days(8)).timestamp_millis() as u64;
    let mut task = Task {
        created_at_ms: old,
        updated_at_ms: recent,
        resolved: true,
        ..task()
    };
    let context = WorkFilterContext::default();
    assert!(RecentlyUpdated.matches(&task, &workflow, &[], context));
    assert!(!RecentlyCreated.matches(&task, &workflow, &[], context));
    assert!(!RecentlyResolved.matches(&task, &workflow, &[], context));
    assert!(!RecentlyViewed.matches(&task, &workflow, &[], context));
    task.created_at_ms = recent;
    task.resolved_at_ms = Some(recent);
    let viewed = WorkFilterContext { viewed_at_ms: Some(recent), ..context };
    assert!(RecentlyCreated.matches(&task, &workflow, &[], context));
    assert!(RecentlyResolved.matches(&task, &workflow, &[], context));
    assert!(RecentlyViewed.matches(&task, &workflow, &[], viewed));
    task.resolved = false;
    assert!(!RecentlyResolved.matches(&task, &workflow, &[], context));
    task.deleted = true;
    assert!(!RecentlyViewed.matches(&task, &workflow, &[], viewed));
}

#[test]
fn resolution_filter_distinguishes_all_results_and_accepts_legacy_values() {
    use desktop_task_model::TaskResolution;

    let workflow = workflow();
    let mut task = task();
    let options = TaskFlag::Resolution.options();
    assert_eq!(options.len(), 11);
    for &option in options {
        let TaskFlagValue::Resolution(resolution) = option else {
            panic!("expected a resolution option");
        };
        assert_eq!(serde_json::json!(resolution), option.filter_key());
        let filter = WorkViewFilter {
            scopes: [(WorkScopeField::Resolution, WorkScopeSelection {
                values: [option.filter_key().to_owned()].into(),
                excluded: false,
            })].into(),
            ..Default::default()
        };
        for &other in options {
            let TaskFlagValue::Resolution(other_resolution) = other else {
                panic!("expected a resolution option");
            };
            task.resolution = Some(other_resolution);
            assert_eq!(
                filter.matches(&task, &workflow, WorkFilterContext::default()),
                other == option,
            );
        }
        task.resolution = None;
        task.resolved = true;
        assert_eq!(
            filter.matches(&task, &workflow, WorkFilterContext::default()),
            resolution == TaskResolution::Resolved,
        );
        task.resolved = false;
        assert_eq!(
            filter.matches(&task, &workflow, WorkFilterContext::default()),
            resolution == TaskResolution::Unresolved,
        );
    }
}

#[test]
fn task_type_filters_match_any_selected_type_and_can_exclude_the_selection() {
    use desktop_task_model::TaskType;

    let workflow = workflow();
    let context = WorkFilterContext::default();
    let mut filter = WorkViewFilter {
        task_types: vec![TaskType::Requirement, TaskType::Story],
        ..Default::default()
    };
    let mut task = task();
    for (kind, included) in [
        (TaskType::Task, false),
        (TaskType::Requirement, true),
        (TaskType::Story, true),
    ] {
        task.task_type = kind;
        filter.task_type_excluded = false;
        assert_eq!(filter.matches(&task, &workflow, context), included);
        filter.task_type_excluded = true;
        assert_eq!(filter.matches(&task, &workflow, context), !included);
    }
    filter.remove(&WorkFilterField::TaskType);
    assert_eq!(filter, WorkViewFilter::default());
}

#[test]
fn task_type_filters_restore_legacy_single_selections_from_saved_rules() {
    use desktop_task_model::TaskType;

    let legacy: WorkViewFilter = serde_json::from_value(serde_json::json!({
        "task_type": "story",
        "task_type_excluded": true,
    })).unwrap();
    assert_eq!(legacy.task_types, [TaskType::Story]);
    assert!(legacy.task_type_excluded);
    let empty: WorkViewFilter = serde_json::from_value(serde_json::json!({"task_type": null})).unwrap();
    assert_eq!(empty, WorkViewFilter::default());

    let saved: WorkViewFilter = serde_json::from_value(serde_json::json!({
        "task_types": ["story", "task", "story"],
    })).unwrap();
    assert_eq!(saved.task_types, [TaskType::Task, TaskType::Story]);
    let serialized = serde_json::to_value(saved).unwrap();
    assert_eq!(serialized["task_types"], serde_json::json!(["task", "story"]));
}

#[test]
fn work_views_compound_filter_unions_options_and_intersects_fields() {
    let workflow = workflow();
    let mut task = task();
    let filter = WorkViewFilter {
        status_keys: vec![
            "missing".into(),
            workflow.status_definition(task.status).unwrap().key.clone(),
        ],
        priority_min: Some(10),
        priority_max: Some(20),
        agents: vec![
            ExecutionAgent::Acp { id: "codex".into() },
            ExecutionAgent::Builtin { id: "main".into() },
        ],
        ..Default::default()
    };
    assert!(filter.matches(&task, &workflow, WorkFilterContext::default()));
    task.priority = 21;
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    task.priority = 9;
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    task.priority = 10;
    assert!(filter.matches(&task, &workflow, WorkFilterContext::default()));
    task.agent = Some("other".into());
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    task.acp_agent = Some("codex".into());
    assert!(filter.matches(&task, &workflow, WorkFilterContext::default()));
}

#[test]
fn work_view_status_exclusion_intersects_agent_activity() {
    let workflow = workflow();
    let mut task = task();
    let executing = workflow.statuses.iter().find(|status| status.role == StatusRole::Executing)
        .expect("default workflow has an executing status");
    let idle = workflow.statuses.iter().find(|status| status.role != StatusRole::Executing)
        .expect("default workflow has a non-executing status");
    let mut filter = WorkViewFilter {
        status_keys: vec![idle.key().to_owned()],
        status_excluded: true,
        agent_running: Some(true),
        ..Default::default()
    };
    task.status = executing.status;
    assert!(filter.matches(&task, &workflow, WorkFilterContext::default()));
    task.status = idle.status;
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));

    filter.agent_running = Some(false);
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    filter.remove(&WorkFilterField::Status);
    assert!(filter.matches(&task, &workflow, WorkFilterContext::default()));
}

#[test]
fn work_views_unknown_keys_and_executor_kind_do_not_broaden_results() {
    let mut workflow = workflow();
    let mut task = task();
    let mut filter =
        WorkViewFilter { status_keys: vec!["removed-status".into()], ..Default::default() };
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    filter.status_keys = vec![workflow.status_definition(task.status).unwrap().key.clone()];
    workflow.statuses.retain(|definition| definition.status != task.status);
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    assert_eq!(filter.status_keys.len(), 1);
    filter.status_keys.clear();
    filter.agents = vec![ExecutionAgent::Acp { id: "main".into() }];
    task.assignee = "main".into();
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    task.acp_agent = Some("main".into());
    assert!(filter.matches(&task, &workflow, WorkFilterContext::default()));
    filter.agents = vec![ExecutionAgent::Builtin { id: "main".into() }];
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
    filter.agents = vec![ExecutionAgent::Acp { id: "unknown".into() }];
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
}

#[test]
fn work_views_saved_round_trip_and_invalid_priority_range() {
    let workflow = workflow();
    assert!(serde_json::from_str::<WorkViewFilter>(r#"{"unknown_rule":true}"#).is_err());
    let mut options = WorkDisplayProfiles::default();
    let detailed = options.get_mut(TaskBoardViewMode::Detailed);
    detailed.sort = WorkSort::Priority;
    detailed.show_subtasks = false;
    *options.get_mut(TaskBoardViewMode::Kanban) = WorkDisplay {
        kanban_grouping: KanbanGrouping::Assignee,
        hidden_statuses: vec![desktop_task_model::TaskStatus::Pool],
        show_subtasks: false,
        card_fields: vec![KanbanCardField::Assignee],
        ..Default::default()
    };
    let table = options.get_mut(TaskBoardViewMode::Table);
    table.sort = WorkSort::Property("team".into());
    table.table_grouping = TableGrouping::Property("release".into());
    table.table_hierarchy = false;
    table.table_columns = vec![TableColumn::Number, TableColumn::StartDate, TableColumn::Labels];
    table.table_property_ids = vec!["estimate".into(), "team".into()];
    table.ascending = true;
    let swimlane = options.get_mut(TaskBoardViewMode::Swimlane);
    swimlane.lane_grouping = LaneGrouping::ParentTask;
    swimlane.card_fields = vec![
        KanbanCardField::StartDate,
        KanbanCardField::Project,
        KanbanCardField::PullRequest,
    ];
    swimlane.card_property_ids = vec!["team".into()];
    let view = SavedWorkView {
        id: "view-1".into(),
        name: "重点".into(),
        filter: WorkViewFilter {
            priority_min: Some(30),
            priority_max: Some(10),
            ..Default::default()
        },
        preset: Some(BuiltinWorkView::OpenTasks),
        display: Some(SavedWorkDisplay {
            mode: TaskBoardViewMode::Detailed,
            options,
        }),
    };
    let json = serde_json::to_string(&view).unwrap();
    assert_eq!(serde_json::from_str::<SavedWorkView>(&json).unwrap(), view);
    let display = view.display.as_ref().unwrap();
    assert!(!view.has_changes(&view.filter, display.mode, &display.options));
    assert!(view.has_changes(&view.filter, TaskBoardViewMode::List, &display.options));
    let mut changed = display.options.clone();
    changed.get_mut(TaskBoardViewMode::Table).table_property_ids.swap(0, 1);
    assert!(view.has_changes(&view.filter, display.mode, &changed));
    let mut changed = display.options.clone();
    changed.get_mut(TaskBoardViewMode::Swimlane).card_property_ids.clear();
    assert!(view.has_changes(&view.filter, display.mode, &changed));
    let legacy = serde_json::from_value::<SavedWorkView>(serde_json::json!({
        "id": &view.id,
        "name": &view.name,
        "filter": &view.filter,
    }))
    .unwrap();
    assert!(legacy.display.is_none());
    assert!(legacy.preset.is_none());
    assert!(legacy.has_changes(&legacy.filter, display.mode, &display.options));
    assert!(!view.matches(&task(), &workflow, &[], WorkFilterContext::default()));
    assert!(serde_json::from_str::<ExecutionAgent>(r#"{"kind":"unknown","id":"main"}"#).is_err());
}

#[test]
fn work_view_display_profiles_migrate_shared_options() {
    let saved: SavedWorkDisplay = serde_json::from_value(serde_json::json!({
        "mode": "table",
        "options": {
            "sort": "updated",
            "ascending": true,
            "table_group_status": true,
            "lane_grouping": "agent",
            "hide_empty_statuses": true,
            "kanban_grouping": "assignee",
            "hidden_statuses": ["Pool"],
            "show_subtasks": false,
            "card_fields": ["due_date"],
        },
    }))
    .unwrap();
    assert_eq!(saved.mode, TaskBoardViewMode::Table);
    for mode in [
        TaskBoardViewMode::Kanban,
        TaskBoardViewMode::List,
        TaskBoardViewMode::Table,
        TaskBoardViewMode::Swimlane,
    ] {
        let profile = saved.options.get(mode);
        assert_eq!(profile.sort, WorkSort::Updated);
        assert!(profile.ascending);
        assert!(profile.hide_empty_statuses);
        assert!(!profile.show_subtasks);
        assert!(profile.card_property_ids.is_empty());
        if mode != TaskBoardViewMode::Kanban {
            assert!(profile.hidden_statuses.is_empty());
        }
    }
    let detailed = saved.options.get(TaskBoardViewMode::Detailed);
    assert_eq!(detailed.sort, WorkSort::Updated);
    assert!(detailed.ascending);
    assert!(!detailed.show_subtasks);
    assert!(!detailed.has_status_columns(TaskBoardViewMode::Detailed));
    let kanban = saved.options.get(TaskBoardViewMode::Kanban);
    assert_eq!(kanban.kanban_grouping, KanbanGrouping::Assignee);
    assert_eq!(kanban.hidden_statuses, [desktop_task_model::TaskStatus::Pool]);
    assert_eq!(kanban.card_fields, [KanbanCardField::DueDate]);
    let list = saved.options.get(TaskBoardViewMode::List);
    assert_eq!(
        list.card_fields,
        [
            KanbanCardField::Priority,
            KanbanCardField::Assignee,
            KanbanCardField::DueDate,
            KanbanCardField::Labels,
        ],
    );
    let table = saved.options.get(TaskBoardViewMode::Table);
    assert_eq!(table.table_grouping, TableGrouping::Status);
    assert!(table.table_hierarchy);
    assert_eq!(table.table_columns, WorkDisplay::default().table_columns);
    assert_eq!(kanban.table_grouping, TableGrouping::None);
    let swimlane = saved.options.get(TaskBoardViewMode::Swimlane);
    assert_eq!(swimlane.lane_grouping, LaneGrouping::Agent);
    assert_eq!(swimlane.card_fields, [KanbanCardField::DueDate]);
}

#[test]
fn work_view_display_profiles_migrate_legacy_grouping_inside_table_profile() {
    for (legacy, grouping) in [(true, TableGrouping::Status), (false, TableGrouping::None)] {
        let saved: SavedWorkDisplay = serde_json::from_value(serde_json::json!({
            "mode": "table",
            "options": {
                "table": { "table_group_status": legacy, "sort": "start_date" },
            },
        }))
        .unwrap();
        let table = saved.options.get(TaskBoardViewMode::Table);
        assert_eq!(table.table_grouping, grouping);
        assert_eq!(table.sort, WorkSort::StartDate);
        assert_eq!(
            table.table_columns,
            [
                TableColumn::Number,
                TableColumn::Status,
                TableColumn::Priority,
                TableColumn::Assignee,
                TableColumn::DueDate,
                TableColumn::Labels,
                TableColumn::Resolution,
                TableColumn::Archive,
                TableColumn::Updated,
            ],
        );
        assert_eq!(
            saved.options.get(TaskBoardViewMode::Kanban),
            &WorkDisplay::default(),
        );

        let json = serde_json::to_value(&saved).unwrap();
        let stored_table = &json["options"]["table"];
        assert_eq!(stored_table["table_grouping"], serde_json::to_value(grouping).unwrap());
        assert!(stored_table.get("table_group_status").is_none());
    }
}

#[test]
fn work_view_display_profiles_keep_layout_changes_independent() {
    let defaults = WorkDisplayProfiles::default();
    let mut profiles = defaults.clone();
    profiles.get_mut(TaskBoardViewMode::List).card_fields = vec![KanbanCardField::DueDate];
    profiles
        .get_mut(TaskBoardViewMode::Kanban)
        .hidden_statuses
        .push(desktop_task_model::TaskStatus::Pool);
    profiles.get_mut(TaskBoardViewMode::Table).sort = WorkSort::Updated;

    assert_eq!(profiles.get(TaskBoardViewMode::List).card_fields, [KanbanCardField::DueDate]);
    assert!(profiles.get(TaskBoardViewMode::List).hidden_statuses.is_empty());
    assert_eq!(profiles.get(TaskBoardViewMode::List).sort, WorkSort::Created);
    assert_eq!(
        profiles.get(TaskBoardViewMode::Kanban).card_fields,
        defaults.get(TaskBoardViewMode::Kanban).card_fields,
    );
    assert_eq!(profiles.get(TaskBoardViewMode::Table).sort, WorkSort::Updated);
    assert_eq!(
        profiles.get(TaskBoardViewMode::Swimlane),
        defaults.get(TaskBoardViewMode::Swimlane),
    );
}

#[test]
fn work_view_display_profiles_keep_gantt_settings_independent_and_read_older_options() {
    let mut saved: SavedWorkDisplay = serde_json::from_value(serde_json::json!({
        "mode": "kanban",
        "options": {
            "kanban": { "hide_empty_statuses": true },
            "list": { "sort": "updated" },
            "table": {},
            "swimlane": {},
        },
    }))
    .unwrap();
    let gantt = saved.options.get_mut(TaskBoardViewMode::Gantt);
    assert_eq!(gantt.gantt_zoom, GanttZoom::Week);
    assert!(!gantt.gantt_show_completed);
    assert_eq!(gantt.sort, WorkSort::Updated);
    assert!(!gantt.ascending);
    assert!(!gantt.has_status_columns(TaskBoardViewMode::Gantt));
    gantt.gantt_zoom = GanttZoom::Day;
    gantt.gantt_show_completed = true;
    saved.mode = TaskBoardViewMode::Gantt;

    let json = serde_json::to_value(&saved).unwrap();
    assert_eq!(serde_json::from_value::<SavedWorkDisplay>(json).unwrap(), saved);
    let kanban = saved.options.get(TaskBoardViewMode::Kanban);
    assert_eq!(kanban.gantt_zoom, GanttZoom::Week);
    assert!(!kanban.gantt_show_completed);
    assert!(kanban.hide_empty_statuses);
    assert_eq!(saved.options.get(TaskBoardViewMode::List).sort, WorkSort::Updated);

    let flat: SavedWorkDisplay = serde_json::from_value(serde_json::json!({
        "mode": "kanban",
        "options": { "sort": "title", "ascending": true },
    }))
    .unwrap();
    assert_eq!(flat.mode, TaskBoardViewMode::Kanban);
    let gantt = flat.options.get(TaskBoardViewMode::Gantt);
    assert_eq!(gantt.gantt_zoom, GanttZoom::Week);
    assert!(!gantt.gantt_show_completed);
    assert_eq!(gantt.sort, WorkSort::Updated);
    assert!(!gantt.ascending);
    let kanban = flat.options.get(TaskBoardViewMode::Kanban);
    assert_eq!(kanban.sort, WorkSort::Title);
    assert!(kanban.ascending);
}

#[test]
fn work_views_match_scoped_filters_and_invert_relation_selection() {
    let workflow = workflow();
    let task = Task { assignee: String::new(), created_by: Some("creator".into()), ..task() };
    let mut filter = WorkViewFilter::default();
    for (field, values) in [
        (WorkScopeField::Assignee, &[""][..]),
        (WorkScopeField::Creator, &["creator"][..]),
        (WorkScopeField::Project, &["project-a"][..]),
        (WorkScopeField::Relation, &["created_by_me", "subscribed"][..]),
    ] {
        filter.scopes.insert(field, WorkScopeSelection {
            values: values.iter().map(|value| (*value).to_owned()).collect(),
            excluded: false,
        });
    }
    let context = WorkFilterContext {
        project_id: Some("project-a"),
        viewer_id: Some("creator"),
        ..Default::default()
    };
    assert!(filter.matches(&task, &workflow, context));
    assert!(!filter.matches(&task, &workflow, WorkFilterContext {
        project_id: Some("project-b"),
        ..context
    }));
    filter.scopes.get_mut(&WorkScopeField::Relation).unwrap().excluded = true;
    assert!(!filter.matches(&task, &workflow, context));
    assert!(filter.matches(&task, &workflow, WorkFilterContext {
        viewer_id: Some("another-user"),
        ..context
    }));
}

#[test]
fn work_views_match_unset_or_selected_property_and_exclude_labels() {
    use vw_api_agent_scheduler::AgentSchedulerTaskPropertyValue::SingleSelect;

    let workflow = workflow();
    let mut task = task();
    let filter = WorkViewFilter {
        properties: [("region".into(), SingleSelect("east".into()))].into(),
        unset_properties: ["region".into()].into(),
        label_ids: vec!["hidden".into()],
        labels_excluded: true,
        ..Default::default()
    };
    let context = WorkFilterContext::default();
    assert!(filter.matches(&task, &workflow, context));
    task.properties.insert("region".into(), SingleSelect("west".into()));
    assert!(!filter.matches(&task, &workflow, context));
    task.properties.insert("region".into(), SingleSelect("east".into()));
    assert!(filter.matches(&task, &workflow, context));
    task.label_ids.push("hidden".into());
    assert!(!filter.matches(&task, &workflow, context));
}

#[test]
fn work_views_combine_saved_advanced_groups_with_simple_filters() {
    let condition = |field, excluded, rule| {
        WorkFilterNode::Condition(WorkFilterCondition { field, excluded, rule })
    };
    let mut group = WorkFilterGroup {
        join: WorkFilterJoin::Any,
        children: vec![
            condition(WorkFilterField::Status, false, WorkViewFilter::default()),
            condition(WorkFilterField::Priority, false, WorkViewFilter {
                priority_min: Some(500),
                ..Default::default()
            }),
            WorkFilterNode::Group(WorkFilterGroup {
                join: WorkFilterJoin::All,
                children: vec![
                    condition(WorkFilterField::Label, false, WorkViewFilter {
                        label_ids: vec!["approved".into()],
                        ..Default::default()
                    }),
                    condition(WorkFilterField::Label, true, WorkViewFilter {
                        label_ids: vec!["blocked".into()],
                        ..Default::default()
                    }),
                ],
            }),
        ],
    };
    assert_eq!(group.condition_count(), 3);
    group.trim_empty();
    let filter = WorkViewFilter { unread_only: true, advanced: Some(group), ..Default::default() };
    let saved = serde_json::to_string(&filter).unwrap();
    assert_eq!(serde_json::from_str::<WorkViewFilter>(&saved).unwrap(), filter);

    let workflow = workflow();
    let unread = WorkFilterContext { unread: true, ..Default::default() };
    let mut task = task();
    assert!(!filter.matches(&task, &workflow, unread));
    task.label_ids.push("approved".into());
    assert!(filter.matches(&task, &workflow, unread));
    task.label_ids.push("blocked".into());
    assert!(!filter.matches(&task, &workflow, unread));
    task.priority = 600;
    assert!(filter.matches(&task, &workflow, unread));
    assert!(!filter.matches(&task, &workflow, WorkFilterContext::default()));
}
