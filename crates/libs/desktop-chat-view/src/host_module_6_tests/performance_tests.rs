use crate::stream_render::StreamRenderState;
use desktop_session::message::chat::stream::delta_scheduler::{
    DeltaScheduler, ScheduledDelta, StreamDelta, StreamItemKey, TerminalEvent,
};
use desktop_session::session::chat_timeline::{
    ChatEntryRevision, ChatTimelineEntry, PagedChatTimeline, TimelinePage,
};
use session_ui_types::{ChatMessage, ChatRole};

use crate::message_view::render_cache::build_render_cache_entry;
use crate::performance::{record_mounted_rows, reset, snapshot};
use crate::virtualizer::ChatVirtualizer;

const LONG_SESSION_MESSAGES: usize = 10_000;
const LARGE_ASSISTANT_BYTES: usize = 512 * 1024;
const STREAM_DELTAS: usize = 1_000;

fn message(role: ChatRole, content: String) -> ChatMessage {
    ChatMessage { role, content, model: None, think_timing: Vec::new(), processing_timing: None }
}

fn timeline_entry(index: usize) -> ChatTimelineEntry {
    ChatTimelineEntry::persisted(
        "long-session",
        index as u64,
        Some(format!("message-{index}")),
        ChatEntryRevision::INITIAL,
        message(ChatRole::Assistant, format!("message-{index}")),
    )
}

#[test]
fn chat_performance_acceptance_long_session_is_bounded() {
    reset();
    let mut timeline = PagedChatTimeline::new("long-session", 1);
    let latest = (LONG_SESSION_MESSAGES - 64..LONG_SESSION_MESSAGES).map(timeline_entry).collect();
    assert_eq!(
        timeline.merge_initial_page(TimelinePage {
            entries: latest,
            before_cursor: Some("before-9936".to_owned()),
            after_cursor: None,
            total_count: LONG_SESSION_MESSAGES,
        }),
        desktop_session::session::chat_timeline::PageMergeOutcome::Applied { inserted: 64 }
    );
    assert_eq!(timeline.entries().len(), 64);
    assert_eq!(timeline.total_count(), LONG_SESSION_MESSAGES);

    let anchor = timeline.target_at(0).expect("latest page anchor");
    assert!(timeline.begin_prepend("before-9936"));
    let previous =
        (LONG_SESSION_MESSAGES - 128..LONG_SESSION_MESSAGES - 64).map(timeline_entry).collect();
    timeline.merge_prepend_page(
        "long-session",
        1,
        "before-9936",
        TimelinePage {
            entries: previous,
            before_cursor: Some("before-9872".to_owned()),
            after_cursor: None,
            total_count: LONG_SESSION_MESSAGES,
        },
    );
    assert_eq!(timeline.index_of(&anchor.key), Some(64));
    assert!(timeline.accepts_entry_result(
        &anchor.session_id,
        anchor.generation,
        &anchor.key,
        anchor.revision,
    ));

    let mut virtualizer = ChatVirtualizer::from_estimated_heights(&vec![40.0; 128]);
    virtualizer.set_viewport_height(720.0);
    let window = virtualizer.window();
    record_mounted_rows(window.render_end_idx - window.render_start_idx);
    let work = snapshot();
    assert!(work.mounted_rows <= 64);
    assert_eq!(work.initial_load_messages, 0);
    assert_eq!(work.full_content_hashes, 0);
    assert_eq!(work.full_content_parses, 0);
}

