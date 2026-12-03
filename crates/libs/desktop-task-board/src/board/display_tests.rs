use super::sort_tasks;
use crate::work_views::{WorkDisplay, WorkSort};
use desktop_task_model::{Task, TaskStatus};
use std::collections::{BTreeMap, HashMap};

fn task(id: &str, date: Option<&str>, status: TaskStatus) -> Task {
    Task {
        id: id.to_owned(),
        due_date: date.map(str::to_owned),
        status,
        created_at_ms: 0,
        ..Task::default()
    }
}

#[test]
fn due_date_order_keeps_missing_and_invalid_dates_last_in_both_directions() {
    let tasks = [
        task("unset", None, TaskStatus::Pending),
        task("later", Some("2026-12-08"), TaskStatus::Pending),
        task("invalid", Some("not a date"), TaskStatus::Pending),
        task("earlier", Some("2026-12-03"), TaskStatus::Pending),
    ];
    for (ascending, expected) in [
        (true, ["earlier", "later", "invalid", "unset"]),
        (false, ["later", "earlier", "invalid", "unset"]),
    ] {
        let mut sorted = tasks.iter().collect::<Vec<_>>();
        let options = WorkDisplay { sort: WorkSort::DueDate, ascending, ..WorkDisplay::default() };
        sort_tasks(&mut sorted, &options, &HashMap::new(), &[], &BTreeMap::new());
        assert_eq!(sorted.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(), expected);
    }
}

#[test]
fn status_sort_uses_workflow_order_and_keeps_unlisted_states_last() {
    let custom = TaskStatus::Custom("under_review");
    let status_order = HashMap::from([(custom, 0), (TaskStatus::Pending, 1)]);
    let tasks = [
        task("pending", None, TaskStatus::Pending),
        task("archived", None, TaskStatus::Archived),
        task("review", None, custom),
    ];
    let mut sorted = tasks.iter().collect::<Vec<_>>();
    let options = WorkDisplay { sort: WorkSort::Status, ascending: true, ..WorkDisplay::default() };
    sort_tasks(&mut sorted, &options, &status_order, &[], &BTreeMap::new());
    assert_eq!(
        sorted.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
        ["review", "pending", "archived"]
    );
}

#[test]
fn manual_sort_preserves_saved_card_positions_over_creation_time() {
    let tasks = [
        Task { id: "newer".into(), created_at_ms: 2, order: 1, ..Task::default() },
        Task { id: "older".into(), created_at_ms: 1, order: 0, ..Task::default() },
    ];
    let mut sorted = tasks.iter().collect::<Vec<_>>();
    let options = WorkDisplay { sort: WorkSort::Manual, ..WorkDisplay::default() };
    sort_tasks(&mut sorted, &options, &HashMap::new(), &[], &BTreeMap::new());
    assert_eq!(sorted.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(), ["older", "newer"]);
}

#[test]
fn table_start_date_uses_start_value_and_sorts_missing_last() {
    let mut late = task("late", Some("2026-12-01"), TaskStatus::Pending);
    late.start_date = Some("2026-12-10".into());
    let mut early = task("early", Some("2026-12-20"), TaskStatus::Pending);
    early.start_date = Some("2026-12-04".into());
    let unknown = task("unknown", Some("2026-12-02"), TaskStatus::Pending);
    let mut tasks = vec![&unknown, &early, &late];
    let options = WorkDisplay { sort: WorkSort::StartDate, ascending: false, ..WorkDisplay::default() };

    sort_tasks(&mut tasks, &options, &HashMap::new(), &[], &BTreeMap::new());

    assert_eq!(
        tasks.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
        ["late", "early", "unknown"],
    );
}

#[test]
fn table_custom_number_sort_keeps_large_integers_and_invalid_values_distinct() {
    use super::{Property, PropertyKind, PropertyValue};

    let property = Property {
        id: "score".into(),
        name: "Score".into(),
        kind: PropertyKind::Number,
        icon: Default::default(),
        description: String::new(),
        options: Vec::new(),
        archived: false,
    };
    let make_task = |id, value| {
        let mut task = task(id, None, TaskStatus::Pending);
        task.properties.insert(property.id.clone(), value);
        task
    };
    let tasks = [
        make_task("wrong type", PropertyValue::Text("42".into())),
        make_task("larger", PropertyValue::Number("9007199254740993".into())),
        make_task("negative", PropertyValue::Number("-0.5".into())),
        make_task("smaller", PropertyValue::Number("9007199254740992.0".into())),
    ];
    let mut sorted = tasks.iter().collect::<Vec<_>>();
    let options = WorkDisplay {
        sort: WorkSort::Property(property.id.clone()),
        ascending: true,
        ..WorkDisplay::default()
    };

    sort_tasks(&mut sorted, &options, &HashMap::new(), &[property], &BTreeMap::new());

    assert_eq!(
        sorted.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
        ["negative", "smaller", "larger", "wrong type"],
    );
}

#[test]
fn table_hierarchy_keeps_filtered_parents_and_cycles_from_losing_rows() {
    let tasks = [
        task("child", None, TaskStatus::Pending),
        task("root", None, TaskStatus::Running),
        task("orphan", None, TaskStatus::Pending),
        task("cycle-leaf", None, TaskStatus::Pending),
        task("cycle-a", None, TaskStatus::Running),
        task("cycle-b", None, TaskStatus::Pending),
    ];
    let parents = [
        ("child", "root"),
        ("orphan", "filtered-out"),
        ("cycle-leaf", "cycle-a"),
        ("cycle-a", "cycle-b"),
        ("cycle-b", "cycle-a"),
    ]
    .into_iter()
    .map(|(child, parent)| (child.to_owned(), parent.to_owned()))
    .collect();
    let visible = tasks.iter().collect::<Vec<_>>();

    let rows = super::table::table_entries(&visible, &parents, true);
    let result: Vec<_> = rows
        .iter()
        .map(|row| (row.task.id.as_str(), row.root.id.as_str(), row.depth))
        .collect();

    assert_eq!(
        result,
        [
            ("root", "root", 0),
            ("child", "root", 1),
            ("orphan", "orphan", 0),
            ("cycle-a", "cycle-a", 0),
            ("cycle-leaf", "cycle-a", 1),
            ("cycle-b", "cycle-a", 1),
        ],
    );
}
