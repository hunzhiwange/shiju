use super::*;

#[test]
fn bare_numbers_are_hours_and_support_up_to_three_decimal_places() {
    for (input, seconds) in [
        ("8", 28_800),
        ("8.5", 30_600),
        ("0.001", 3),
        (" .125 ", 450),
        ("1d 2h 30m", 37_800),
        ("1h30m3s", 5_403),
        ("8.5h", 30_600),
        ("0.5s 0.5s", 1),
        ("4294967295m 59s", MAX_TASK_DURATION_SECONDS),
    ] {
        assert_eq!(optional_seconds(input), Ok(Some(seconds)), "{input}");
    }
    for input in ["0.0001", "8.5000h", "8.", ".", "1h 30", "-8", "4294967296m"] {
        assert!(optional_seconds(input).is_err(), "{input}");
    }
    assert_eq!(optional_seconds(" "), Ok(None));
}

#[test]
fn a_three_second_work_log_round_trips_through_the_form() {
    let mut editor = Editor::new_log("work-1".into());
    editor.draft.input(Input::Spent, "0.001".into());
    editor.draft.input(Input::Start, "2026-12-03T08:37:00+08:00".into());
    let Change::SaveWorkLog { log } = editor.draft.change().unwrap() else {
        panic!("expected a work log change");
    };
    assert_eq!((log.spent_minutes, log.spent_second_remainder), (0, 3));
    assert_eq!(duration(3), "3s");
    assert_eq!(optional_seconds(&duration(3)), Ok(Some(3)));
}