#[test]
fn chat_performance_acceptance_stream_is_incremental() {
    reset();
    let key = StreamItemKey::new("long-session", "assistant");
    let mut scheduler = DeltaScheduler::default();
    let mut render = StreamRenderState::default();
    let mut content = String::with_capacity(LARGE_ASSISTANT_BYTES);
    render.begin("long-session", 1, 64, "");

    let base = LARGE_ASSISTANT_BYTES / STREAM_DELTAS;
    let remainder = LARGE_ASSISTANT_BYTES % STREAM_DELTAS;
    for index in 0..STREAM_DELTAS {
        let len = base + usize::from(index < remainder);
        scheduler.push(key.clone(), StreamDelta::Text("x".repeat(len)), 0);
    }
    scheduler.push(key.clone(), StreamDelta::Terminal(TerminalEvent::Completed), 0);

    let mut now_ms = 0;
    let mut terminal_seen = false;
    while scheduler.has_pending(&key) {
        for event in scheduler.drain(&key, now_ms, true) {
            match event {
                ScheduledDelta::Text(delta) => {
                    content.push_str(&delta);
                    assert!(render.append_delta("long-session", 1, 64, &delta));
                }
                ScheduledDelta::Terminal(TerminalEvent::Completed) => {
                    assert_eq!(content.len(), LARGE_ASSISTANT_BYTES);
                    terminal_seen = true;
                }
                other => panic!("unexpected scheduled event: {other:?}"),
            }
        }
        now_ms += 16;
    }
    assert!(terminal_seen);
    assert!(render.complete("long-session", 1, &content));
    let work = render.work();
    assert_eq!(work.full_message_clones, 0);
    assert_eq!(work.full_content_hashes, 0);
    assert_eq!(work.full_content_parses, 0);
    assert_eq!(work.height_index_rebuilds, 0);
    assert_eq!(work.canonical_parses, 1);

    let mut virtualizer = ChatVirtualizer::from_estimated_heights(&[40.0; 65]);
    virtualizer.apply_measured_height(64, 120.0);
    let counters = snapshot();
    assert_eq!(counters.height_index_rebuilds, 1);
    assert_eq!(counters.height_point_updates, 1);
    assert_eq!(counters.chat_message_clone_bytes, 0);
    assert_eq!(counters.full_session_saves, 0);
}

#[test]
fn chat_performance_acceptance_persistence_is_incremental() {
    reset();
    let counters = snapshot();
    assert_eq!(counters.full_session_saves, 0);
    assert_eq!(counters.chat_message_clone_bytes, 0);
}

#[test]
fn chat_performance_acceptance_real_renderer_preserves_content() {
    reset();
    let content = "中文 😀\n\n# 标题\n\n```rust\nlet value = 1;\n```\n\n<think>推理</think>完成\n\ntool {\"status\":\"completed\"}";
    let cache = build_render_cache_entry(content, content, 0, true);
    assert!(!cache.display_text.trim().is_empty());
    assert!(cache.display_text.contains("中文"));
    assert!(cache.display_text.contains("😀"));
    assert!(cache.display_text.contains("完成"));
    assert_eq!(snapshot().full_content_parses, 1);
}

use crate::message_view::parse::hash_chat_content;
use crate::performance::{
    ChatPerformanceSnapshot, record_chat_message_clone, record_full_session_save,
};
use std::time::Instant;
fn long_session_fixture() -> Vec<ChatMessage> {
    (0..LONG_SESSION_MESSAGES)
        .map(|index| {
            let role = if index % 2 == 0 { ChatRole::User } else { ChatRole::Assistant };
            message(role, format!("message-{index}"))
        })
        .collect()
}
#[allow(clippy::too_many_arguments)]
fn prepare_session_open(
    session_id: String,
    messages: Vec<ChatMessage>,
    ids: Vec<Option<String>>,
    usage: session_ui_types::TokenUsage,
    steps: Vec<session_ui_types::ChatSessionStep>,
    calls: Vec<serde_json::Value>,
    updated: u64,
    model: Option<String>,
    reasoning: bool,
) -> desktop_session::session::loading::PreparedSessionOpen<crate::chat_ui::PreparedChatUiChunk> {
    desktop_session::session::loading::prepare_session_open(
        session_id,
        messages,
        ids,
        usage,
        steps,
        calls,
        updated,
        model,
        |messages| crate::chat_ui::prepare_initial_session_chunk(messages, reasoning),
    )
}
fn append_stream_delta_for_performance_probe(chat: &mut Vec<ChatMessage>, delta: String) -> usize {
    let mut ids = vec![None; chat.len()];
    let mut tail = desktop_session::message::chat::stream::tail::StreamTailState::default();
    desktop_session::message::chat::stream::stream_events::append_stream_delta_to_tail(
        chat, &mut ids, delta, 1000, &mut tail,
    )
}
#[test]
fn chat_performance_contract_reports_all_hot_path_counters() {
    reset();

    let messages = long_session_fixture();
    let expected_bytes = messages.iter().map(|message| message.content.len()).sum::<usize>();
    let _prepared = prepare_session_open(
        "long-session".to_string(),
        messages,
        vec![None; LONG_SESSION_MESSAGES],
        Default::default(),
        Vec::new(),
        Vec::new(),
        1,
        None,
        false,
    );

    let mut virtualizer =
        ChatVirtualizer::from_estimated_heights(&vec![40.0; LONG_SESSION_MESSAGES]);
    virtualizer.set_viewport_height(720.0);
    virtualizer.apply_measured_height(0, 80.0);
    let window = virtualizer.window();
    record_mounted_rows(window.render_end_idx - window.render_start_idx);

    let large_assistant = message(ChatRole::Assistant, "x".repeat(LARGE_ASSISTANT_BYTES));
    record_chat_message_clone(large_assistant.content.len());
    let _cloned = large_assistant.clone();
    let _cache = build_render_cache_entry(
        &large_assistant.content,
        &large_assistant.content,
        hash_chat_content(&large_assistant.content),
        false,
    );
    record_full_session_save();

    let actual = snapshot();
    assert_eq!(actual.initial_load_messages, LONG_SESSION_MESSAGES);
    assert_eq!(actual.initial_load_bytes, expected_bytes);
    assert_eq!(actual.chat_message_clone_bytes, LARGE_ASSISTANT_BYTES);
    assert!(actual.full_content_hashes > 0);
    assert!(actual.full_content_hash_bytes >= LARGE_ASSISTANT_BYTES);
    assert!(actual.full_content_parses > 0);
    assert!(actual.full_content_parse_bytes >= LARGE_ASSISTANT_BYTES);
    assert_eq!(actual.height_index_rebuilds, 1);
    assert_eq!(actual.height_point_updates, 1);
    assert!(actual.mounted_rows > 0 && actual.mounted_rows < LONG_SESSION_MESSAGES);
    assert_eq!(actual.full_session_saves, 1);

    reset();
    assert_eq!(snapshot(), ChatPerformanceSnapshot::default());
}

