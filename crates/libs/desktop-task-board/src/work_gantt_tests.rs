use super::{date_for_day, day_number, task_span, task_visible, timeline};
use crate::work_views::GanttZoom;
use chrono::NaiveDate;
use desktop_task_model::{StatusRole, Task, TaskStatus, TaskWorkflow, default_task_workflow};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid sample date")
}

fn dated(start: Option<&str>, due: Option<&str>) -> Task {
    Task {
        start_date: start.map(str::to_owned),
        due_date: due.map(str::to_owned),
        ..Default::default()
    }
}

#[test]
fn task_spans_reject_malformed_dates_and_distinguish_markers_from_same_day_bars() {
    for invalid in ["2026-2-02", "0000-02-02", "2026-02-30", "2026-02-02T00:00:00Z", "2026-02-02 "]
    {
        assert!(task_span(&dated(Some(invalid), None)).is_none(), "{invalid}");
    }
    let marker = task_span(&dated(None, Some("2024-02-29"))).unwrap();
    assert_eq!(marker.due_date, Some(date(2024, 2, 29)));
    assert_eq!(marker.first_day, marker.last_day);
    assert!(marker.milestone);
    let same_day = task_span(&dated(Some("2024-02-29"), Some("2024-02-29"))).unwrap();
    assert_eq!(same_day.first_day, same_day.last_day);
    assert!(!same_day.milestone);
    let inverted = task_span(&dated(Some("2024-03-02"), Some("2024-02-29"))).unwrap();
    assert!(inverted.inverted);
    assert_eq!(date_for_day(inverted.first_day), Some(date(2024, 2, 29)));
    assert_eq!(date_for_day(inverted.last_day), Some(date(2024, 3, 2)));
}

#[test]
fn completed_toggle_uses_custom_workflow_roles_and_ignores_undated_deleted_tasks() {
    let mut workflow: TaskWorkflow = default_task_workflow().into();
    for (status, role) in [
        (TaskStatus::Custom("delivered"), StatusRole::Done),
        (TaskStatus::Custom("discarded"), StatusRole::Archived),
    ] {
        let mut definition = workflow.statuses[0].clone();
        definition.status = status;
        definition.key = status.to_string_key().to_owned();
        definition.role = role;
        workflow.statuses.push(definition);
        let task = Task { status, ..dated(Some("2026-12-03"), None) };
        assert!(!task_visible(&task, &workflow, false));
        assert!(task_visible(&task, &workflow, true));
        assert!(!task_visible(&Task { deleted: true, ..task }, &workflow, true));
    }
    assert!(!task_visible(&dated(None, None), &workflow, true));
    assert!(task_visible(&dated(None, Some("2026-12-03")), &workflow, false));
}

#[test]
fn timeline_clips_visible_days_and_keeps_the_last_supported_day_drawable() {
    let today = date(2026, 12, 3);
    let empty = timeline(today, GanttZoom::Day, []);
    let day = day_number(today);
    assert_eq!((empty.first_day, empty.end_day, empty.day_width), (day - 25, day + 26, 36.0));
    assert_eq!(empty.visible_days(-10.0, 45.0), empty.first_day..empty.first_day + 1);
    assert_eq!(empty.visible_days(36.0, 36.0), empty.first_day + 1..empty.first_day + 2);
    assert_eq!(empty.visible_days(empty.width(), 1.0), empty.end_day..empty.end_day);
    assert_eq!(empty.centered_x(day, 180.0), empty.x_for_day(day) + 18.0 - 90.0);
    let early = task_span(&dated(Some("0001-01-01"), None)).unwrap();
    let late = task_span(&dated(None, Some("9999-12-31"))).unwrap();
    let whole = timeline(today, GanttZoom::Month, [early, late]);
    assert_eq!(whole.first_day, early.first_day);
    assert_eq!(whole.end_day, late.last_day + 1);
    assert_eq!(whole.clip_span(late), Some(late.last_day..whole.end_day));
    assert!(empty.clip_span(late).is_none());
    assert!(whole.width().is_finite());
}
