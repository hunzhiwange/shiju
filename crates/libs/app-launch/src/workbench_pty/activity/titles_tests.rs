// Synthetic VT frames based on claude_codex_tests and herdr manifests 2026.10.11.1.
// No live CLI version is asserted by this replay.
use super::super::{ActivityTracker, ProgramStatus, PtySize};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

fn replay(app: &str, frames: &[(&str, Option<ProgramStatus>)]) {
    let mut tracker = ActivityTracker::default();
    let mut bytes = VecDeque::new();
    let mut size = PtySize { rows: 24, cols: 80 };
    let start = Instant::now();
    for (i, (body, expected)) in frames.iter().enumerate() {
        if i == 4 {
            size = PtySize { rows: 18, cols: 36 };
            tracker.resize(size);
        }
        let frame = format!("\x1b[2J\x1b[H{body}");
        for chunk in frame.as_bytes().chunks(5) {
            tracker.append_output(chunk, size, &mut bytes);
        }
        let now = start + Duration::from_secs(i as u64 + 1);
        let status = tracker.status_at(app, size, &bytes, bytes.len() as u64, now);
        assert_eq!(status, *expected, "{app} frame {i}");
        assert_eq!(tracker.status_at("shell", size, &bytes, bytes.len() as u64, now), None);
    }
}

#[test]
fn cli_workbench_activity_titles_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};
    let prompt = "────────\r\n❯ \r\n────────\r\n? for shortcuts";
    replay(
        "claude",
        &[
            ("✻ Thinking…\r\n────────\r\n❯ \r\n────────", Some(Working)),
            (
                "\x1b]2;◐ demo\x07MCP server \"demo\" requests your input\r\n❯ Accept\r\nDecline\r\nEsc to cancel",
                Some(Blocked),
            ),
            (
                "\x1b]2;demo\x07✢ Waiting for 2 background agents to finish\r\n────────\r\n❯ \r\n────────",
                Some(Working),
            ),
            (prompt, Some(Idle)),
            (
                "\x1b]2;\x07✻ Done · 1 MCP task\r\n  still running\r\n────────\r\n❯ \r\n────────",
                Some(Working),
            ),
            ("Bash command\r\nDo you want to proceed?\r\n❯ 1. Yes\r\n2. No", Some(Blocked)),
            ("Interrupted\r\n────────\r\n❯ Do you want to proceed?\r\n────────", Some(Idle)),
            ("────────\r\n❯ 1. A\r\n2. B\r\nEnter to confirm · Esc to cancel", Some(Blocked)),
            ("Select model\r\nEnter to confirm · Esc to cancel", None),
            ("✻ Thinking…\r\nShowing detailed transcript", None),
            ("› Ask Codex\r\n? for shortcuts", None),
            ("❯ old message", None),
            ("\x1b]2;✳ ready\x07⏵ esc to interrupt", Some(Working)),
            ("\x1b]2;\x07", None),
            ("", None),
        ],
    );
    replay(
        "codex",
        &[
            (
                "Folder access\r\nTrust this folder?\r\nCodex can read, edit, and run files here\r\n› 1. Trust and continue",
                Some(Blocked),
            ),
            ("\x1b]2;demo\x07◦ Working (12s)\r\n› \r\n? for shortcuts", Some(Working)),
            ("\x1b]2;⠋ demo\x07Allow command?\r\n› 1. Yes (y)\r\n2. No", Some(Blocked)),
            ("\x1b]2;\x07Denied\r\n› \r\n? for shortcuts", Some(Idle)),
            ("• Working (2s • esc to\r\n interrupt)\r\n› \r\n? for shortcuts", Some(Working)),
            ("\x1b]2;Action Required\x07", Some(Blocked)),
            ("\x1b]2;\x07Cancelled\r\n› Allow command?\r\n? for shortcuts", Some(Idle)),
            ("› old message", None),
            ("• Docs: \"Do you trust the contents of this directory?\"", None),
            ("• [y/n] Yes (y)", None),
            ("• Working (1s)\r\n↑/↓ to scroll   q to quit", None),
            (prompt, None),
            ("\x1b]2;✳ ready\x07• Working (1s • esc to interrupt)", Some(Working)),
            ("\x1b]2;\x07", None),
            ("", None),
        ],
    );
}