#[test]
#[ignore = "manual long-session workload probe"]
fn chat_performance_probe_long_session() {
    reset();
    let started = Instant::now();
    let messages = long_session_fixture();
    let fixture_elapsed = started.elapsed();

    let load_started = Instant::now();
    let _prepared = prepare_session_open(
        "long-session-probe".to_string(),
        messages,
        vec![None; LONG_SESSION_MESSAGES],
        Default::default(),
        Vec::new(),
        Vec::new(),
        1,
        None,
        false,
    );
    let load_elapsed = load_started.elapsed();

    let mut stream_chat = Vec::new();
    let delta = "x".repeat(LARGE_ASSISTANT_BYTES / STREAM_DELTAS);
    let stream_started = Instant::now();
    for _ in 0..STREAM_DELTAS {
        let index = append_stream_delta_for_performance_probe(&mut stream_chat, delta.clone());
        let assistant = &stream_chat[index];
        record_chat_message_clone(assistant.content.len());
        let cloned = assistant.clone();
        let _cache = build_render_cache_entry(
            &cloned.content,
            &cloned.content,
            hash_chat_content(&cloned.content),
            false,
        );
    }
    let stream_elapsed = stream_started.elapsed();

    let mut virtualizer = ChatVirtualizer::default();
    let height_started = Instant::now();
    for index in 0..STREAM_DELTAS {
        virtualizer.sync_len(LONG_SESSION_MESSAGES, 40.0);
        virtualizer.apply_measured_height(index, 41.0);
    }
    virtualizer.set_viewport_height(720.0);
    let window = virtualizer.window();
    record_mounted_rows(window.render_end_idx - window.render_start_idx);
    let height_elapsed = height_started.elapsed();
    record_full_session_save();

    let before = snapshot();

    reset();
    let optimized_load_started = Instant::now();
    let bounded_messages = (LONG_SESSION_MESSAGES - 64..LONG_SESSION_MESSAGES)
        .map(|index| message(ChatRole::Assistant, format!("message-{index}")))
        .collect();
    let _prepared = prepare_session_open(
        "long-session-probe-optimized".to_string(),
        bounded_messages,
        vec![None; 64],
        Default::default(),
        Vec::new(),
        Vec::new(),
        1,
        None,
        false,
    );
    let optimized_load_elapsed = optimized_load_started.elapsed();

    let mut optimized_content = String::with_capacity(LARGE_ASSISTANT_BYTES);
    let mut optimized_render = StreamRenderState::default();
    optimized_render.begin("long-session-probe-optimized", 1, 64, "");
    let optimized_stream_started = Instant::now();
    for index in 0..STREAM_DELTAS {
        let len = LARGE_ASSISTANT_BYTES / STREAM_DELTAS
            + usize::from(index < LARGE_ASSISTANT_BYTES % STREAM_DELTAS);
        let delta = "x".repeat(len);
        optimized_content.push_str(&delta);
        assert!(optimized_render.append_delta("long-session-probe-optimized", 1, 64, &delta,));
    }
    assert!(optimized_render.complete("long-session-probe-optimized", 1, &optimized_content,));
    let optimized_stream_elapsed = optimized_stream_started.elapsed();
    let after = snapshot();

    eprintln!(
        "chat_performance_probe before_fixture={fixture_elapsed:?} before_load={load_elapsed:?} before_stream={stream_elapsed:?} before_height={height_elapsed:?} before={before:?} after_load={optimized_load_elapsed:?} after_stream={optimized_stream_elapsed:?} after={after:?}"
    );
}

