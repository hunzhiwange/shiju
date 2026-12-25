use std::time::{Duration, Instant};

use super::{PtySize, base_tests::Harness};

#[test]
fn cli_workbench_activity_native_only_live_turns() {
    // Synthetic counterexamples. MiniMax Code 0.7.6 terminates its reports with ST, not BEL.
    let wide = PtySize { rows: 24, cols: 80 };
    let narrow = PtySize { rows: 20, cols: 36 };
    for (id, name) in [("mcode", "MiniMax Code"), ("dsh", "DeepSeek Harness")] {
        let mut terminal = Harness::new(wide);
        let mut now = Instant::now();
        for size in [wide, narrow] {
            terminal.resize(size);
            let bottom = size.rows;
            for frame in [
                "\x1b[2J\x1b[H".to_owned(),
                format!("\x1b]2;{name} - Working\x07\x1b[{bottom};1H$ echo '{name}'"),
                format!("\x1b]7501;state=working:app={id}\x07\r\n> Running tool..."),
                "\r\n> MiMoCode v0.1.17\r\n> △ permission required\r\n> ❯ 1. Yes\r\n>   2. No"
                    .to_owned(),
                format!("\x1b]7501;state=blocked:app={id}\x07\r\n> enter confirm · esc dismiss"),
                "\r\x1b[2K> Cancelled\r\n> esc to interrupt".to_owned(),
                format!(
                    "\x1b]7501;state=idle:app={id}\x07\x1b[2J\x1b[Hhistory: Working\x1b[{bottom};1H❯ "
                ),
                "\x1b[2J\x1b[H\x1b]2;\x07".to_owned(),
            ] {
                for chunk in frame.as_bytes().chunks(3) {
                    terminal.feed(chunk);
                    now += Duration::from_millis(1);
                    for app in ["mcode", "dsh", "mimo-code", "shell", "unknown"] {
                        assert_eq!(terminal.status_at(app, now), None, "{id} → {app}: {frame:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn cli_workbench_activity_native_only_live_turns_mcode_reports() {
    use super::ProgramStatus::{Blocked, Idle, Working};

    // Reconstruct the exact OSC strings from @minimax-ai/code 0.7.6's TTY reporter.
    // Frame ordering, split points and viewport sizes are test inputs, not a recorded session.
    let mut terminal = Harness::new(PtySize { rows: 24, cols: 80 });
    let mut previous = None;
    for (report, expected) in [
        ("idle", Idle),
        ("working", Working),
        ("blocked:kind=permission", Blocked),
        ("working", Working),
        ("blocked:kind=question", Blocked),
        ("working", Working),
        ("done", Idle),
        ("working", Working),
        ("blocked:kind=permission", Blocked),
        ("idle", Idle), // cancellation
        ("blocked:kind=auth", Blocked),
        ("working", Working),
        ("error", Idle),
    ] {
        let frame = format!("\x1b]7501;state={report}:app=mcode\x1b");
        terminal.feed_split(frame.as_bytes(), 1);
        assert_eq!(terminal.status_at("mcode", Instant::now()), previous);
        terminal.feed(b"\\");
        assert_eq!(terminal.status_at("mcode", Instant::now()), Some(expected));
        for other in ["dsh", "mimo-code", "mimo", "shell", "ssh", "unknown"] {
            assert_eq!(terminal.status_at(other, Instant::now()), None);
        }
        if report == "done" {
            terminal.resize(PtySize { rows: 20, cols: 36 });
        }
        terminal.feed(b"\x1b[2J\x1b[H> ]7501;state=working:app=mcode\r\n> esc to interrupt");
        terminal.feed(b"\x1b]7501;state=blocked:kind=other:app=mcode\x1b\\");
        terminal.feed(b"\x1b]7501;state=working:app=dsh\x1b\\");
        assert_eq!(terminal.status_at("mcode", Instant::now()), Some(expected));
        assert_eq!(terminal.status_at("dsh", Instant::now()), None);
        previous = Some(expected);
    }
    assert!(!terminal.tracker.has_screen_parser());
}

#[test]
fn cli_workbench_activity_native_only_live_turns_dsh_profiles() {
    let mut terminal = Harness::new(PtySize { rows: 24, cols: 80 });
    for output in [
        "error: --profile <name> is required\r\n",
        "$ dsh web\r\n",
        "$ dsh --profile headless \"example\"\r\n",
        "Working\r\n> permission required\r\n> Cancelled\r\n",
        "\x1b]7501;state=blocked:kind=permission:app=dsh\x1b\\",
    ] {
        terminal.feed_split(output.as_bytes(), 2);
        assert_eq!(terminal.status_at("dsh", Instant::now()), None);
    }
}
