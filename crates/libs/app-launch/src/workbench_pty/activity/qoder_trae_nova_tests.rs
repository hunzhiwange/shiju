use std::time::{Duration, Instant};

use super::super::{
    ProgramStatus::{Blocked, Idle, Working},
    PtySize,
    base_tests::Harness,
};
use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{PtyAttachment, WorkbenchPty},
};

const SIZE: PtySize = PtySize { rows: 12, cols: 80 };
const TRAE: &str = "Ready to submit your answers?\r\n1. Submit answers\r\n2. Cancel\r\nEnter to select · Tab/Arrow keys to navigate · Esc to cancel";
const NOVA: &str = "Press Enter to finish\r\nEsc cancel & stop • ←/→ steps • ↑/↓ focus";

#[test]
fn cli_workbench_activity_qoder_trae_and_nova_live_turns() {
    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let cmd = host::command(
        LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: cwd.clone(),
            args: vec!["-c".into(), "stty raw -echo && printf READY && exec cat".into()],
            skip_permissions: false,
        },
        &cwd,
        &[],
    )
    .unwrap();
    let pty = WorkbenchPty::spawn(cmd, &cwd, SIZE).unwrap();
    let mut attachment = pty.attach(0).unwrap();
    let receive = |attachment: &mut PtyAttachment, expected: &[u8]| {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut bytes = Vec::new();
        while !bytes.ends_with(expected) {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero());
            bytes.extend(pty.read(attachment, remaining).unwrap().bytes);
        }
    };
    receive(&mut attachment, b"READY");
    for (app, frame, status) in [
        ("qoder", "\x1b]0;✦ demo | Working   \x07", Working),
        ("qoder", "\x1b]2;▲ demo | Action Required\x07", Blocked),
        ("qoder", "\x1b]0;◇ demo | Ready\x07", Idle),
        ("trae", "\x1b]7501;state=working:app=traecli\x07", Working),
        ("trae", TRAE, Blocked),
        ("trae", "\x1b]7501;state=idle:app=traecli\x07", Idle),
        ("nova", "● Running tool... (2 seconds)", Working),
        ("nova", NOVA, Blocked),
        ("nova", "\x1b]7501;state=idle:app=nova\x07", Idle),
    ] {
        let clear = if frame == TRAE { "\x1b]7501;state=clear:app=traecli\x07" } else { "" };
        let frame = format!("{clear}\x1b[2J\x1b[6;1H{frame}");
        let mut pending = frame.as_bytes();
        while !pending.is_empty() {
            let n = pty.write(&attachment, pending).unwrap();
            assert!(n > 0);
            pending = &pending[n..];
        }
        receive(&mut attachment, frame.as_bytes());
        assert_eq!(pty.program_status(app), Some(status), "{app}");
    }
}

#[test]
fn cli_workbench_activity_qoder_trae_and_nova_protocol_isolation() {
    let mut title = Harness::new(SIZE);
    title.feed_split("\x1b]0;✦ demo | Working  \x07".as_bytes(), 1);
    let now = Instant::now();
    assert_eq!(title.status_at("qoder", now), Some(Working));
    assert_eq!(title.status_at("trae", now), None);
    assert_eq!(title.status_at("nova", now), None);
    title.feed(b"\x1b]7501;state=blocked:app=qoder\x07");
    assert_eq!(title.status_at("qoder", now), Some(Blocked));
    assert!(!title.tracker.has_screen_parser());

    for (app, wire) in [("qoder", "qoder"), ("trae", "trae"), ("trae", "traecli"), ("nova", "nova")]
    {
        let mut h = Harness::new(SIZE);
        h.feed_split(b"\x1b]9;4;3\x07\x1b]2;Working\x07\x1b]7501;state=working:app=codex\x1b\\", 1);
        let now = Instant::now();
        assert_eq!(h.status_at(app, now), None);
        for (state, expected) in [
            ("working", Some(Working)),
            ("blocked", Some(Blocked)),
            ("idle", Some(Idle)),
            ("clear", None),
        ] {
            h.feed_split(format!("\x1b]7501;state={state}:app={wire}\x07").as_bytes(), 2);
            assert_eq!(h.status_at(app, now), expected);
        }
        assert!(!h.tracker.has_screen_parser());
    }
}

#[test]
fn cli_workbench_activity_qoder_trae_and_nova_wrapping_and_history() {
    let paused = format!("{NOVA}\r\n⏱ Auto-select paused · waiting for your answer");
    for (app, frame, expected) in [
        ("nova", paused.as_str(), Blocked),
        ("qoder", "⠋ Thinking... (esc to cancel, 3s)", Working),
        ("qoder", "Ready to submit your answers?\r\n❯ Submit answers\r\n  Cancel", Blocked),
        ("trae", TRAE, Blocked),
        ("nova", NOVA, Blocked),
        ("nova", "○ Thinking... (1m 2s)", Working),
    ] {
        let mut h = Harness::new(PtySize { rows: 10, cols: 24 });
        let now = Instant::now();
        h.feed_split(format!("\x1b[2J\x1b[9;1H{frame}").as_bytes(), 3);
        for id in ["qoder", "trae", "nova"] {
            assert_eq!(h.status_at(id, now), (id == app).then_some(expected), "{id} {frame}");
        }
        h.feed(b"\r\nordinary text");
        assert_eq!(h.status_at(app, now + Duration::from_secs(1)), None);
        h.feed(b"\x1b[2J\x1b[HThinking...\r\nReady to submit your answers?\r\nEsc to cancel");
        assert_eq!(h.status_at(app, now + Duration::from_secs(2)), None);
    }
}
