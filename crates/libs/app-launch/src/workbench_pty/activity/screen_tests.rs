use std::time::Instant;

use super::{KnownApp, ProgramStatus::*, PtySize, base_tests::Harness};
use crate::workbench_pty::REPLAY_CAPACITY;

#[test]
fn cli_workbench_activity_stream_is_bounded_and_app_scoped() {
    let now = Instant::now();
    let size = PtySize { rows: 24, cols: 80 };
    let mut h = Harness::new(size);
    h.feed(&vec![b'x'; REPLAY_CAPACITY + 1]);
    h.feed(b"\r\nesc to interrupt");
    assert_eq!(h.status_at("shell", now), None);
    assert_eq!(h.status_at("opencode", now), None);
    assert_eq!(h.tracker.detected[KnownApp::OpenCode as usize], Some(None));
    assert!(!h.tracker.has_screen_parser());

    h.feed_split(b"\x1b[2J\x1b[24;1Hesc to interrupt", 1);
    assert_eq!(h.status_at("opencode", now), Some(Working));
    h.resize(PtySize { rows: 257, cols: 512 });
    assert_eq!(h.status_at("opencode", now), None);
    h.feed(b"\x1b[2J\x1b[24;1Hesc to interrupt");
    h.resize(size);
    h.feed(b"esc to interrupt");
    assert_eq!(h.status_at("opencode", now), None);
    assert!(!h.tracker.has_screen_parser());

    h.feed(b"\x1b]2;");
    h.feed(&vec![b'a'; 8192]);
    h.feed(b"\x1b[2J\x1b[24;1Hesc to interrupt\x07");
    assert_eq!(h.status_at("opencode", now), None);
    assert_eq!(h.tracker.title(), None);
    h.resize(PtySize { rows: 256, cols: 512 });
    h.feed_split("\x1b[2J\x1b[256;1H■■■■".as_bytes(), 1);
    assert_eq!(h.status_at("opencode", now), Some(Working));
    h.feed_split(b"\x1b]7501;state=idle:app=opencode\x1b\\", 1);
    assert_eq!(h.status_at("opencode", now), Some(Idle));

    let mut overflow = Harness::new(size);
    overflow.feed(b"\x1b]2;");
    overflow.feed(&vec![b'z'; REPLAY_CAPACITY + 8]);
    overflow.feed(b"\x1b[2J\x1b[24;1Hesc to interrupt");
    assert_eq!(overflow.status_at("opencode", now), None);
    overflow.feed_split(b"\x1b\\\x1b[2J\x1b[24;1Hesc to interrupt", 1);
    assert_eq!(overflow.status_at("opencode", now), Some(Working));

    let mut signals = Harness::new(size);
    signals.feed_split("\x1b]0;项目\x1b\\".as_bytes(), 1);
    assert_eq!(signals.tracker.title().as_deref(), Some("项目"));
    assert_eq!(signals.status_at("codex", now), None);
    signals.feed_split(b"\x1b]9;4;1;-1\x1b\\", 1);
    assert_eq!(signals.status_at("grokbuild", now), Some(Working));
    for app in ["grok", "shell", "codex", "claude", "pi"] {
        assert_eq!(signals.status_at(app, now), None, "{app}");
    }
    for invalid in ["4;101", "0;-2", "4;xx", "2;1;2", "5;0"] {
        signals.feed_split(format!("\x1b]9;4;{invalid}\x07").as_bytes(), 1);
        assert_eq!(signals.status_at("grokbuild", now), Some(Working));
    }
    signals.feed_split(b"\x1b]9;4;0;0\x07", 1);
    assert_eq!(signals.status_at("grokbuild", now), None);
    signals.feed_split("\x1b]2;⠋ Codex\x07".as_bytes(), 1);
    assert_eq!(signals.status_at("codex", now), Some(Working));
    assert!(!signals.tracker.has_screen_parser());
}
