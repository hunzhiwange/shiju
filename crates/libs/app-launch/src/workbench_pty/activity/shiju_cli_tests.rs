use std::time::{Duration, Instant};

use super::super::base_tests::Harness;
use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus::*, PtySize, WorkbenchPty},
};

const SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const READY: &str = "› Compose a ShiJu task\r\n  ? shortcuts";
const BUSY: &str =
    "• ⠋ Working (0s • esc to interrupt)\r\n\r\n› Compose a ShiJu task\r\n  esc interrupt";

fn redraw(h: &mut Harness, frame: &str) {
    h.feed_split(format!("\x1b[2J\x1b[H{frame}").as_bytes(), 3);
}

#[test]
fn cli_workbench_activity_shiju_cli_live_turns_and_negatives() {
    let mut h = Harness::new(SIZE);
    let now = Instant::now();
    for panel in [
        "Command\r\n$ echo ok\r\nRun command?\r\n› 1. Allow\r\n  2. Deny\r\n  3. Cancel",
        "Which target?\r\n› 1. Local\r\n  2. Remote\r\ntab to add notes | enter to submit | esc to cancel",
    ] {
        for (frame, expected) in
            [(READY, Idle), (BUSY, Working), (panel, Blocked), (BUSY, Working), (READY, Idle)]
        {
            redraw(&mut h, frame);
            assert_eq!(h.status_at("shiju", now), Some(expected), "{frame}");
        }
    }
    redraw(&mut h, BUSY);
    assert_eq!(h.status_at("shiju", now), Some(Working));
    redraw(
        &mut h,
        &format!(
            "Action Required\r\n• ⠋ Working (3s • esc to interrupt)\r\nInterrupted\r\n{READY}"
        ),
    );
    assert_eq!(h.status_at("shiju", now), Some(Idle));
    for frame in [
        "/ T R A N S C R I P T /\r\n› Compose a ShiJu task\r\n? shortcuts",
        "› Compose a ShiJu task\r\nreverse-i-search: esc to interrupt",
        "Select model\r\n› 1. Local\r\nesc to go back",
        "Action Required\r\nesc to interrupt",
    ] {
        redraw(&mut h, frame);
        assert_eq!(h.status_at("shiju", now), None, "{frame}");
    }
}

#[test]
fn cli_workbench_activity_shiju_cli_panels_and_wrapping() {
    let mut h = Harness::new(SIZE);
    let now = Instant::now();
    for panel in [
        "Do you trust the contents of this directory?\r\n› 1. Yes, continue\r\n2. No, quit\r\nPress enter to continue",
        "Finish signing in via your browser\r\nPress esc to cancel",
        "Question 1/2\r\nenter to submit answer | ←/→ to navigate questions | esc to interrupt",
        "Additional permissions\r\nPermission: files\r\n1. Allow once\r\n› 2. Deny\r\n3. Cancel",
        "1 unanswered question(s)\r\nEnter to proceed | Esc to go back",
        "Would you like to run the following command?\r\n› 1. Yes, proceed (y)\r\nPress enter to confirm or esc to cancel",
    ] {
        redraw(&mut h, panel);
        assert_eq!(h.status_at("shiju", now), Some(Blocked), "{panel}");
    }
    h.resize(PtySize { rows: 24, cols: 24 });
    for line in [
        "• ⠋ Working (12s • esc to interrupt)",
        "Messages to be submitted after next tool call (press esc to interrupt and send immediately)\r\n↳ next",
    ] {
        redraw(&mut h, &format!("{line}\r\n{READY}"));
        assert_eq!(h.status_at("shiju", now), Some(Working));
    }
    redraw(&mut h, "› draft\r\nEnter send");
    assert_eq!(h.status_at("shiju", now), Some(Idle));
}

#[test]
fn cli_workbench_activity_shiju_cli_protocol_isolation() {
    let mut h = Harness::new(SIZE);
    let now = Instant::now();
    h.feed_split(
        b"\x1b]7501;app=codex:state=idle\x07\x1b]7501;app=shiju:id=child:state=blocked\x07",
        1,
    );
    assert_eq!(h.status_at("shiju", now), None);
    h.feed_split(b"\x1b]2;[ ! ] Action Required | project\x1b\\", 2);
    assert_eq!(h.status_at("shiju", now), Some(Blocked));
    h.feed_split(b"\x1b]0;project | Working\x07", 1);
    assert_eq!(h.status_at("shiju", now), Some(Working));
    for (state, status) in [("blocked", Blocked), ("working", Working), ("idle", Idle)] {
        h.feed_split(format!("\x1b]7501;state={state}:app=shiju\x07").as_bytes(), 2);
        assert_eq!(h.status_at("shiju", now), Some(status));
    }
    assert!(!h.tracker.has_screen_parser());
    assert_eq!(h.status_at("shell", now), None);
    assert_eq!(h.status_at("codex", now), Some(Idle));
    redraw(&mut h, BUSY);
    assert_eq!(h.status_at("shiju", now), Some(Idle));
}

#[test]
fn cli_workbench_activity_shiju_cli_pty() {
    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let cmd = host::command(
        LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: cwd.clone(),
            args: vec!["-c".into(), "printf '› Compose a ShiJu task\\n  ? shortcuts'".into()],
            skip_permissions: false,
        },
        &cwd,
        &[],
    )
    .unwrap();
    let pty = WorkbenchPty::spawn(cmd, root.path(), SIZE).unwrap();
    let mut attachment = pty.attach(0).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"shortcuts") {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero());
        bytes.extend(pty.read(&mut attachment, remaining).unwrap().bytes);
    }
    assert_eq!(pty.program_status("shiju"), Some(Idle));
    assert_eq!(pty.program_status("codex"), None);
    assert_eq!(pty.program_status("shell"), None);
}
