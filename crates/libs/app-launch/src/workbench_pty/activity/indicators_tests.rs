// Synthetic redraws based on pi_kimi_tests (Pi 1.5.2/1.7.0, Kimi Code 2.7.3)
// and herdr e8d7d970 manifests (agy 1.2.17, Kimi panel version unspecified).
use super::{ActivityTracker, ProgramStatus, PtySize};
use std::{collections::VecDeque, time::Instant};

#[test]
fn cli_workbench_activity_indicators_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};

    for id in ["pi", "kimi", "agy"] {
        let mut tracker = ActivityTracker::default();
        let mut replay = VecDeque::new();
        for cols in [80, 40] {
            let size = PtySize { rows: 24, cols };
            tracker.resize(size);
            let mut frame = |body: &str, expected| {
                let redraw = format!("\x1b[2J\x1b[H{}", body.replace('\n', "\r\n"));
                for part in redraw.as_bytes().chunks(7) {
                    tracker.append_output(part, size, &mut replay);
                }
                let mut read = |key| {
                    tracker.status_at(key, size, &replay, replay.len() as u64, Instant::now())
                };
                assert_eq!(read(id), expected, "{id} {cols}: {body}");
                assert_eq!(read("antigravity"), None);
                for other in ["pi", "kimi", "agy"] {
                    if other != id {
                        assert_eq!(read(other), None, "{id} leaked into {other}: {body}");
                    }
                }
            };
            frame("", None);
            frame("Working... 🌕\n> esc to cancel", None);
            match id {
                "pi" => {
                    let dock = "──────────\n Working...\n──────────\n12%/200k";
                    frame(dock, Some(Idle));
                    frame(&format!("Working...\n{dock}"), Some(Working));
                    frame("", Some(Working));
                    frame("── ⠙ Working ───\n\n──────────", Some(Working));
                    frame("──────────\n↑↓ navigate  enter select\n──────────", Some(Blocked));
                    frame(&format!("Cancelled\n{dock}"), Some(Idle));
                }
                "kimi" => {
                    let dock = "╭────────╮\n│ > 🌑   │\n╰────────╯\ncontext: 8%";
                    frame(&format!("🌕 decoration\n{dock}"), Some(Idle));
                    frame(&format!("🌕\n{dock}"), None);
                    frame(&format!("🌕\n{dock}"), None);
                    frame(&format!("🌖\n{dock}"), Some(Working));
                    frame(&format!("🌒 · Tip: /help\n{dock}"), Some(Working));
                    frame("", Some(Working));
                    frame(&format!("⠋ Using tool\n{dock}"), Some(Working));
                    let panel = "──────────\nRun this command?\n▶ Approve once\nReject\n↑↓ choose · ↵ confirm\n──────────";
                    frame(panel, Some(Blocked));
                    frame(&format!("{panel}\nRejected\n{dock}"), Some(Idle));
                    frame(&format!("{dock}\nkimi-k2 thinking [2 agents running]"), Some(Working));
                    frame(
                        "──────────\nquestion\n? color\n↑↓ select · ↵ choose · esc cancel\n──────────",
                        Some(Blocked),
                    );
                    frame(dock, Some(Idle));
                }
                "agy" => {
                    let idle = "──────────\n>\n──────────\n? for shortcuts";
                    frame(idle, Some(Idle));
                    frame("⠹ Thinking\n──────────\n>\n──────────\nesc to cancel", Some(Working));
                    frame("", Some(Working));
                    frame("⠋ Thinking\nesc to cancel", Some(Working));
                    frame("──────────\nesc to cancel", Some(Working));
                    frame("↑/↓ Navigate · tab Amend\nesc to cancel", Some(Blocked));
                    frame("↑/↓ Navigate · enter Select · esc Skip\nesc to cancel", Some(Blocked));
                    frame(
                        "Do you trust the contents of this project?\nYes, I trust this folder\n↑/↓ Navigate · enter Confirm",
                        Some(Blocked),
                    );
                    frame(&format!("↑/↓ Navigate · tab Amend\n{idle}"), Some(Idle));
                }
                _ => unreachable!(),
            }
        }
    }
}
