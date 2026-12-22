use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use super::super::{
    ProgramStatus::{Blocked, Idle, Working},
    PtySize,
    activity::ActivityTracker,
};

#[test]
fn cli_workbench_opencode_live_turn_evidence_wins_over_history() {
    let mut tracker = ActivityTracker::default();
    let mut replay = VecDeque::new();
    let mut now = Instant::now();
    let mut next = 0;
    let size = PtySize { rows: 16, cols: 48 };
    let mut step = |bytes: &str, expected| {
        // Split UTF-8, OSC, BEL and both bytes of ST across reads.
        for byte in bytes.as_bytes() {
            tracker.append_output(std::slice::from_ref(byte), size, &mut replay);
            next += 1;
        }
        now += Duration::from_secs(1); // Outside the shared transient working hold.
        let before = replay.clone();
        for _ in 0..2 {
            assert_eq!(
                tracker.status_at("opencode", size, &replay, next, now),
                expected,
                "{bytes:?}"
            );
        }
        assert_eq!(replay, before);
    };

    // Synthetic 48-column redraws based on @opencode/tui 2.4.3 and cli-rs parity
    // E.2 (interrupt/undo), E.9b (questions), E.13b (permission), E.11a (session).
    step("\x1b[?1049h", None);
    for body in [
        "普通答复",
        "esc to interrupt\r\n~/project",
        "~/ready",
        "Build · Model · 3s · 42 tok/s",
        "example: esc to interrupt",
        "> △ Permission required",
        "△ Permission required\r\nDone",
        "shift+tab agents  ctrl+p commands",
        "Cancelled",
        "Error",
        "",
    ] {
        step(&format!("\x1b[2J\x1b[12;1H{body}"), None);
    }
    let ready = "\x1b[2J\x1b[10;1H△ Permission required\r\n┃\r\n┃ Build  Model\r\n┃\r\n╹▀▀▀▀▀▀\r\n~/p  shift+tab agents  ctrl+p commands";
    step(ready, Some(Idle));
    step("\r\x1b[2K[⋯] esc interrupt  shift+tab agents", Some(Working));
    step(
        "\x1b[2J\x1b[10;1H┃ △ Permission required\r\n┃ - tool\r\n┃ Allow once  Reject  ⇆ select  enter confirm\r\n┃",
        Some(Blocked),
    );
    step("\x1b[2J\x1b[15;1H■■⬝⬝", Some(Working));
    step("\r\x1b[2K┃ ⇆ tab  ↑↓ select  enter toggle  esc dismiss", Some(Blocked));
    step("\r\x1b[2Kctrl+c to interrupt", Some(Working));
    step(ready, Some(Idle));
    step("\r\x1b[2K[⋯] esc again to interrupt", Some(Working));
    step(ready, Some(Idle));
    step("\x1b[2J\x1b[HNew session", None);

    // context/program-status.ts sends a root summary, per-session updates and
    // an unqualified clear on cleanup. Invalid/duplicate fields are synthetic.
    step("\x1b[15;1Hesc to interrupt", Some(Working));
    step("\x1b]7501;app=opencode:state=blocked\x1b", Some(Working));
    step("\\", Some(Blocked));
    for record in [
        "app=opencode:id=ses_a:state=working",
        "state=clear:id=ses_a",
        "app=other:state=idle",
        "app=opencode:state",
        "app=opencode:state=unknown",
        "app=opencode:state=idle:state=invalid",
        "app=opencode:app=other:state=idle",
    ] {
        step(&format!("\x1b]7501;{record}\x07"), Some(Blocked));
    }
    step("\x1b]7501;app=opencode:state=idle\x07", Some(Idle));
    step("\x1b]7501;state=clear\x07", None);
    step("\x1b[15;1Hesc to interrupt", None);
    step("\x1b]7501;app=opencode:state=working\x07", Some(Working));
    step(ready, Some(Working));
    step("\x1b]7501;app=opencode:state=clear\x07", None);
    step("\x1b]7501;app=opencode:state=idle\x07", Some(Idle));
}
