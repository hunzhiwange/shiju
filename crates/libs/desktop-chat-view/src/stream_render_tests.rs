use super::stream_render::StreamRenderState;

#[test]
fn stream_render_appends_without_full_message_clone() {
    let mut state = StreamRenderState::default();
    let mut content = String::new();
    state.begin("session", 7, 2, &content);
    let delta = "界".repeat(512 * 1024 / "界".len());
    let chunk_chars = delta.chars().count().div_ceil(1_000);
    for chars in delta.chars().collect::<Vec<_>>().chunks(chunk_chars) {
        content.extend(chars);
        assert!(state.append("session", 7, 2, &content));
    }
    assert_eq!(content, delta);
    let work = state.work();
    assert_eq!(work.full_message_clones, 0);
    assert_eq!(work.full_content_hashes, 0);
    assert_eq!(work.full_content_parses, 0);
    assert_eq!(work.height_index_rebuilds, 0);
}

#[test]
fn stream_render_reparses_mutable_tail_only() {
    let mut state = StreamRenderState::default();
    let mut content = "stable paragraph\n\n".repeat(2_000);
    state.begin("session", 1, 0, &content);
    content.push_str("```rust\nfn main() {");
    assert!(state.append("session", 1, 0, &content));
    assert!(state.stable_prefix_bytes() > 0);
    assert!(state.mutable_tail().starts_with("```rust"));
    assert!(state.mutable_tail().len() <= 16 * 1024);
}

#[test]
fn stream_render_drains_before_completion() {
    let mut state = StreamRenderState::default();
    state.begin("session", 1, 0, "answer");
    assert!(state.complete("session", 1, "answer"));
    assert_eq!(state.work().canonical_parses, 1);
    assert!(state.mutable_tail().is_empty());
}

#[test]
fn stream_render_handles_markdown_think_tools_and_unicode() {
    let content =
        "完成段落。\n<think>推理\n```rust\nlet 名字 = 1;\n```\ntool read\n{\"status\":\"running\"}";
    let mut state = StreamRenderState::default();
    state.begin("session", 2, 1, content);
    assert!(state.mutable_tail().contains("<think>"));
    assert!(state.mutable_tail().contains("名字"));
}

#[test]
fn stream_render_rejects_stale_generation() {
    let mut state = StreamRenderState::default();
    state.begin("session", 3, 0, "current");
    assert!(!state.append("session", 2, 0, "stale"));
    assert_eq!(state.revision(), 0);
}

#[test]
fn stream_render_complete_does_not_discard_a_full_render_cache_parse() {
    crate::performance::reset();
    let content = "段落内容\n".repeat(400);
    let mut state = StreamRenderState::default();
    state.begin("session", 9, 0, &content);
    assert!(state.complete("session", 9, &content));
    assert_eq!(state.work().canonical_parses, 1);
    let perf = crate::performance::snapshot();
    assert_eq!(perf.full_content_parses, 0);
    assert_eq!(perf.full_content_hashes, 0);
}

#[test]
fn update_streaming_render_cache_preserves_closed_blocks_and_tracks_visible_text() {
    use crate::message_view::ParsedChatBlock;
    use crate::message_view::render_cache::{
        resolve_visible_text_and_copy_hash, update_streaming_render_cache_entry,
    };

    let mut state = StreamRenderState::default();
    let mut content = String::new();
    let mut entry = None;
    state.begin("session", 4, 0, "");

    let deltas = [
        "<think>先分析一下",
        "</think>\n第一段说明。\n",
        "tool bash\n{\"input\":\"pwd\",\"status\":\"completed\",\"output\":\"/tmp\"}\n",
        "继续流式输出正文",
        "的尾部内容。",
    ];
    for delta in deltas {
        content.push_str(delta);
        assert!(state.append_delta("session", 4, 0, delta));
        if let Some(created) = update_streaming_render_cache_entry(entry.as_mut(), &content, &state)
        {
            entry = Some(created);
        }
    }

    let entry = entry.expect("streaming render cache entry");
    assert!(entry.has_special_blocks);
    assert!(matches!(entry.blocks.first(), Some(ParsedChatBlock::Think { open: false, .. })));
    assert!(entry.blocks.iter().any(|block| matches!(block, ParsedChatBlock::Tool { .. })));
    assert!(entry.display_text.contains("第一段说明。"));
    assert!(entry.display_text.contains("继续流式输出正文的尾部内容。"));
    assert!(!entry.display_text.contains("先分析一下"));

    let (visible, copy_hash) =
        resolve_visible_text_and_copy_hash(None, None, &content, entry.content_hash, &entry);
    assert!(matches!(visible, std::borrow::Cow::Borrowed(_)));
    assert!(visible.contains("第一段说明。"));
    assert!(visible.contains("继续流式输出正文的尾部内容。"));
    assert_eq!(Some(copy_hash), entry.copy_content_hash);
}
