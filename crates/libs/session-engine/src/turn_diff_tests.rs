use super::turn_diff::TurnDiffTracker;
use tool_types::{CommittedFileChange, CommittedFileDelta, FileState};
use vw_api_session::{SessionChangeCounts, SessionChangeCoverage, SessionChangeStatus};

fn state(text: Option<&str>) -> FileState {
    text.map_or(FileState::Missing, |s| FileState::Text(s.into()))
}

fn edit(
    sequence: u64,
    path: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> CommittedFileDelta {
    CommittedFileDelta {
        root: "/work".into(),
        sequence,
        call_id: sequence.to_string(),
        change: Some(CommittedFileChange {
            old_path: path.into(),
            new_path: path.into(),
            before: state(before),
            after: state(after),
            overwritten: None,
        }),
    }
}

fn moved(
    sequence: u64,
    from: &str,
    to: &str,
    before: &str,
    overwritten: Option<&str>,
    after: &str,
) -> CommittedFileDelta {
    let mut delta = edit(sequence, from, Some(before), Some(after));
    let change = delta.change.as_mut().unwrap();
    change.new_path = to.into();
    change.overwritten = Some(state(overwritten));
    delta
}

fn counts(additions: u64, deletions: u64) -> Option<SessionChangeCounts> {
    Some(SessionChangeCounts { additions, deletions })
}

#[test]
fn turn_net_delta_add_edit_and_restore_across_turns() {
    let mut tracker = TurnDiffTracker::default();
    let full = "x\n".repeat(100);
    let short = "x\n".repeat(20);
    tracker.track_batch(
        "",
        [edit(2, "a", Some(&full), Some(&short)), edit(1, "a", None, Some(&full))],
    );
    let first = tracker.files();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].file.status, SessionChangeStatus::Added);
    assert_eq!(first[0].file.counts, counts(20, 0));
    tracker.track_batch("", [edit(3, "a", Some(&short), None)]);
    assert!(tracker.files().is_empty());
    assert_eq!(tracker.coverage(), SessionChangeCoverage::Complete);
    assert_eq!(first[0].file.counts, counts(20, 0));
}

#[test]
fn turn_net_delta_delete_recreate_and_overwrite() {
    let mut tracker = TurnDiffTracker::default();
    tracker.track_batch(
        "",
        [
            edit(1, "a", Some("old\n"), None),
            edit(2, "a", None, Some("new\n")),
            edit(3, "b", Some("old\n"), Some("new\n")),
        ],
    );
    let files = tracker.files();
    assert_eq!(files.len(), 2);
    for detail in files {
        assert_eq!(detail.file.status, SessionChangeStatus::Modified);
        assert_eq!(detail.file.counts, counts(1, 1));
        assert!(detail.unified_diff.unwrap().contains("-old\n+new\n"));
    }
}

#[test]
fn turn_net_delta_move_chain_preserves_origin_and_empty_rename_diff() {
    let mut tracker = TurnDiffTracker::default();
    tracker.track_batch("", [moved(1, "a", "b", "one", None, "one")]);
    let files = tracker.files();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file.status, SessionChangeStatus::Renamed);
    assert_eq!(files[0].unified_diff.as_deref(), Some(""));
    assert_eq!(files[0].file.counts, counts(0, 0));
    tracker.track_batch("", [moved(2, "b", "c", "one", None, "two")]);
    let files = tracker.files();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file.old_path.as_deref(), Some("a"));
    assert_eq!(files[0].file.path, "c");
    assert_eq!(files[0].file.counts, counts(1, 1));
    tracker.track_batch("", [moved(3, "c", "a", "two", None, "one")]);
    assert!(tracker.files().is_empty());
}

#[test]
fn turn_net_delta_move_over_existing_destination() {
    for (old, deleted) in [("same", false), ("other", false), ("other", true)] {
        let mut tracker = TurnDiffTracker::default();
        if deleted {
            tracker.track_batch("", [edit(1, "b", Some(old), None)]);
        }
        tracker.track_batch("", [moved(2, "a", "b", "same", (!deleted).then_some(old), "same")]);
        let files = tracker.files();
        assert_eq!(files[0].file.path, "a");
        assert_eq!(files[0].file.status, SessionChangeStatus::Deleted);
        assert_eq!(files[0].file.counts, counts(0, 1));
        if old == "same" {
            assert_eq!(files.len(), 1);
        } else {
            assert_eq!(files.len(), 2);
            assert_eq!(files[1].file.status, SessionChangeStatus::Modified);
            assert_eq!(files[1].file.counts, counts(1, 1));
        }
    }
}

