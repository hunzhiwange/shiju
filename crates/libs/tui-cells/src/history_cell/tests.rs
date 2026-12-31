use super::*;
use tui_contracts::event::{
    V3Attachment, V3DisplayEvent, V3FileChange, V3FileDiff, V3FileDiffEntry, V3StepStatus,
};

#[test]
fn v3_display_event_mapping_is_exhaustive() {
    let events = vec![
        V3DisplayEvent::Collaboration { rows: vec!["Review".into()] },
        V3DisplayEvent::User { text: "hello".into(), attachments: vec![] },
        V3DisplayEvent::Assistant { markdown: "answer".into() },
        V3DisplayEvent::ToolCall {
            call_id: "call-1".into(),
            tool: "shell".into(),
            command: "printf hi".into(),
        },
        V3DisplayEvent::ToolResult {
            call_id: "call-1".into(),
            tool: "shell".into(),
            command: "printf hi".into(),
            output: "hi".into(),
            exit_code: 0,
            duration_ms: 12,
        },
        V3DisplayEvent::FileDiff {
            diff: V3FileDiff {
                files: vec![V3FileDiffEntry {
                    path: "src/lib.rs".into(),
                    change: V3FileChange::Update { unified_diff: "@@ -1 +1 @@\n-old\n+new".into() },
                }],
            },
        },
        V3DisplayEvent::Thinking { text: "thinking".into() },
        V3DisplayEvent::Step { title: "step".into(), status: V3StepStatus::InProgress },
        V3DisplayEvent::System { text: "system".into() },
        V3DisplayEvent::Error { message: "error".into() },
        V3DisplayEvent::Attachment {
            attachment: V3Attachment {
                kind: tui_contracts::event::V3AttachmentKind::File,
                label: "file".into(),
                path: Some("/tmp/file".into()),
                media_type: None,
                text: None,
                bytes: None,
            },
        },
        V3DisplayEvent::Progress { label: "progress".into(), detail: Some("detail".into()) },
        V3DisplayEvent::CompactBoundary { summary: "summary".into() },
        V3DisplayEvent::Unknown { type_name: "future".into(), detail: "payload".into() },
    ];

    for event in &events {
        let cell = history_cell_for(event);
        assert!(!cell.display_lines(80).is_empty(), "event had no cell: {event:?}");
    }
    assert_eq!(events.len(), 14);
}

#[test]
fn v3_file_diff_history_renders_patch() {
    let lines = render_display_event(
        &V3DisplayEvent::FileDiff {
            diff: V3FileDiff {
                files: vec![V3FileDiffEntry {
                    path: "src/lib.rs".into(),
                    change: V3FileChange::Update {
                        unified_diff: "@@ -1,2 +1,2 @@\n-old value\n+new value\n context".into(),
                    },
                }],
            },
        },
        80,
    );
    let text = lines.iter().map(Line::to_string).collect::<Vec<_>>().join("\n");

    assert!(text.contains("src/lib.rs"));
    assert!(text.contains("+1 -1"));
    assert!(text.contains("@@ -1,2 +1,2 @@"));
    assert!(text.contains("-old value"));
    assert!(text.contains("+new value"));

    let removed = lines.iter().find(|line| line.to_string() == "-old value").unwrap();
    let added = lines.iter().find(|line| line.to_string() == "+new value").unwrap();
    assert!(removed.spans.iter().any(|span| span.style.fg == Some(Color::Red)));
    assert!(added.spans.iter().any(|span| span.style.fg == Some(Color::Green)));
}

#[test]
fn v3_display_events_use_copied_codex_history_cells() {
    let user = V3DisplayEvent::User { text: "a user message".into(), attachments: vec![] };
    let tool = V3DisplayEvent::ToolCall {
        call_id: "call-1".into(),
        tool: "shell".into(),
        command: "echo hi".into(),
    };

    assert!(history_cell_for(&user).as_any().is::<UserHistoryCell>());
    assert!(history_cell_for(&tool).as_any().is::<ExecHistoryCell>());
}

#[test]
fn history_cells_keep_bullets_indentation_and_tool_status() {
    let assistant =
        render_display_event(&V3DisplayEvent::Assistant { markdown: "first\nsecond".into() }, 40);
    assert_eq!(assistant[0].to_string(), "• first");
    assert_eq!(assistant[1].to_string(), "  second");

    let result = render_display_event(
        &V3DisplayEvent::ToolResult {
            call_id: "call-1".into(),
            tool: "shell".into(),
            command: "printf done".into(),
            output: "done".into(),
            exit_code: 0,
            duration_ms: 5,
        },
        40,
    );
    assert!(result.iter().any(|line| line.to_string().contains('✓')));
}

#[test]
fn v3_display_event_history_snapshot() {
    let events = [
        V3DisplayEvent::User { text: "inspect the change".into(), attachments: vec![] },
        V3DisplayEvent::Assistant { markdown: "I found a **small** change.".into() },
        V3DisplayEvent::ToolResult {
            call_id: "call-1".into(),
            tool: "shell".into(),
            command: "printf ok".into(),
            output: "ok".into(),
            exit_code: 0,
            duration_ms: 8,
        },
        V3DisplayEvent::Step {
            title: "finish the migration".into(),
            status: V3StepStatus::Completed,
        },
    ];
    let rendered = events
        .iter()
        .flat_map(|event| render_display_event(event, 48))
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(rendered);
}

#[test]
fn system_history_preserves_help_lines_and_chinese_text() {
    let text = "/help — 显示当前命令及可用状态\n/status — 显示当前会话与 Gateway 状态\n\n会话设置已更新，将从下一条请求开始生效。";
    let event = V3DisplayEvent::System { text: text.into() };
    let lines = render_display_event(&event, 120);
    assert_eq!(
        lines.iter().map(Line::to_string).collect::<Vec<_>>(),
        vec![
            "system: /help — 显示当前命令及可用状态",
            "  /status — 显示当前会话与 Gateway 状态",
            "  ",
            "  会话设置已更新，将从下一条请求开始生效。",
        ]
    );
    for width in [24, 40] {
        let lines = render_display_event(&event, width);
        assert!(lines.iter().all(|line| line.width() <= usize::from(width)));
        let rendered = lines.iter().map(Line::to_string).collect::<Vec<_>>().join("\n");
        assert!(rendered.contains("\n  /status"));
        assert!(!rendered.contains("会 话"));
    }
}

#[test]
fn collab_37_columns_preserve_failure_and_strip_controls() {
    let event = V3DisplayEvent::Collaboration {
        rows: vec!["#2 审查 v2 \x1b[31m\r\u{7}超时 LongUninterruptedEnglishFailureReason".into()],
    };
    for width in [12, 48, 120] {
        let lines = render_display_event(&event, width);
        assert!(lines.iter().all(|line| line.width() <= usize::from(width)));
        let text = lines.iter().map(ToString::to_string).collect::<String>();
        assert!(!text.chars().any(char::is_control));
        assert!(text.contains("超时"));
        assert!(text.contains("LongUninterruptedEnglishFailureReason"));
        println!("{width} columns {lines:?}");
    }
}

#[test]
fn agent_message_cell_reuses_cached_lines_for_same_width() {
    let cell =
        AgentMessageCell::new("Hello **cached** markdown.\n\n```rust\nfn main() {}\n```".into());
    let first = cell.rendered_lines(64);
    let second = cell.rendered_lines(64);
    assert!(std::sync::Arc::ptr_eq(&first, &second));

    let narrower = cell.rendered_lines(24);
    assert!(!std::sync::Arc::ptr_eq(&first, &narrower));
}
