//! 验证助手消息中正文、思考块与工具块的分组、去重和渲染顺序。
//! 块序列 fixture 专门覆盖隐藏推理、尾随探索工具和可见边界触发的分组刷新。

use super::assistant_body::{
    count_visible_non_explore_tool_cards, deduped_tool_last_indices,
    deduped_tool_last_indices_with_metadata, render_assistant_body,
};
use super::fixture::{Message, RenderFixture};
use super::markdown::parse_markdown_blocks;
use crate::message_view::ParsedChatBlock;
use crate::render_cache::ToolBlockRenderMetadata;
use iced::Element;
use iced::advanced::widget::Tree;
use iced::widget::text_editor;
use serde_json::Map;
use session_ui_types::ThinkTiming;

fn command_block(name: &str, call_id: &str, command: &str) -> ParsedChatBlock {
    ParsedChatBlock::Tool {
        raw: format!(
            "tool {name}\n{{\"tool_call_id\":\"{call_id}\",\"input\":\"{command}\",\"status\":\"completed\"}}"
        ),
    }
}

// 顶层节点数用于验证分组边界，不绑定各卡片内部容易变化的控件结构。
fn rendered_top_level_count(
    app: &RenderFixture,
    blocks: Vec<ParsedChatBlock>,
    special_text_blocks: Vec<String>,
    think_timing: &[ThinkTiming],
) -> usize {
    let body = render_assistant_body(
        app,
        0,
        think_timing,
        special_text_blocks,
        String::new(),
        blocks,
        Vec::new(),
        true,
        false,
        "",
    );
    let element: Element<'_, Message> = body.into();
    Tree::new(element.as_widget()).children.len()
}

#[test]
fn visible_non_explore_tool_count_skips_hidden_duplicates_and_post_explore_file_lists() {
    let blocks = vec![
        ParsedChatBlock::Tool {
            raw: "tool read\n{\"input\":\"{\\\"filePath\\\":\\\"src/main.rs\\\"}\",\"status\":\"completed\"}"
                .to_string(),
        },
        ParsedChatBlock::Text { content: "\n".to_string() },
        ParsedChatBlock::Tool {
            raw: "tool bash\n{\"input\":\"ls\",\"status\":\"completed\",\"output\":\"- src/main.rs\\n- src/lib.rs\"}"
                .to_string(),
        },
        ParsedChatBlock::Tool {
            raw: "tool bash\n{\"input\":\"pwd\",\"status\":\"completed\"}".to_string(),
        },
        ParsedChatBlock::Tool {
            raw: "tool shell\n{\"input\":\"pwd\",\"status\":\"completed\"}".to_string(),
        },
        ParsedChatBlock::Tool { raw: "not a tool".to_string() },
        ParsedChatBlock::Tool { raw: "tool custom\nnot-json".to_string() },
    ];
    let last = deduped_tool_last_indices(&blocks);

    assert_eq!(count_visible_non_explore_tool_cards(&blocks, &[], &last), 2);
}

#[test]
fn visible_text_closes_pending_explore_group_before_file_list_tool() {
    let blocks = vec![
        ParsedChatBlock::Tool {
            raw: "tool grep\n{\"input\":\"{\\\"pattern\\\":\\\"App\\\"}\",\"status\":\"completed\"}"
                .to_string(),
        },
        ParsedChatBlock::Text { content: "summary".to_string() },
        ParsedChatBlock::Tool {
            raw: "tool bash\n{\"input\":\"ls\",\"status\":\"completed\",\"output\":\"- src/main.rs\\n- src/lib.rs\"}"
                .to_string(),
        },
    ];
    let last = deduped_tool_last_indices(&blocks);

    assert_eq!(count_visible_non_explore_tool_cards(&blocks, &[], &last), 1);
}

#[test]
fn think_block_closes_pending_explore_group_before_file_list_tool_count() {
    let blocks = vec![
        ParsedChatBlock::Tool {
            raw: "tool grep\n{\"input\":\"{\\\"pattern\\\":\\\"App\\\"}\",\"status\":\"completed\"}"
                .to_string(),
        },
        ParsedChatBlock::Think { content: "reason".to_string(), open: false },
        ParsedChatBlock::Tool {
            raw: "tool bash\n{\"input\":\"ls\",\"status\":\"completed\",\"output\":\"- src/main.rs\\n- src/lib.rs\"}"
                .to_string(),
        },
    ];
    let last = deduped_tool_last_indices(&blocks);

    assert_eq!(count_visible_non_explore_tool_cards(&blocks, &[], &last), 1);
}