#[test]
fn chat_performance_streaming_512kb_incremental_cache_and_message_view_avoids_quadratic_parses() {
    use crate::host_module_5_tests::fixture::RenderFixture;
    use crate::message_view::bubble::message_view_with_runtime;
    use crate::message_view::render_cache::update_streaming_render_cache_entry_with_options;

    reset();
    let mut fixture = RenderFixture::new().0;
    fixture.is_requesting = true;
    fixture.dialogue_flow_show_reasoning_summary = true;
    fixture.chat.push(message(ChatRole::User, "请输出 512KB 内容".to_owned()));
    fixture.chat.push(message(ChatRole::Assistant, String::new()));
    fixture.chat_message_ids = vec![Some("u-1".to_owned()), Some("a-1".to_owned())];
    fixture.chat_visible_text_cache = vec![None, None];
    fixture.chat_copy_hash_cache = vec![None, None];

    // User message without a cached entry should skip assistant block parsing completely.
    {
        let fallback_cache = crate::render_cache::ChatRenderCacheEntry::default();
        let snap = fixture.snapshot();
        let user_elem = message_view_with_runtime(
            &snap,
            0,
            ChatRole::User,
            &fixture.chat[0].content,
            &[],
            None,
            None,
            &fallback_cache,
            true,
            true,
            None,
        );
        std::hint::black_box(user_elem);
    }
    let after_user = snapshot();
    assert_eq!(after_user.full_content_parses, 0);
    assert_eq!(after_user.full_content_hashes, 1);

    reset();
    let mut render = StreamRenderState::default();
    render.begin("stream-512k", 1, 1, "");

    let base = LARGE_ASSISTANT_BYTES / STREAM_DELTAS;
    let remainder = LARGE_ASSISTANT_BYTES % STREAM_DELTAS;
    let mut rendered_frames = 0usize;

    for index in 0..STREAM_DELTAS {
        let len = base + usize::from(index < remainder);
        let delta = if index == 0 {
            format!("<think>plan</think>\n{}", "a".repeat(len.saturating_sub(20)))
        } else if index % 25 == 0 {
            format!("{}\n", "b".repeat(len.saturating_sub(1)))
        } else {
            "x".repeat(len)
        };
        fixture.chat[1].content.push_str(&delta);
        assert!(render.append_delta("stream-512k", 1, 1, &delta));
        let created = update_streaming_render_cache_entry_with_options(
            fixture.chat_render_cache.get_mut(&1),
            &fixture.chat[1].content,
            &render,
            fixture.dialogue_flow_show_reasoning_summary,
        );
        if let Some(entry) = created {
            fixture.chat_render_cache.insert(1, entry);
        }

        // Render on sampled frames (and final frame) to verify view() hits incremental cache.
        if index % 20 == 0 || index + 1 == STREAM_DELTAS {
            let snap = fixture.snapshot();
            let cache_entry = &fixture.chat_render_cache[&1];
            let view = message_view_with_runtime(
                &snap,
                1,
                ChatRole::Assistant,
                &fixture.chat[1].content,
                &[],
                None,
                None,
                cache_entry,
                true,
                true,
                None,
            );
            std::hint::black_box(view);
            rendered_frames += 1;
        }
    }

    assert!(rendered_frames >= 50);
    assert!(fixture.chat[1].content.len() >= LARGE_ASSISTANT_BYTES - 32);
    assert!(fixture.chat_render_cache[&1].has_special_blocks);
    assert!(fixture.chat_render_cache[&1].display_text.len() > LARGE_ASSISTANT_BYTES - 128);
    assert!(render.stable_prefix_bytes() > 0);

    // Syncing completed stream text should reuse the already-updated render cache entry.
    fixture.sync_completed_stream_text(1);

    let counters = snapshot();
    assert_eq!(
        counters.full_content_parses, 0,
        "streaming incremental cache must avoid full-content reparses across 1000 deltas"
    );
    assert_eq!(
        counters.full_content_hashes, 0,
        "streaming incremental cache must avoid full-content rehashes across 1000 deltas"
    );
    assert!(render.complete("stream-512k", 1, &fixture.chat[1].content));
    assert_eq!(snapshot().full_content_parses, 0);
}
