use super::*;
use tui_contracts::action::{
    V3ApprovalChoice, V3ApprovalDecision, V3ApprovalKind, V3ApprovalRequest,
};

#[derive(Debug)]
struct CountingHistoryCell {
    display_count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl HistoryCell for CountingHistoryCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        self.display_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        vec![Line::from(format!("width {width}"))]
    }
}

fn render_frame(widget: &ChatWidget, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    widget.render(area, &mut buffer);
    buffer
        .content
        .chunks(usize::from(width))
        .map(|row| {
            row.iter().map(ratatui::buffer::Cell::symbol).collect::<String>().trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_frame_with_stable_spinner(widget: &ChatWidget, width: u16, height: u16) -> String {
    const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    FRAMES.into_iter().fold(render_frame(widget, width, height), |frame, spinner| {
        frame.replace(&format!("• {spinner} "), "• ⠋ ")
    })
}

fn sample_widget() -> ChatWidget {
    ChatWidget::new(ChatWidgetConfig {
        footer_data: V3FooterData {
            model: Some("vibewindow".into()),
            permission: Some("default".into()),
            directory: Some("/workspace".into()),
            ..V3FooterData::default()
        },
        placeholder: "Ask ShiJu".into(),
    })
}

#[test]
fn v3_chatwidget_renders_without_codex_app_state() {
    let source = include_str!("../chatwidget.rs");
    let fields = source
        .split("pub struct ChatWidget {")
        .nth(1)
        .and_then(|tail| tail.split("}\n").next())
        .expect("ChatWidget field block");
    for expected in [
        "bottom_pane",
        "transcript",
        "input_queue",
        "status_state",
        "overlay",
        "last_rendered_width",
    ] {
        assert!(fields.contains(expected), "missing render field: {expected}");
    }
    for forbidden in [
        "app_event",
        "app_server",
        "codex_op",
        "model_catalog",
        "plugin",
        "login",
        "telemetry",
        "gateway",
    ] {
        assert!(!fields.contains(forbidden), "runtime field leaked: {forbidden}");
    }

    let mut widget = sample_widget();
    widget.push_history(V3DisplayEvent::User {
        text: "Summarize the renderer migration.".into(),
        attachments: Vec::new(),
    });
    widget.push_history(V3DisplayEvent::Assistant {
        markdown: "The copied **ChatWidget** now owns UI state only.".into(),
    });

    insta::with_settings!({snapshot_path => concat!(env!("CARGO_MANIFEST_DIR"), "/src/chatwidget/snapshots"), prepend_module_to_snapshot => false}, {
        insta::assert_snapshot!("vw_tui__chatwidget__rendering__tests__chatwidget_idle_layout", render_frame(&widget, 72, 14));
    });
}

#[test]
fn chatwidget_running_layout() {
    let mut widget = sample_widget();
    widget.push_history(V3DisplayEvent::User {
        text: "Run the focused checks.".into(),
        attachments: Vec::new(),
    });
    widget.set_active_event(Some(V3DisplayEvent::Thinking {
        text: "Inspecting the copied layout".into(),
    }));
    widget
        .set_status(V3ChatStatus::running("Working", Some("Preparing renderer snapshots".into())));

    insta::with_settings!({snapshot_path => concat!(env!("CARGO_MANIFEST_DIR"), "/src/chatwidget/snapshots"), prepend_module_to_snapshot => false}, {
        insta::assert_snapshot!("vw_tui__chatwidget__rendering__tests__chatwidget_running_layout", render_frame_with_stable_spinner(&widget, 72, 16)
    );
    });
}

#[test]
fn chatwidget_exec_and_status_layout() {
    let mut widget = sample_widget();
    widget.push_history(V3DisplayEvent::ToolCall {
        call_id: "tool-11".into(),
        tool: "exec".into(),
        command: "cargo test -p vw-tui chatwidget::rendering --lib".into(),
    });
    widget.set_live_tail_event(Some(V3DisplayEvent::Progress {
        label: "exec".into(),
        detail: Some("running focused snapshots".into()),
    }));
    widget.set_status(V3ChatStatus::running("Running command", Some("cargo test".into())));

    insta::with_settings!({snapshot_path => concat!(env!("CARGO_MANIFEST_DIR"), "/src/chatwidget/snapshots"), prepend_module_to_snapshot => false}, {
        insta::assert_snapshot!("vw_tui__chatwidget__rendering__tests__chatwidget_exec_and_status_layout", render_frame_with_stable_spinner(&widget, 72, 17)
    );
    });
}

#[test]
fn chatwidget_transcript_scrollbar_and_navigation_are_wired() {
    let mut widget = sample_widget();
    for index in 0..20 {
        widget.push_history(V3DisplayEvent::System { text: format!("history row {index:02}") });
    }

    let tail = render_frame(&widget, 48, 10);
    assert!(tail.contains("history row 19"));
    assert!(tail.contains('┃'));
    assert!(!tail.contains("history row 00"));

    widget.handle_key_event(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::PageUp,
        crossterm::event::KeyModifiers::NONE,
    ));
    let page_up = render_frame(&widget, 48, 10);
    assert!(page_up.contains('┃'));
    assert!(page_up.contains("history row 1"));
    assert!(!page_up.contains("history row 19"));

    widget.handle_mouse_event(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::ScrollDown,
        column: 0,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    let wheel_down = render_frame(&widget, 48, 10);
    assert_ne!(wheel_down, page_up);

    widget.transcript.scroll_to_top();
    let top = render_frame(&widget, 48, 10);
    assert!(top.contains("history row 00"));
    assert!(!top.contains("history row 19"));

    widget.transcript.scroll_lines(10);
    let middle = render_frame(&widget, 48, 10);
    assert!(middle.contains("history row 05"));
    assert!(!middle.contains("history row 00"));
    assert!(!middle.contains("history row 19"));

    widget.transcript.scroll_to_bottom();
    let bottom = render_frame(&widget, 48, 10);
    assert!(bottom.contains("history row 19"));
    assert!(!bottom.contains("history row 00"));
}

#[test]
fn unchanged_long_transcript_reuses_layout_and_projects_only_viewport() {
    let display_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut widget = sample_widget();
    for _ in 0..200 {
        widget
            .transcript
            .push_cell(Box::new(CountingHistoryCell { display_count: display_count.clone() }));
    }

    let _first = render_frame(&widget, 48, 10);
    let first_layout_count = display_count.load(std::sync::atomic::Ordering::Relaxed);
    widget.handle_key_event(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('a'),
        crossterm::event::KeyModifiers::NONE,
    ));
    let _second = render_frame(&widget, 48, 10);

    assert!(first_layout_count >= 200);
    assert_eq!(display_count.load(std::sync::atomic::Ordering::Relaxed), first_layout_count);
    assert!(widget.transcript.last_projected_committed_line_count() <= 10);
}

#[test]
fn chatwidget_approval_overlay_layout() {
    let mut widget = sample_widget();
    widget.push_history(V3DisplayEvent::Assistant {
        markdown: "The next action requires an explicit decision.".into(),
    });
    widget.show_approval(V3ApprovalRequest::new(
        "approval-11",
        V3ApprovalKind::Command,
        "Run command?",
        "$ cargo clippy --all-targets --all-features -- -D warnings",
        vec![
            V3ApprovalChoice::new("allow", "Allow", V3ApprovalDecision::Allow),
            V3ApprovalChoice::new("deny", "Deny", V3ApprovalDecision::Deny),
            V3ApprovalChoice::new("cancel", "Cancel", V3ApprovalDecision::Cancel),
        ],
    ));

    insta::with_settings!({snapshot_path => concat!(env!("CARGO_MANIFEST_DIR"), "/src/chatwidget/snapshots"), prepend_module_to_snapshot => false}, {
        insta::assert_snapshot!("vw_tui__chatwidget__rendering__tests__chatwidget_approval_overlay_layout", render_frame(&widget, 72, 20));
    });
}

#[test]
fn collab_37_live_progress_survives_answer_and_commits_once() {
    let mut widget = sample_widget();
    let event = |status: &str| V3DisplayEvent::Collaboration {
        rows: vec![format!("#1 Astra Review v2 {status}")],
    };
    widget.set_collaboration(event("Running"), false);
    widget.set_active_event(Some(V3DisplayEvent::Assistant { markdown: "answer".into() }));
    for width in [18, 60, 140, 18] {
        let frame = render_frame(&widget, width, 26);
        assert_eq!(frame.matches("Astra").count(), 1);
        assert!(frame.contains("answer"));
        println!("{width} columns\n{frame}");
    }
    let before = widget.history_len();
    widget.set_collaboration(event("Cancelled"), true);
    widget.commit_active_cell();
    assert_eq!(widget.history_len(), before + 2);
    let lines = widget.transcript_lines(90, false);
    let text = lines.iter().map(ToString::to_string).collect::<String>();
    assert!(text.find("Cancelled").unwrap() < text.find("answer").unwrap());
    assert_eq!(text.matches("Astra").count(), 1);
    assert!(!text.contains("Running"));
    println!("history lines {}", lines.len());
}

#[test]
fn desired_height_and_render_reuse_cached_active_cell_without_recomputing() {
    let display_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut widget = sample_widget();
    widget
        .transcript
        .set_active_cell(Box::new(CountingHistoryCell { display_count: display_count.clone() }));

    let _height = widget.desired_height(72);
    let _frame = render_frame(&widget, 72, 16);
    let _cursor_style = widget.cursor_style(Rect::new(0, 0, 72, 16));
    let _cursor_pos = widget.cursor_pos(Rect::new(0, 0, 72, 16));

    assert_eq!(
        display_count.load(std::sync::atomic::Ordering::Relaxed),
        1,
        "desired_height, render, cursor_style, and cursor_pos at the same revision/width must share one cached layout"
    );
}

#[test]
fn incremental_streaming_chunks_match_canonical_committed_markdown() {
    use tui_contracts::event::V3Event;

    let chunks = [
        "# 增量",
        "渲染\n\n第一段含 **加粗** 文本。\n\n```ru",
        "st\nfn main() {\n",
        "    let x = ",
        "42;\n    println!(\"{x}\");\n",
        "}\n```\n\n结尾段落",
        "完成。",
    ];
    let full_markdown: String = chunks.concat();

    let mut streamed = sample_widget();
    streamed.handle_v3_event(V3Event::TurnStarted { turn_id: "turn-stream".into() });
    for chunk in chunks {
        streamed.handle_v3_event(V3Event::TextDelta {
            turn_id: "turn-stream".into(),
            delta: chunk.into(),
        });
        let mid = render_frame(&streamed, 72, 24);
        assert!(!mid.trim().is_empty());
    }
    let live_lines_before_commit = streamed
        .transcript_lines(71, true)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(live_lines_before_commit.contains("增量渲染"), "got:\n{live_lines_before_commit}");
    assert!(
        live_lines_before_commit.contains("第一段含 加粗 文本。"),
        "got:\n{live_lines_before_commit}"
    );
    assert!(live_lines_before_commit.contains("fn main() {"), "got:\n{live_lines_before_commit}");
    assert!(live_lines_before_commit.contains("let x = 42;"), "got:\n{live_lines_before_commit}");
    assert!(
        live_lines_before_commit.contains("结尾段落完成。"),
        "got:\n{live_lines_before_commit}"
    );

    streamed.handle_v3_event(V3Event::TurnCompleted { turn_id: "turn-stream".into() });

    let mut canonical = sample_widget();
    canonical.push_history(V3DisplayEvent::Assistant { markdown: full_markdown });

    assert_eq!(streamed.history_len(), 1);
    assert_eq!(render_frame(&streamed, 72, 24), render_frame(&canonical, 72, 24));
    let committed_lines = streamed
        .transcript_lines(71, false)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(live_lines_before_commit, committed_lines);
}
