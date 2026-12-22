use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus, PtyAttachment, PtySize, WorkbenchPty},
};

use super::super::ActivityTracker;

const DEFAULT_SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const NARROW_SIZE: PtySize = PtySize { rows: 20, cols: 36 };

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

    fn resize(&mut self, size: PtySize) {
        self.pty.resize(&self.attachment, size).unwrap();
    }

    fn status(&self, app_id: &str) -> Option<ProgramStatus> {
        self.pty.program_status(app_id)
    }
}

#[test]
fn cli_workbench_activity_auggie_autohand_and_mimo_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};
    for (id, idle, working, blocked) in [
        (
            "auggie",
            "› Try 'how do I log an error?' or type / for commands\r\n? to show shortcuts",
            "⠋ Working (2s • esc to interrupt)",
            "● Yes, submit answers\r\n  No, edit answers",
        ),
        (
            "autohand",
            "\x1b]0;✓ Autohand Code\x1b\\",
            "\x1b]7501;state=working:id=autohand-demo:app=autohand\x1b\\\x1b]0;⠙ demo · Autohand\x1b\\",
            "\x1b]0;◐ demo · Autohand\x1b\\",
        ),
        (
            "mimo-code",
            "@ attach file  $ subagent  / commands",
            "🛸              esc interrupt",
            "△ Permission required\r\nAllow once  Allow always  Reject",
        ),
    ] {
        let mut live = LivePtyHarness::spawn(DEFAULT_SIZE);
        if id == "mimo-code" {
            live.send("\x1b[?1049h");
        }
        for size in [DEFAULT_SIZE, NARROW_SIZE] {
            live.resize(size);
            for (frame, status) in [
                (idle, Idle),
                (working, Working),
                (blocked, Blocked),
                (working, Working),
                (idle, Idle),
            ] {
                live.send(&format!("\x1b[2J\x1b[{};1H{frame}", size.rows - 3));
                assert_eq!(live.status(id), Some(status), "{id}: {frame}");
                assert_eq!(live.status("shell"), None);
                assert_eq!(live.status("mcode"), None);
            }
        }
    }
}

#[test]
fn cli_workbench_activity_auggie_autohand_and_mimo_protocol_only() {
    for (app, id) in [
        ("auggie", "auggie"),
        ("autohand", "autohand"),
        ("mimo", "mimo-code"),
        ("mimo-code", "mimo-code"),
        ("mcode", "mcode"),
    ] {
        let mut tracker = ActivityTracker::default();
        let mut replay = VecDeque::new();
        for state in ["working", "idle", "clear"] {
            let frame = format!("\x1b]7501;state={state}:app={app}\x1b\\");
            for byte in frame.as_bytes().chunks(1) {
                tracker.append_output(byte, DEFAULT_SIZE, &mut replay);
            }
            for query in ["auggie", "autohand", "mimo-code", "mcode", "shell"] {
                let expected = match state {
                    "working" if query == id => Some(ProgramStatus::Working),
                    "idle" if query == id => Some(ProgramStatus::Idle),
                    _ => None,
                };
                assert_eq!(
                    tracker.status_at(
                        query,
                        DEFAULT_SIZE,
                        &replay,
                        replay.len() as u64,
                        Instant::now()
                    ),
                    expected,
                    "{app} {query} {state}"
                );
            }
            assert!(!tracker.has_screen_parser());
        }
    }
}

#[test]
fn cli_workbench_activity_auggie_autohand_and_mimo_body_and_footer() {
    let mut live = LivePtyHarness::spawn(DEFAULT_SIZE);
    live.send("\x1b[2J\x1b[H⠋ Working (2s • esc to interrupt)\r\n● Yes, submit answers\r\nNo, edit answers\r\n\x1b[22;1HExample: esc interrupt\r\nPermission required, Allow once, Reject\r\n? to show shortcuts");
    for id in ["auggie", "autohand", "mimo-code"] {
        assert_eq!(live.status(id), None);
    }
    for (text, status) in [
        ("Working... (esc to interrupt · 2s · 12 tokens)", ProgramStatus::Working),
        ("Allow Once\r\nDeny Once\r\nAllow Always\r\nDeny Always", ProgramStatus::Blocked),
        (
            "? shortcuts · / commands · @ mention files · $ skills · : message agents · ! terminal",
            ProgramStatus::Idle,
        ),
    ] {
        live.send(&format!("\x1b[2J\x1b[20;1H{text}"));
        assert_eq!(live.status("autohand"), Some(status));
    }
}