#[test]
fn cached_tool_metadata_drives_dedup_and_count_without_reparsing_raw_blocks() {
    let blocks = vec![
        ParsedChatBlock::Tool { raw: "invalid first raw".to_string() },
        ParsedChatBlock::Tool { raw: "invalid second raw".to_string() },
    ];
    let metadata = vec![
        Some(ToolBlockRenderMetadata {
            name: Some("bash".to_string()),
            identity: Some("bash:pwd".to_string()),
        }),
        Some(ToolBlockRenderMetadata {
            name: Some("bash".to_string()),
            identity: Some("bash:pwd".to_string()),
        }),
    ];

    let last = deduped_tool_last_indices_with_metadata(&blocks, &metadata);

    assert_eq!(last.get("bash:pwd"), Some(&1));
    assert_eq!(count_visible_non_explore_tool_cards(&blocks, &metadata, &last), 1);
}

#[test]
fn render_assistant_body_builds_plain_text_body() {
    let app = RenderFixture::new().0;

    let body = render_assistant_body(
        &app,
        0,
        &[],
        Vec::new(),
        "hello",
        Vec::new(),
        Vec::new(),
        false,
        false,
        "hello",
    );

    std::hint::black_box(body);
}

#[test]
fn completed_assistant_body_prefers_markdown_layout() {
    let mut app = RenderFixture::new().0;
    let text = "# 标题\n\n第一段\n\n- 列表项";
    app.chat_message_editors.push(text_editor::Content::with_text(text));
    let blocks = parse_markdown_blocks(text);
    app.chat_markdown_blocks.insert(0, blocks.clone());

    let body = render_assistant_body(
        &app,
        0,
        &[],
        Vec::new(),
        text,
        Vec::new(),
        Vec::new(),
        false,
        false,
        text,
    );
    let element: Element<'_, Message> = body.into();
    let tree = Tree::new(element.as_widget());

    assert_eq!(tree.children.len(), 1);
    assert_eq!(tree.children[0].children.len(), 1);
    assert_eq!(tree.children[0].children[0].children.len(), 3);
}

#[test]
fn special_text_block_prefers_markdown_layout() {
    let mut app = RenderFixture::new().0;
    let text = "# 标题\n\n第一段\n\n- 列表项";
    app.chat_special_text_editors.insert(0, text_editor::Content::with_text(text));
    let blocks = parse_markdown_blocks(text);
    app.chat_markdown_blocks.insert(0, blocks.clone());

    let body = render_assistant_body(
        &app,
        0,
        &[],
        vec![text.to_string()],
        String::new(),
        vec![ParsedChatBlock::Text { content: text.to_string() }],
        Vec::new(),
        true,
        false,
        text,
    );
    let element: Element<'_, Message> = body.into();
    let tree = Tree::new(element.as_widget());

    assert_eq!(tree.children.len(), 1);
    assert_eq!(tree.children[0].children.len(), 1);
    assert_eq!(tree.children[0].children[0].children.len(), 3);
}

#[test]
fn render_assistant_body_builds_api_error_card_for_special_text_block() {
    let app = RenderFixture::new().0;
    let error = r#"{"name":"APIError","message":"bad gateway","is_retryable":true}"#;
    let blocks = vec![ParsedChatBlock::Text { content: error.to_string() }];

    let body = render_assistant_body(
        &app,
        0,
        &[],
        vec![error.to_string()],
        String::new(),
        blocks,
        Vec::new(),
        true,
        false,
        error,
    );

    std::hint::black_box(body);
}

