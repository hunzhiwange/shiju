use std::time::Instant;

use super::{ProgramStatus::*, PtySize, base_tests::Harness};

// Reconstructed from the versioned fixtures in gemini_grok_hermes_tests and
// herdr's gemini/grok/hermes manifests. No recorded input or credential data.
#[test]
fn cli_workbench_activity_interrupt_live_turns() {
    let wide = PtySize { rows: 24, cols: 90 };
    let narrow = PtySize { rows: 24, cols: 48 };
    for (app, work, dialog, second_dialog, ready, quote) in [
        (
            "gemini",
            "⠋ Thinking… (esc to cancel, 2s)",
            "│ Apply this change?\r\n│ ❯ Yes\r\n│   No",
            "│ Allow execution?\r\n│ ❯ Allow once",
            "────────────\r\n * Type your message or @path/to/file",
            "> quoted │ Apply this change? (esc to cancel, 2s)",
        ),
        (
            "grokbuild",
            "⠧ Waiting on subagent… 2.8s   13s ⇣29.7k [stop]",
            "┃  1 (●) Yes, proceed\r\n┃  2 (○) No, reject\r\n←/→:scope",
            "┃  z (○) Type your answer here\r\nEsc:unselect │ Tab:scrollback │ Shift+x:dismiss",
            "Ctrl+.:shortcuts",
            "> quoted Esc:cancel │ Ctrl+.:shortcuts",
        ),
        (
            "hermes",
            "─ pondering │ model\r\n❯  Ctrl+C to interrupt…",
            "╭─ Dangerous Command ─╮\r\n↑/↓ to select, Enter to confirm",
            "╭─ Hermes needs your input ─╮\r\ntype your answer and press Enter",
            "─ interrupted │ model\r\n❯  ",
            "❯ explain Ctrl+C to interrupt…",
        ),
    ] {
        let mut h = Harness::new(wide);
        let mut frame = |size, body: &str, expected| {
            h.resize(size);
            h.feed_split(format!("\x1b[2J\x1b[20;1H{body}").as_bytes(), 2);
            assert_eq!(h.status_at(app, Instant::now()), expected, "{app}: {body}");
        };
        frame(wide, "", None);
        frame(wide, quote, None);
        frame(wide, work, Some(Working));
        frame(wide, dialog, Some(Blocked));
        frame(wide, work, Some(Working));
        frame(wide, ready, Some(Idle));
        frame(narrow, work, Some(Working));
        frame(narrow, second_dialog, Some(Blocked));
        // Rejected/cancelled, with the previous dialog still in scrollback.
        frame(narrow, &format!("{second_dialog}\r\n{ready}"), Some(Idle));

        for other in ["gemini", "grokbuild", "hermes", "grok"] {
            if other != app {
                let mut foreign = Harness::new(wide);
                foreign.feed(work.as_bytes());
                assert_eq!(foreign.status_at(other, Instant::now()), None, "{app} -> {other}");
            }
        }
    }

    for header in ["🔐 sudo password required", "🔑 Skill Setup\r\nfor example"] {
        let mut h = Harness::new(narrow);
        h.feed_split(format!("\x1b[?1049h\x1b[21;1H{header}").as_bytes(), 2);
        assert_eq!(h.status_at("hermes", Instant::now()), Some(Blocked));
    }

    for (body, expected) in [
        ("1/3:select │ Ctrl+o:yolo │ Ctrl+c:cancel", Some(Blocked)),
        ("Esc:cancel │ Ctrl+.:shortcuts", Some(Working)),
        ("Waiting…\r\nCtrl+c:cancel │ Ctrl+Enter:interject", Some(Working)),
        ("\x1b]9;4;2;30\x07", None),
        ("\x1b]9;4;1;30\x07", None),
        ("\x1b]9;4;4;30\x07", None),
        ("\x1b]9;4;1;-1\x07", Some(Working)),
    ] {
        let mut h = Harness::new(wide);
        h.feed_split(body.as_bytes(), 1);
        assert_eq!(h.status_at("grokbuild", Instant::now()), expected);
    }
}
