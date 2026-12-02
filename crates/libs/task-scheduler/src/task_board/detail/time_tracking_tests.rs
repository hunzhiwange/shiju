use super::*;

fn work_log(minutes: u32, expected_revision: Option<u32>, remaining: Adjustment) -> LogChange {
    LogChange {
        id: "work-1".into(),
        expected_revision,
        started_at_ms: TimestampMs(1_700_000_000_000),
        spent_minutes: minutes,
        description: "Reviewed implementation".into(),
        remaining,
    }
}

#[test]
fn work_log_retries_and_edits_adjust_remaining_once() {
    let now = TimestampMs(1_700_000_000_000);
    let mut tracking = Tracking { estimate_minutes: Some(180), ..Default::default() };
    let add = work_log(120, None, Adjustment::Keep);
    save_log(&mut tracking, "author", add.clone(), now).unwrap();
    save_log(&mut tracking, "author", add, now).unwrap();
    assert_eq!(tracking.spent_minutes(), 120);
    assert_eq!(tracking.remaining_minutes(), Some(180));

    let edit = work_log(150, Some(1), Adjustment::Auto);
    assert!(save_log(&mut tracking, "other", edit.clone(), now).is_err());
    save_log(&mut tracking, "author", edit.clone(), now).unwrap();
    assert!(save_log(&mut tracking, "author", edit, now).is_err());
    assert_eq!(tracking.spent_minutes(), 150);
    assert_eq!(tracking.remaining_minutes(), Some(150));
    assert_eq!(tracking.work_logs[0].edited_at_ms, Some(now));
}

#[test]
fn tracking_validates_date_range_and_keeps_newer_entries() {
    let mut tracking = Tracking::default();
    let start = TimestampMs(1_700_000_000_000);
    let end = TimestampMs(start.0 + 3600);
    assert!(configure(&mut tracking, 0, Some(end), Some(start), None, None).is_err());
    configure(&mut tracking, 0, Some(start), Some(end), Some(60), None).unwrap();
    save_log(&mut tracking, "author", work_log(90, None, Adjustment::Auto), end).unwrap();
    assert_eq!(tracking.remaining_minutes(), Some(0));
    assert!(configure(&mut tracking, 1, None, None, Some(120), None).is_err());
    assert_eq!(tracking.started_at_ms, Some(start));
    assert_eq!(tracking.work_logs.len(), 1);
}