#[test]
fn streaming_body_keeps_text_above_explore_as_thinking_resumes() {
    let mut app = RenderFixture::new().0;
    app.dialogue_flow_show_reasoning_summary = true;
    let text = "我先看一下项目结构和技术栈。";
    let markdown = parse_markdown_blocks(text);
    app.chat_markdown_blocks.insert(0, markdown.clone());
    let text_view = super::markdown::markdown_body_view(&app, 0, 0, &markdown);
    let text_tag = Tree::new(text_view.as_widget()).tag;

    for (status, tail, expected_blocks) in
        [("running", "", 2), ("completed", "", 2), ("completed", "<think>分析结果", 3)]
    {
        let raw = format!(
            "{text}\n\ntool read\n{{\"status\":\"{status}\",\"input\":\"src/main.rs\"}}\n\n{tail}"
        );
        let entry = super::build_render_cache_entry(&raw, text, 0, true);
        let body = render_assistant_body(
            &app,
            0,
            &[],
            entry.special_text_blocks,
            entry.display_text,
            entry.blocks,
            entry.tool_block_metadata,
            entry.has_special_blocks,
            true,
            text,
        );
        let element: Element<'_, Message> = body.into();
        let tree = Tree::new(element.as_widget());

        assert_eq!(tree.children.len(), expected_blocks, "{status} {tail}");
        assert_eq!(tree.children[0].tag, text_tag, "{status} {tail}");
    }
}

