use super::*;

fn work_log(minutes: u32, expected_revision: Option<u32>, remaining: Adjustment) -> LogChange {
    LogChange {
        id: "work-1".into(),
        expected_revision,
        started_at_ms: TimestampMs(1_700_000_000_000),
        spent_minutes: minutes,
        spent_second_remainder: 0,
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
    configure(&mut tracking, 0, Some(start), Some(end), Some(3600), None).unwrap();
    save_log(&mut tracking, "author", work_log(90, None, Adjustment::Auto), end).unwrap();
    assert_eq!(tracking.remaining_minutes(), Some(0));
    assert!(configure(&mut tracking, 1, None, None, Some(7200), None).is_err());
    assert_eq!(tracking.started_at_ms, Some(start));
    assert_eq!(tracking.work_logs.len(), 1);
}

#[test]
fn second_precision_logs_keep_their_duration_on_retry_and_edit() {
    let now = TimestampMs(1_700_000_000_000);
    let mut tracking: Tracking = serde_json::from_value(serde_json::json!({
        "estimate_minutes": 1,
        "remaining_minutes_override": 1,
    }))
    .unwrap();
    let add = LogChange { spent_second_remainder: 3, ..work_log(0, None, Adjustment::Auto) };
    save_log(&mut tracking, "author", add.clone(), now).unwrap();
    save_log(&mut tracking, "author", add.clone(), now).unwrap();
    assert_eq!(tracking.spent_seconds(), 3);
    assert_eq!(tracking.remaining_seconds(), Some(57));

    let conflicting_retry = LogChange { spent_second_remainder: 4, ..add.clone() };
    assert!(save_log(&mut tracking, "author", conflicting_retry, now).is_err());
    assert_eq!(tracking.spent_seconds(), 3);
    let edit = LogChange { spent_second_remainder: 5, expected_revision: Some(1), ..add };
    save_log(&mut tracking, "author", edit, now).unwrap();
    assert_eq!(tracking.spent_seconds(), 5);
    assert_eq!(tracking.remaining_seconds(), Some(55));
}

#[test]
fn reducing_unset_remaining_work_saves_the_log_and_sets_zero() {
    let now = TimestampMs(1_700_000_000_000);
    let mut tracking = Tracking::default();
    let log = work_log(30, None, Adjustment::Reduce { minutes: 60, second_remainder: 0 });
    save_log(&mut tracking, "author", log, now).unwrap();
    assert_eq!(tracking.spent_seconds(), 1800);
    assert_eq!(tracking.remaining_override_seconds(), Some(0));
}

#[test]
fn second_remainders_are_validated_before_mutation() {
    let now = TimestampMs(1_700_000_000_000);
    let mut tracking = Tracking::default();
    let invalid = LogChange { spent_second_remainder: 60, ..work_log(0, None, Adjustment::Auto) };
    assert!(save_log(&mut tracking, "author", invalid, now).is_err());
    let invalid_adjustment =
        work_log(1, None, Adjustment::Set { minutes: 0, second_remainder: 60 });
    assert!(save_log(&mut tracking, "author", invalid_adjustment, now).is_err());
    assert!(optional_seconds(None, 3).is_err());
    assert!(tracking.is_empty());
}
