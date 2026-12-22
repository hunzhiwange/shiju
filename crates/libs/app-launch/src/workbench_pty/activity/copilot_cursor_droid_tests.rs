use std::time::{Duration, Instant};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus, PtyAttachment, PtySize, WorkbenchPty},
};

use super::super::base_tests::Harness;

const DEFAULT_SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const NARROW_SIZE: PtySize = PtySize { rows: 20, cols: 24 };

struct LivePtyHarness {
    _root: tempfile::TempDir,
    pty: WorkbenchPty,
    attachment: PtyAttachment,
}

impl LivePtyHarness {
    fn spawn(size: PtySize) -> Self {
        let root = tempfile::tempdir().unwrap();
        let cwd = root.path().canonicalize().unwrap();
        let cmd = host::command(
            LaunchMaterial {
                program: "/bin/sh".into(),
                cwd: cwd.clone(),
                args: vec![
                    "-c".into(),
                    "stty raw -echo && printf '\\033[2JREADY' && exec cat".into(),
                ],
                skip_permissions: false,
            },
            &cwd,
            &[],
        )
        .unwrap();
        let pty = WorkbenchPty::spawn(cmd, &cwd, size).unwrap();
        let mut attachment = pty.attach(0).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut boot = Vec::new();
        while !boot.ends_with(b"\x1b[2JREADY") {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero(), "timed out waiting for raw cat PTY bootstrap");
            let out = pty.read(&mut attachment, rem).unwrap();
            boot.extend(out.bytes);
        }
        Self { _root: root, pty, attachment }
    }

    fn send(&mut self, frame: &str) {
        let bytes = frame.as_bytes();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut echoed = 0usize;
        for chunk in bytes.chunks(256) {
            let mut written = 0usize;
            while written < chunk.len() {
                written += self.pty.write(&self.attachment, &chunk[written..]).unwrap();
            }
            while echoed < chunk.len() {
                let rem = deadline.saturating_duration_since(Instant::now());
                assert!(!rem.is_zero(), "timed out waiting for PTY frame echo");
                let out = self.pty.read(&mut self.attachment, rem).unwrap();
                echoed += out.bytes.len();
            }
            echoed -= chunk.len();
        }
    }
}

const APPS: [&str; 3] = ["copilot", "cursor", "droid"];
const TURNS: [[&str; 3]; 3] = [
    [
        "/ commands · ? help",
        "esc interrupt · ctrl+q enqueue",
        "1. Yes\r\n2. No, and tell Copilot what to do differently\r\nenter to select · esc to cancel",
    ],
    [
        "Plan, search, build anything",
        "Add a follow-up    ctrl+c to stop",
        "Read this file?\r\nAllow once (y)\r\nSkip (esc or n)",
    ],
    [
        "Try \"Write unit tests for this file\"",
        "⠋ Thinking... (Press ESC to stop)",
        "Trust this folder?\r\n1. Trust this folder\r\n2. Exit without trusting\r\nEnter to confirm · Esc to exit",
    ],
];

#[test]
fn cli_workbench_activity_copilot_cursor_and_droid_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};
    for size in [DEFAULT_SIZE, NARROW_SIZE] {
        let mut live = LivePtyHarness::spawn(size);
        for (app, [idle, busy, wait]) in APPS.into_iter().zip(TURNS) {
            for (frame, expected) in
                [(idle, Idle), (busy, Working), (wait, Blocked), (busy, Working), (idle, Idle)]
            {
                live.send(&format!("\x1b[2J\x1b[H{frame}"));
                assert_eq!(live.pty.program_status(app), Some(expected), "{app} {frame}");
                assert_eq!(live.pty.program_status("shell"), None);
            }
        }
    }
}

#[test]
fn cli_workbench_activity_copilot_cursor_and_droid_isolation() {
    for (owner, frames) in APPS.into_iter().zip(TURNS) {
        for frame in frames {
            let mut h = Harness::new(DEFAULT_SIZE);
            h.feed(frame.as_bytes());
            for app in APPS {
                if app != owner {
                    assert_eq!(h.status_at(app, Instant::now()), None, "{app} {frame}");
                }
            }
            h.feed(b"\r\nMore documentation follows.");
            assert_eq!(h.status_at(owner, Instant::now()), None, "{owner} {frame}");
        }
    }
}

#[test]
fn cli_workbench_activity_copilot_cursor_and_droid_metadata_only() {
    use ProgramStatus::{Blocked, Idle, Working};
    for (app, seq, status) in [
        ("copilot", "7501;state=working:app=copilot", Working),
        ("copilot", "7501;state=blocked:app=copilot:kind=permission", Blocked),
        ("cursor", "7501;state=idle:app=cursor-agent", Idle),
        ("cursor", "7501;state=working:app=cursor", Working),
        ("droid", "7501;state=blocked:kind=question:app=droid", Blocked),
        ("droid", "7501;state=done:app=droid", Idle),
        ("droid", "9;4;3;", Working),
        ("copilot", "9;4;3;0", Working),
    ] {
        let mut h = Harness::new(DEFAULT_SIZE);
        h.feed_split(format!("\x1b]0;project\x07\x1b]{seq}\x1b\\").as_bytes(), 1);
        for id in APPS {
            assert_eq!(
                h.status_at(id, Instant::now()),
                (id == app).then_some(status),
                "{id} {seq}"
            );
        }
        assert!(!h.tracker.has_screen_parser());
    }
}

#[test]
fn cli_workbench_activity_copilot_cursor_and_droid_ambiguous_bottom_rows() {
    for frame in [
        "Example: / commands · ? help",
        "Try \"a different command\"",
        "Example: Thinking... (Press ESC to stop)",
        "Read this file?",
        "enter to select · esc to cancel",
        "Enter to confirm · Esc to exit",
        "Plan (shift+tab to cycle)",
    ] {
        let mut h = Harness::new(DEFAULT_SIZE);
        h.feed(frame.as_bytes());
        for app in APPS {
            assert_eq!(h.status_at(app, Instant::now()), None, "{app} {frame}");
        }
    }
}