#[test]
fn hidden_reasoning_keeps_streaming_commands_and_status_at_fixed_positions() {
    use iced::advanced::{layout, renderer::Headless};
    use iced::{Font, Renderer, Size};

    let mut app = RenderFixture::new().0;
    app.dialogue_flow_show_reasoning_summary = false;
    let renderer = iced::futures::executor::block_on(Renderer::new(
        Font::DEFAULT,
        15.0.into(),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let limits = layout::Limits::new(Size::ZERO, Size::new(480.0, 600.0));
    let mut baseline = None;
    for (open, running_timer, streaming) in [
        (None, false, true),
        (Some(true), false, true),
        (Some(false), false, true),
        (Some(false), true, true),
        (Some(false), false, false),
    ] {
        let mut blocks = vec![command_block("bash", "call-1", "first")];
        if let Some(open) = open {
            blocks.push(ParsedChatBlock::Think { content: "分析结果".into(), open });
        }
        blocks.push(command_block("shell", "call-2", "second"));
        let timing = [ThinkTiming { start_ms: 1, end_ms: None, last_update_ms: 2 }];
        let body = render_assistant_body(
            &app,
            0,
            if running_timer { &timing } else { &[] },
            Vec::new(),
            "",
            blocks,
            Vec::new(),
            true,
            streaming,
            "",
        );
        let mut element: Element<'_, Message> = body.into();
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
        assert_eq!(node.children().len(), if streaming { 2 } else { 1 });
        if streaming {
            let slot = &node.children()[1];
            assert_eq!(!slot.children().is_empty(), open == Some(true) || running_timer);
            let bounds = (node.size(), node.children()[0].bounds(), slot.bounds());
            assert_eq!(*baseline.get_or_insert(bounds), bounds);
        }
    }
}

#[test]
fn render_assistant_body_handles_special_text_think_and_tool_blocks() {
    let app = RenderFixture::new().0;
    let timing = vec![ThinkTiming { start_ms: 1, end_ms: Some(2), last_update_ms: 2 }];
    let blocks = vec![
        ParsedChatBlock::Think { content: "reason".to_string(), open: true },
        ParsedChatBlock::Tool {
            raw: "tool read\n{\"input\":\"{\\\"filePath\\\":\\\"src/main.rs\\\"}\",\"status\":\"completed\"}"
                .to_string(),
        },
        ParsedChatBlock::Text { content: "\n".to_string() },
        ParsedChatBlock::Text { content: "answer".to_string() },
        ParsedChatBlock::Tool {
            raw: "tool custom\n{\"status\":\"completed\",\"output\":\"done\"}".to_string(),
        },
    ];

    let body = render_assistant_body(
        &app,
        0,
        &timing,
        vec!["answer".to_string()],
        String::new(),
        blocks,
        Vec::new(),
        true,
        false,
        "answer",
    );

    std::hint::black_box(body);
}

#[test]
fn render_assistant_body_groups_explore_tools_before_visible_text() {
    let app = RenderFixture::new().0;
    let blocks = vec![
        ParsedChatBlock::Tool {
            raw: "tool grep\n{\"status\":\"running\",\"input\":\"{\\\"pattern\\\":\\\"App\\\"}\"}"
                .to_string(),
        },
        ParsedChatBlock::Text { content: "summary".to_string() },
    ];

    let body = render_assistant_body(
        &app,
        0,
        &[],
        vec!["summary".to_string()],
        String::new(),
        blocks,
        Vec::new(),
        true,
        true,
        "summary",
    );

    std::hint::black_box(body);
}

#[test]
fn render_assistant_body_groups_adjacent_commands_into_one_top_level_summary() {
    let app = RenderFixture::new().0;
    let blocks = vec![
        command_block("bash", "call-1", "printf first"),
        command_block("shell", "call-2", "printf 中文"),
    ];

    assert_eq!(rendered_top_level_count(&app, blocks, Vec::new(), &[]), 1);
}

#[test]
fn render_assistant_body_keeps_commands_grouped_across_hidden_reasoning() {
    let mut app = RenderFixture::new().0;
    app.dialogue_flow_show_reasoning_summary = false;
    let blocks = vec![
        command_block("bash", "call-1", "printf first"),
        ParsedChatBlock::Think { content: "hidden reasoning".to_string(), open: false },
        command_block("shell", "call-2", "printf second"),
    ];

    assert_eq!(rendered_top_level_count(&app, blocks, Vec::new(), &[]), 1);
}

#[test]
fn render_assistant_body_flushes_command_groups_at_visible_boundaries() {
    let mut app = RenderFixture::new().0;

    let text_blocks = vec![
        command_block("bash", "call-1", "first"),
        ParsedChatBlock::Text { content: "正文边界".to_string() },
        command_block("terminal", "call-2", "second"),
    ];
    assert_eq!(rendered_top_level_count(&app, text_blocks, vec!["正文边界".to_string()], &[]), 3);

    let other_tool_blocks = vec![
        command_block("bash", "call-1", "first"),
        ParsedChatBlock::Tool {
            raw: "tool custom_tool\n{\"input\":\"data\",\"status\":\"completed\"}".to_string(),
        },
        command_block("execute", "call-2", "second"),
    ];
    assert_eq!(rendered_top_level_count(&app, other_tool_blocks, Vec::new(), &[]), 3);

    let explore_blocks = vec![
        command_block("bash", "call-1", "first"),
        ParsedChatBlock::Tool {
            raw:
                "tool grep\n{\"input\":\"{\\\"pattern\\\":\\\"App\\\"}\",\"status\":\"completed\"}"
                    .to_string(),
        },
        command_block("bash", "call-2", "second"),
    ];
    assert_eq!(rendered_top_level_count(&app, explore_blocks, Vec::new(), &[]), 3);

    let think_blocks = vec![
        command_block("bash", "call-1", "first"),
        ParsedChatBlock::Think { content: "思考边界".to_string(), open: false },
        command_block("bash", "call-2", "second"),
    ];
    app.dialogue_flow_show_reasoning_summary = true;
    assert!(rendered_top_level_count(&app, think_blocks, Vec::new(), &[]) >= 2);
}

#[test]
fn render_assistant_body_keeps_pending_command_outside_summary_group() {
    let mut app = RenderFixture::new().0;
    app.chat_message_ids = vec![Some("msg-1".to_string())];
    let request = gateway_interaction::PendingPermissionRequestDto {
        id: "req-1".to_string(),
        session_id: "session-1".to_string(),
        permission: "tool".to_string(),
        patterns: vec![],
        metadata: Map::new(),
        always: vec![],
        tool: Some(gateway_interaction::PendingPermissionToolDto {
            message_id: "msg-1".to_string(),
            call_id: "call-2".to_string(),
        }),
    };
    app.permission_modal_request_id = Some(request.id.clone());
    app.permission_modal_request = Some(request.clone());
    app.permission_modal_requests = vec![request];
    let blocks = vec![
        command_block("bash", "call-1", "safe"),
        command_block("bash", "call-2", "requires approval"),
    ];

    assert_eq!(rendered_top_level_count(&app, blocks, Vec::new(), &[]), 2);
}

#[test]
fn render_assistant_body_builds_api_error_card_without_special_blocks() {
    let app = RenderFixture::new().0;
    let error = r#"{"name":"APIError","message":"request to https://api.example.test failed","is_retryable":false}"#;

    let body = render_assistant_body(
        &app,
        0,
        &[],
        Vec::new(),
        error,
        Vec::new(),
        Vec::new(),
        false,
        false,
        error,
    );

    std::hint::black_box(body);
}

#[test]
fn render_assistant_body_falls_back_for_unknown_tool_block() {
    let app = RenderFixture::new().0;
    let blocks = vec![ParsedChatBlock::Tool { raw: "not a tool".to_string() }];

    let body = render_assistant_body(
        &app,
        0,
        &[],
        Vec::new(),
        String::new(),
        blocks,
        Vec::new(),
        true,
        false,
        "not a tool",
    );

    std::hint::black_box(body);
}

#[test]
fn streaming_special_text_ignores_stale_editor() {
    let mut app = RenderFixture::new().0;
    app.chat_special_text_editors.insert(0, text_editor::Content::with_text("stale"));
    let body = render_assistant_body(
        &app,
        0,
        &[],
        vec!["latest streamed text".to_string()],
        String::new(),
        vec![ParsedChatBlock::Text { content: "latest streamed text".into() }],
        Vec::new(),
        true,
        true,
        "latest streamed text",
    );
    let element: Element<'_, Message> = body.into();
    let actual = Tree::new(element.as_widget());
    let expected = super::text::message_text_body("latest streamed text".into(), false);
    let expected = Tree::new(expected.as_widget());
    assert_eq!(actual.children[0].tag, expected.tag);
    assert_eq!(actual.children[0].children.len(), expected.children.len());
}

#[test]
fn streaming_body_keeps_completed_text_and_think_editors_visible() {
    fn count_tag(tree: &Tree, tag: iced::advanced::widget::tree::Tag) -> usize {
        usize::from(tree.tag == tag)
            + tree.children.iter().map(|child| count_tag(child, tag)).sum::<usize>()
    }
    let mut app = RenderFixture::new().0;
    let content = "阶段 **说明**<think>已完成的思考</think>还在输出";
    app.chat.push(session_ui_types::ChatMessage {
        role: session_ui_types::ChatRole::Assistant,
        content: content.into(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    app.dialogue_flow_show_reasoning_summary = true;
    app.chat_think_expanded.insert(0);
    app.sync_completed_stream_text(0);
    let entry = super::build_render_cache_entry(content, content, 0, true);
    let body = render_assistant_body(
        &app,
        0,
        &[],
        entry.special_text_blocks,
        entry.display_text,
        entry.blocks,
        entry.tool_block_metadata,
        true,
        true,
        content,
    );
    let element: Element<'_, Message> = body.into();
    let tree = Tree::new(element.as_widget());
    let content = text_editor::Content::new();
    let editor: Element<'_, Message> = iced::widget::text_editor(&content).into();
    let editor_tag = Tree::new(editor.as_widget()).tag;
    // Rich Markdown uses selectable fragments rather than a plain text editor.
    // Compare the completed prefix with its Markdown view so losing that view
    // cannot be hidden by an editor elsewhere in the body.
    fn assert_same_tree(actual: &Tree, expected: &Tree) {
        assert_eq!(actual.tag, expected.tag);
        assert_eq!(actual.children.len(), expected.children.len());
        for (actual, expected) in actual.children.iter().zip(&expected.children) {
            assert_same_tree(actual, expected);
        }
    }
    assert_eq!(tree.children.len(), 3, "completed text, reasoning and mutable tail stay visible");
    let markdown = parse_markdown_blocks("阶段 **说明**");
    assert!(!markdown[0].inline.is_empty(), "the prefix must retain rich Markdown");
    let expected = super::markdown::markdown_body_view(&app, 0, 0, &markdown);
    assert_same_tree(&tree.children[0], &Tree::new(expected.as_widget()));
    assert_eq!(count_tag(&tree.children[0], editor_tag), 0);
    assert_eq!(count_tag(&tree.children[1], editor_tag), 1, "completed reasoning uses its editor");
    assert_eq!(count_tag(&tree.children[2], editor_tag), 0, "the mutable tail stays plain");
}
