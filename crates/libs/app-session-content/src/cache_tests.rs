use super::*;
use vw_api_external_session::{DiffFile, DiffOp, EventKind, StepPhase, ToolKind, ToolStatus};

#[test]
fn transcript_estimates_positive_bytes_without_json_serialization() {
    let short_message = SessionMessage {
        role: "user".into(),
        content: "hello".into(),
        ts: Some(1_700_000_000),
        id: Some("msg-1".into()),
        turn_id: Some("turn-1".into()),
        ..SessionMessage::default()
    };
    let rich_message = SessionMessage {
        role: "assistant".into(),
        content: "projected text".into(),
        injected: true,
        meta: Some(MessageMeta {
            model: Some("claude-sonnet".into()),
            input_tokens: Some(120),
            output_tokens: Some(45),
            stop_reason: Some("end_turn".into()),
            ..MessageMeta::default()
        }),
        blocks: vec![
            SessionBlock::Text {
                text: "a".repeat(512),
                full: Some(ContentRef::Jsonl {
                    offset: 1024,
                    len: 2048,
                    pointer: "/message/content".into(),
                }),
            },
            SessionBlock::Thinking {
                text: "reasoning step".into(),
                summary: Some("summary".into()),
                redacted: false,
                duration_ms: Some(15),
                full: None,
            },
            SessionBlock::ToolCall {
                id: "call-1".into(),
                raw_name: "edit_file".into(),
                kind: ToolKind::Edit,
                title: "Edit file".into(),
                detail: Some("src/lib.rs".into()),
                server: None,
                input_preview: "diff preview".into(),
                input_total_len: 12,
                input_full: None,
                diff: Some(DiffSummary {
                    files: vec![DiffFile {
                        path: "src/lib.rs".into(),
                        op: DiffOp::Update,
                        added: 10,
                        removed: 2,
                    }],
                    added: 10,
                    removed: 2,
                    full: None,
                }),
                by_user: false,
            },
            SessionBlock::ToolResult {
                call_id: "call-1".into(),
                status: ToolStatus::Success,
                preview: "ok".into(),
                total_len: 2,
                line_count: 1,
                truncated: false,
                full: Some(ContentRef::Sidecar { rel_path: "out.txt".into() }),
                exit_code: Some(0),
                duration_ms: Some(8),
                images: vec![ImageRef {
                    source: ImageSource::LocalFile { path: "shot.png".into() },
                    media_type: "image/png".into(),
                    size: 1234,
                    alt: Some("screenshot".into()),
                }],
                saved_path: Some("/tmp/out.txt".into()),
            },
            SessionBlock::Event {
                kind: EventKind::Info,
                text: Some("event".into()),
                url: Some("https://example.com".into()),
                full: None,
            },
            SessionBlock::Step {
                phase: StepPhase::Finish,
                tokens: Some(165),
                cost_usd: Some(0.01),
                reason: Some("done".into()),
            },
        ],
        ..SessionMessage::default()
    };

    let transcript = Transcript::new(vec![short_message, rich_message]).expect("build transcript");

    assert_eq!(transcript.messages().len(), 2);
    assert_eq!(transcript.message_bytes().len(), 2);
    assert!(transcript.message_bytes()[0] > 0);
    assert!(transcript.message_bytes()[1] > transcript.message_bytes()[0] + 512);
    assert_eq!(
        transcript.approx_bytes(),
        transcript.message_bytes().iter().copied().sum::<usize>()
    );
    assert!(transcript.approx_bytes() > 0);
}

#[test]
fn transcript_allows_empty_message_list_with_zero_bytes() {
    let transcript = Transcript::new(Vec::new()).expect("empty transcript");

    assert!(transcript.messages().is_empty());
    assert!(transcript.message_bytes().is_empty());
    assert_eq!(transcript.approx_bytes(), 0);
}