#[test]
fn turn_net_delta_isolates_environments_and_empty_files() {
    let mut tracker = TurnDiffTracker::default();
    tracker.track_batch("local", [edit(1, "a", None, Some(""))]);
    tracker.track_batch("remote", [edit(2, "a", Some(""), None)]);
    let files = tracker.files();
    assert_eq!(files.len(), 2);
    assert_ne!(files[0].file.file_id, files[1].file.file_id);
    assert_eq!(files[0].file.status, SessionChangeStatus::Added);
    assert_eq!(files[1].file.status, SessionChangeStatus::Deleted);
    assert!(files.iter().all(|d| d.file.counts == counts(0, 0)));
}

#[test]
fn turn_net_delta_conflict_preserves_reliable_prefix_and_other_files() {
    let mut tracker = TurnDiffTracker::default();
    tracker.track_batch(
        "",
        [
            edit(1, "a", None, Some("mine")),
            edit(2, "a", Some("external"), Some("edited")),
            edit(3, "b", None, Some("ok")),
        ],
    );
    assert_eq!(tracker.coverage(), SessionChangeCoverage::Partial);
    let files = tracker.files();
    assert_eq!(files.len(), 2);
    let diff = files[0].unified_diff.as_ref().unwrap();
    assert!(diff.contains("+mine"));
    assert!(!diff.contains("external") && !diff.contains("edited"));
    tracker.invalidate();
    tracker.track_batch("", [edit(4, "c", None, Some("later"))]);
    assert!(tracker.files().is_empty());
    assert_eq!(tracker.coverage(), SessionChangeCoverage::Unavailable);
}

#[test]
fn turn_net_delta_only_renders_changed_files() {
    let mut tracker = TurnDiffTracker::default();
    tracker.track_batch("", [edit(1, "a", None, Some("a")), edit(2, "b", None, Some("b"))]);
    tracker.files();
    tracker.track_batch("", [edit(3, "a", Some("a"), Some("c"))]);
    tracker.files();
    assert_eq!(tracker.render_count, 3);
}

#[test]
fn turn_net_delta_large_rewrite_keeps_exact_lines() {
    let mut tracker = TurnDiffTracker::default();
    let old = "old\n".repeat(48000);
    let new = "new\n".repeat(48000);
    tracker.track_batch("", [edit(1, "a", Some(&old), Some(&new))]);
    let files = tracker.files();
    assert_eq!(files[0].file.counts, counts(48000, 48000));
    let diff = files[0].unified_diff.as_ref().unwrap();
    assert_eq!(diff.matches("-old\n").count(), 48000);
    assert_eq!(diff.matches("+new\n").count(), 48000);
}

#[test]
fn turn_net_delta_recreated_source_does_not_steal_original_move() {
    let mut tracker = TurnDiffTracker::default();
    tracker.track_batch("", [moved(1, "a", "b", "original", None, "original")]);
    assert_eq!(tracker.files()[0].file.status, SessionChangeStatus::Renamed);
    tracker.track_batch("", [edit(2, "a", None, Some("new"))]);
    assert_eq!(tracker.files()[1].file.status, SessionChangeStatus::Added);
    tracker.track_batch("", [moved(3, "a", "c", "new", None, "new")]);
    let files = tracker.files();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].file.path, "b");
    assert_eq!(files[0].file.counts, counts(0, 0));
    assert_eq!(files[1].file.path, "c");
    assert_eq!(files[1].file.status, SessionChangeStatus::Added);
}

#[test]
fn turn_net_delta_missing_evidence_and_move_conflict_are_partial() {
    let mut tracker = TurnDiffTracker::default();
    let mut rejected = edit(1, "ignored", None, None);
    rejected.change = None;
    tracker.track_batch("", [rejected]);
    assert_eq!(tracker.coverage(), SessionChangeCoverage::Partial);
    tracker.track_batch(
        "",
        [edit(2, "b", None, Some("known")), moved(3, "a", "b", "old", Some("external"), "new")],
    );
    let files = tracker.files();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file.path, "b");
    assert!(files[0].unified_diff.as_ref().unwrap().contains("+known"));
}
