use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use super::{ActivityTracker, ProgramStatus::*, PtySize, base_tests::Harness};

const SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const WORK: &[u8] = b"\x1b[2J\x1b[24;1Hesc to interrupt";
const CLEAR: &[u8] = b"\x1b[2J\x1b[24;1H";

#[test]
fn cli_workbench_activity_redraw_converges_without_polling() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut tracker = ActivityTracker::default();
    let mut replay = VecDeque::new();
    let mut feed = |tracker: &mut ActivityTracker, bytes: &[u8], ms| {
        tracker.observe_at(bytes, SIZE, at(ms));
        replay.extend(bytes);
        tracker.status_at("opencode", SIZE, &replay, replay.len() as u64, at(ms))
    };
    assert_eq!(feed(&mut tracker, WORK, 0), Some(Working));
    // Long gap since the last read, followed by a split redraw.
    assert_eq!(feed(&mut tracker, CLEAR, 5000), Some(Working));
    assert_eq!(feed(&mut tracker, b"esc to ", 5100), Some(Working));
    assert_eq!(feed(&mut tracker, b"interrupt", 5200), Some(Working));
    assert_eq!(feed(&mut tracker, CLEAR, 6000), Some(Working));
    assert_eq!(feed(&mut tracker, CLEAR, 6600), Some(Working));
    let next = replay.len() as u64;
    for _ in 0..16 {
        assert_eq!(tracker.status_at("opencode", SIZE, &replay, next, at(6699)), Some(Working));
    }
    assert_eq!(tracker.status_at("opencode", SIZE, &replay, next, at(6700)), None);

    // A background tab can miss the entire window, including the first blank frame.
    let mut tab = Harness::new(SIZE);
    tab.feed(WORK);
    assert_eq!(tab.status_at("opencode", at(7000)), Some(Working));
    tab.feed(CLEAR);
    tab.resize(PtySize { rows: 30, cols: 90 });
    assert_eq!(tab.status_at("opencode", at(9000)), None);
}

#[test]
fn cli_workbench_activity_redraw_converges_without_polling_on_explicit_signals() {
    let start = Instant::now() + Duration::from_secs(1);
    let at = |ms| start + Duration::from_millis(ms);
    let mut tab = Harness::new(SIZE);
    tab.feed(b"\x1b[?1049h");
    tab.feed(WORK);
    assert_eq!(tab.status_at("opencode", start), Some(Working));
    tab.feed(CLEAR);
    tab.resize(PtySize { rows: 24, cols: 90 });
    assert_eq!(tab.status_at("opencode", at(50)), Some(Working));
    assert_eq!(Harness::new(SIZE).status_at("opencode", at(50)), None);
    tab.feed(b"esc to ");
    assert_eq!(tab.status_at("opencode", at(100)), Some(Working));
    tab.feed(b"interrupt");
    assert_eq!(tab.status_at("opencode", at(200)), Some(Working));
    tab.feed(CLEAR);
    tab.feed("△ Permission required".as_bytes());
    assert_eq!(tab.status_at("opencode", at(210)), Some(Blocked));
    tab.feed(WORK);
    assert_eq!(tab.status_at("opencode", at(220)), Some(Working));
    tab.feed(CLEAR);
    tab.feed(b"\x1b[20;1H");
    assert_eq!(tab.status_at("opencode", at(519)), Some(Working));
    tab.feed("┃ Build  Model\r\n┃\r\n╹▀▀▀▀▀▀\r\n~/p  shift+tab agents  ctrl+p commands".as_bytes());
    assert_eq!(tab.status_at("opencode", at(520)), Some(Idle));
    tab.feed(WORK);
    assert_eq!(tab.status_at("opencode", at(530)), Some(Working));
    tab.feed(b"\x1b]7501;state=done:app=opencode\x07");
    assert_eq!(tab.status_at("opencode", at(531)), Some(Idle));
}

#[test]
fn cli_workbench_activity_redraw_converges_without_polling_after_reattach() {
    use crate::{host, request::LaunchMaterial, workbench_pty::WorkbenchPty};

    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let script = r"printf '\033[2J\033[24;1Hesc to interrupt'; read -r line";
    let command = host::command(
        LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: cwd.clone(),
            args: vec!["-c".into(), script.into()],
            skip_permissions: false,
        },
        &cwd,
        &[],
    )
    .unwrap();
    let pty = WorkbenchPty::spawn(command, root.path(), SIZE).unwrap();
    let mut reader = pty.attach(0).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"interrupt") {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero());
        bytes.extend(pty.read(&mut reader, remaining).unwrap().bytes);
    }
    assert_eq!(pty.program_status("opencode"), Some(Working));
    drop(reader);
    let reattached = pty.attach(0).unwrap();
    assert_eq!(pty.program_status("opencode"), Some(Working));
    assert_eq!(reattached.cursor(), 0);
    pty.write(&reattached, b"\n").unwrap();
}
