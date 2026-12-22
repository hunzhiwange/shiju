use std::time::{Duration, Instant};

use super::{PtySize, base_tests::Harness};

#[test]
fn cli_workbench_activity_native_only_live_turns() {
    // Synthetic counterexamples only. Neither product has a verified interactive capture yet.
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
                "\r\n> MiMoCode v0.1.17\r\n> △ permission required\r\n> ❯ 1. Yes\r\n>   2. No".to_owned(),
                format!("\x1b]7501;state=blocked:app={id}\x07\r\n> enter confirm · esc dismiss"),
                "\r\x1b[2K> Cancelled\r\n> esc to interrupt".to_owned(),
                format!("\x1b]7501;state=idle:app={id}\x07\x1b[2J\x1b[Hhistory: Working\x1b[{bottom};1H❯ "),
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
