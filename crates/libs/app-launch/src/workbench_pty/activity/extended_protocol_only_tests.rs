use std::time::{Duration, Instant};

use super::super::{ProgramStatus, PtySize, base_tests::Harness};
use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{REPLAY_CAPACITY, WorkbenchPty},
};

const SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const APPS: [&str; 17] = [
    "aionrs",
    "amp",
    "codebuddy",
    "cortex-code",
    "goose",
    "harn",
    "iflow",
    "junie",
    "kilocode",
    "kiro",
    "poolside",
    "qwen",
    "sigit",
    "snow",
    "stakpak",
    "vibe",
    "vtcode",
];
const ACP: [&str; 3] = ["corust-agent", "deepagents", "glm-agent"];

#[test]
fn cli_workbench_activity_uninstalled_extended_clis_accept_exact_osc7501_without_screen_guessing() {
    use ProgramStatus::{Blocked, Idle, Working};

    let aliases = [("kiro", "kiro-cli"), ("kilocode", "kilo"), ("poolside", "pool")];
    for (app, sender) in APPS.map(|id| (id, id)).into_iter().chain(aliases) {
        let mut h = Harness::new(SIZE);
        let now = Instant::now();
        for (state, expected) in [
            ("working", Some(Working)),
            ("blocked", Some(Blocked)),
            ("idle", Some(Idle)),
            ("working", Some(Working)),
            ("clear", None),
        ] {
            h.feed_split(format!("\x1b]7501;app={sender}:state={state}\x1b\\").as_bytes(), 3);
            assert_eq!(h.status_at(app, now), expected, "{sender} {state}");
            for other in APPS.into_iter().chain(ACP).filter(|id| *id != app) {
                assert_eq!(h.status_at(other, now), None, "{sender} leaked to {other}");
            }
            assert!(!h.tracker.has_screen_parser(), "{sender} {state}");
        }
    }
}

#[test]
fn cli_workbench_activity_uninstalled_extended_ignores_unowned_signals_and_screen_replay() {
    let mut h = Harness::new(SIZE);
    let frame = "\x1b[2J\x1b[HCodex • Working (esc to interrupt)\r\nClaude Gemini Kimi\x1b[0m";
    h.feed(frame.repeat(REPLAY_CAPACITY / frame.len() + 1).as_bytes());
    for app in APPS {
        h.feed(format!("\x1b]7501;app={app}:state=working:id=child\x07").as_bytes());
    }
    for sender in ACP.into_iter().chain(["codex", "amp-extra"]) {
        h.feed(format!("\x1b]7501;app={sender}:state=blocked\x07").as_bytes());
    }
    for signal in [
        "",
        "\x1b]0;⠋ Running Codex\x07",
        "\x1b]2;✳ Claude\x07",
        "\x1b]9;4;1;35\x07",
        "\x1b]9;4;4;80\x07",
    ] {
        h.feed(signal.as_bytes());
        for app in APPS.into_iter().chain(ACP) {
            assert_eq!(h.status_at(app, Instant::now()), None, "{app} {signal:?}");
            assert!(!h.tracker.has_screen_parser(), "{app}");
        }
    }
}

#[test]
fn cli_workbench_activity_uninstalled_extended_pty_routes_root_reports() {
    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let mut script = String::from("printf '");
    for app in APPS {
        script.push_str(&format!("\\033]7501;app={app}:state=working\\007"));
    }
    script.push_str("ready'");
    let cmd = host::command(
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
    let pty = WorkbenchPty::spawn(cmd, root.path(), SIZE).unwrap();
    let mut attachment = pty.attach(0).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut output = Vec::new();
    while !output.ends_with(b"ready") {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for PTY reports");
        output.extend(pty.read(&mut attachment, remaining).unwrap().bytes);
    }
    for app in APPS {
        assert_eq!(pty.program_status(app), Some(ProgramStatus::Working), "{app}");
    }
}
