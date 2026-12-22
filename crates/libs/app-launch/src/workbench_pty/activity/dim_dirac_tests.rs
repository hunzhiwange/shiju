use std::time::{Duration, Instant};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus, PtyAttachment, PtySize, WorkbenchPty},
};

use super::super::base_tests::Harness;

const DEFAULT_SIZE: PtySize = PtySize { rows: 24, cols: 80 };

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

const DIM: &str = "╭──────────────────╮\r\n│ › Ask anything...│\r\n╰──────────────────╯\r\n";
const INPUT: &str = "╭──────────────────╮\r\n│                  │\r\n╰──────────────────╯";
const CLEAR: &str = "\x1b[2J\x1b[H";

fn dirac(activity: &str, status: &str) -> String {
    format!(
        "{activity}\r\n{INPUT}\r\nAct · Ctrl+↑↓ prompts\r\np: m  {status}\r\nrepo\r\nAuto-approve all disabled"
    )
}

#[test]
fn cli_workbench_activity_dimcode_and_dirac_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};

    for app in ["dimcode", "dirac"] {
        let mut pty = LivePtyHarness::spawn(DEFAULT_SIZE);
        for turn in 0..2 {
            if turn == 1 {
                pty.resize(PtySize { rows: 24, cols: 26 });
            }
            let frames = if app == "dimcode" {
                ["esc interrupt", "answer required", "esc interrupt", ""]
                    .map(|hint| format!("{DIM}⏵⏵ default  {hint}"))
            } else {
                [
                    dirac("⠋ Acting... (1s · esc to interrupt)", ""),
                    dirac(
                        "│ Permission required │\r\n│ y approve  n deny │\r\n╰──────────────────╯",
                        "Needs input",
                    ),
                    dirac("⠙ Planning... (2s · esc to interrupt)", "/ Reasoning"),
                    dirac("Earlier: Needs input", "Done"),
                ]
            };
            for (frame, expected) in frames.into_iter().zip([Working, Blocked, Working, Idle]) {
                pty.send(&format!("{CLEAR}{frame}"));
                assert_eq!(pty.status(app), Some(expected), "{app} turn {turn}");
                assert_eq!(pty.status("dim"), None);
                assert_eq!(pty.status("shell"), None);
            }
        }
    }
}

#[test]
fn cli_workbench_activity_dimcode_and_dirac_protocol_priority_and_isolation() {
    use ProgramStatus::{Blocked, Idle, Working};
    for (app, wire, other) in [
        ("dimcode", "dim", "dirac"),
        ("dimcode", "dimcode", "dirac"),
        ("dirac", "dirac", "dimcode"),
    ] {
        let mut h = Harness::new(DEFAULT_SIZE);
        for (state, expected) in [
            ("working", Working),
            ("blocked:kind=permission", Blocked),
            ("blocked:kind=question", Blocked),
            ("done", Idle),
        ] {
            h.feed_split(format!("\x1b]7501;state={state}:app={wire}\x1b\\").as_bytes(), 1);
            let now = Instant::now();
            assert_eq!(h.status_at(app, now), Some(expected));
            for key in [other, "dim", "shell"] {
                assert_eq!(h.status_at(key, now), None);
            }
            assert!(!h.tracker.has_screen_parser());
        }
        let conflicting = if app == "dimcode" {
            format!("{DIM}⏵⏵ default  esc interrupt")
        } else {
            dirac("", "| Writing")
        };
        h.feed(conflicting.as_bytes());
        assert_eq!(h.status_at(app, Instant::now()), Some(Idle));
        assert!(!h.tracker.has_screen_parser());
    }
}

#[test]
fn cli_workbench_activity_dimcode_and_dirac_footer_redraw_and_history() {
    use ProgramStatus::{Blocked, Idle, Working};
    for (app, frame, blocked, idle) in [
        (
            "dimcode",
            format!("{DIM}⏵⏵ default  Esc 中断"),
            format!("{DIM}⏵⏵ default  需要授权"),
            format!("{DIM}⏵⏵ default"),
        ),
        (
            "dirac",
            dirac("⠋ Acting... (1m 2s · esc to interrupt)", ""),
            dirac(
                "│ Input required │\r\n│ Type response and press Enter │\r\n╰──────────────────╯",
                "",
            ),
            dirac("", "Ready"),
        ),
    ] {
        let mut h = Harness::new(DEFAULT_SIZE);
        h.feed(b"\x1b]0;Needs input\x07\x1b]2;esc interrupt\x07");
        assert_eq!(h.status_at(app, Instant::now()), None);
        h.feed("Permission required\r\ny approve n deny\r\nReady\r\n› Ask anything...\r\nesc interrupt".as_bytes());
        assert_eq!(h.status_at(app, Instant::now()), None);
        h.feed(format!("{CLEAR}{frame}").as_bytes());
        let now = Instant::now();
        assert_eq!(h.status_at(app, now), Some(Working));
        h.feed(CLEAR.as_bytes());
        assert_eq!(h.status_at(app, now), Some(Working));
        assert_eq!(h.status_at(app, Instant::now() + Duration::from_secs(1)), None);
        h.feed(blocked.as_bytes());
        assert_eq!(h.status_at(app, Instant::now()), Some(Blocked));
        h.feed(format!("{CLEAR}{blocked}\r\n{idle}").as_bytes());
        assert_eq!(h.status_at(app, Instant::now()), Some(Idle));
    }
}
