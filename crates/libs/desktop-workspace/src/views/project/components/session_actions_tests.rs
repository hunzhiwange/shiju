use super::super::custom_sections::SIDEBAR_CUSTOM_SECTIONS_PREF_KEY;
use super::*;
use chrono::{TimeZone, Timelike};

#[test]
fn snooze_uses_local_calendar_and_excludes_past_deadlines() {
    let now = Local.with_ymd_and_hms(2026, 12, 28, 18, 0, 0).single().unwrap();
    let presets = Presets::default();
    assert_eq!(Delay::Evening.deadline(now, presets), None);
    assert_eq!(Delay::Minutes(0).deadline(now, presets), None);
    assert_eq!(
        Delay::Minutes(3 * 60).deadline(now, presets),
        Some(now.timestamp_millis() as u64 + 10_800_000)
    );
    let next = Delay::NextWeek.deadline(now, presets).unwrap();
    let day = Local.timestamp_millis_opt(next as i64).single().unwrap();
    assert_eq!(day.date_naive(), NaiveDate::from_ymd_opt(2027, 1, 4).unwrap());
    assert_eq!(day.hour(), 9);
    let next = Delay::Tomorrow.deadline(now, presets).unwrap();
    assert_eq!(Local.timestamp_millis_opt(next as i64).single().unwrap().day(), 29);
}

#[test]
fn snooze_presets_duration_and_invalid_inputs() {
    let mut modal = SnoozeModal::new("id".into(), Presets::default());
    assert_eq!(modal.parsed_presets(), Some(Presets::default()));
    modal.presets[0] = "4".into();
    assert!(modal.parsed_presets().is_none());
    modal.mode = Mode::Duration;
    modal.unit = Unit::Days;
    assert!(matches!(modal.delay(), Some(Delay::Minutes(2880))));
    modal.amount = u32::MAX.to_string();
    assert!(modal.delay().is_none());
    modal.mode = Mode::Date;
    modal.time = "25:00".into();
    assert!(modal.delay().is_none());
}

#[test]
fn snooze_and_settle_keep_the_original_placement_and_roundtrip_preferences() {
    let mut catalog = CustomSectionsCatalog::default();
    let follow =
        FollowUp { placement: Placement::Snoozed(None), changed_ms: 30, auto_settle: false };
    catalog.follow_up.insert("chat".into(), follow);
    catalog.snooze_presets = Some(Presets::default());
    catalog.sections.push(super::super::custom_sections::CustomSection::new("work", "工作"));
    assert!(catalog.assign_session("chat", Some("work")));
    let config = serde_json::json!({ (SIDEBAR_CUSTOM_SECTIONS_PREF_KEY): catalog.to_json() });
    let restored = CustomSectionsCatalog::from_config(&config).unwrap();
    assert_eq!(restored.follow_up["chat"], follow);
    assert_eq!(restored.snooze_presets, catalog.snooze_presets);
    assert_eq!(restored.section_id_for_session("chat"), Some("work"));
    assert_eq!(follow.effective(u64::MAX, 30, SessionRowStatus::Idle), Placement::Snoozed(None));
    assert_eq!(follow.effective(35, 30, SessionRowStatus::NeedsConfirmation), Placement::Active);
    let timed = FollowUp { placement: Placement::Snoozed(Some(50)), ..follow };
    assert_eq!(timed.effective(49, 30, SessionRowStatus::Running), timed.placement);
    assert_eq!(timed.effective(50, 30, SessionRowStatus::Running), Placement::Active);
    let done = FollowUp { placement: Placement::Settled, ..follow };
    assert_eq!(done.effective(50, 30, SessionRowStatus::Idle), Placement::Settled);
    assert_eq!(done.effective(50, 31, SessionRowStatus::Idle), Placement::Active);
}

#[test]
fn auto_settle_is_opt_in_and_skips_busy_or_unread_sessions() {
    let week = 7 * 86_400_000;
    let follow = FollowUp { auto_settle: true, ..Default::default() };
    assert_eq!(FollowUp::default().effective(week, 0, SessionRowStatus::Idle), Placement::Active);
    assert_eq!(follow.effective(week, 0, SessionRowStatus::Idle), Placement::Settled);
    assert_eq!(follow.effective(week, 1, SessionRowStatus::Idle), Placement::Active);
    for status in [
        SessionRowStatus::NeedsConfirmation,
        SessionRowStatus::Queued(2),
        SessionRowStatus::Running,
        SessionRowStatus::Updated,
    ] {
        assert_eq!(follow.effective(week, 0, status), Placement::Active);
    }
}
