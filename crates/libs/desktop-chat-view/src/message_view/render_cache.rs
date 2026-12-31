use std::borrow::Cow;

use super::ParsedChatBlock;
use crate::render_cache as models;

use super::cache_text_support::{
    normalize_display_text, strip_internal_tool_trace, truncate_chars,
};
use super::cache_tools::{is_explore_tool, tool_identity_from_raw, tool_name_from_raw};
use super::parse::{RenderBlock, borrowed_blocks, hash_chat_content, owned_blocks_from_raw};
use super::text::estimate_text_height;
use super::tool_summaries::{
    collect_tool_card_source, collect_tool_card_texts, count_code_blocks, normalized_visible_text,
    summarize_explore_semantics,
};

const LARGE_MESSAGE_RAW_CHARS: usize = 12_000;
pub use crate::render_cache::RevisionRenderKey;
const LARGE_MESSAGE_VISIBLE_CHARS: usize = 8_000;
const LARGE_MESSAGE_BLOCKS: usize = 12;
const LARGE_MESSAGE_LINES: usize = 220;
const LARGE_MESSAGE_TOOL_BLOCKS: usize = 10;
const LARGE_MESSAGE_CODE_BLOCKS: usize = 6;
const FOLD_PREVIEW_CHARS: usize = 2400;
const FOLDABLE_VISIBLE_CHARS: usize = 6000;
const FOLDABLE_TOTAL_CHARS: usize = 9000;
const FOLDABLE_BLOCKS: usize = 18;
const STREAM_FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const STREAM_FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(STREAM_FNV_PRIME);
    }
    hash
}

fn non_zero_hash(hash: u64) -> u64 {
    if hash == 0 { 1 } else { hash }
}

fn ends_with_partial_block_marker(slice: &str) -> bool {
    const MARKERS: [&str; 4] = ["<think", "</think", "[reasoning]", "tool "];
    let tail_start = slice.floor_char_boundary(slice.len().saturating_sub(16));
    let tail = &slice[tail_start..];
    for marker in MARKERS {
        for len in 1..marker.len() {
            if tail.ends_with(&marker[..len]) {
                return true;
            }
        }
    }
    if let Some(lt) = tail.rfind('<')
        && !tail[lt..].contains('>')
        && (tail[lt..].starts_with("<think") || tail[lt..].starts_with("</think"))
    {
        return true;
    }
    let last_line = slice.rsplit('\n').next().unwrap_or("");
    last_line.trim_start().starts_with("tool ")
}

fn has_cross_boundary_acp_merge(
    existing_metadata: &[Option<models::ToolBlockRenderMetadata>],
    new_blocks: &[ParsedChatBlock],
) -> bool {
    new_blocks.iter().any(|block| {
        let ParsedChatBlock::Tool { raw } = block else {
            return false;
        };
        let Some(identity) = tool_identity_from_raw(raw) else {
            return false;
        };
        identity.starts_with("acp:")
            && existing_metadata.iter().any(|meta| {
                meta.as_ref().and_then(|item| item.identity.as_deref()) == Some(identity.as_str())
            })
    })
}

struct StreamingAccum<'a> {
    explore_items: &'a mut Vec<String>,
    group_idx: &'a mut usize,
    explore_group_force_running: &'a mut bool,
    has_special_blocks: &'a mut bool,
    expanded_height: &'a mut f32,
    tool_block_count: &'a mut usize,
    code_fence_count: &'a mut usize,
    last_block_had_special_text: &'a mut bool,
    visible_text: &'a mut String,
    tool_cards_changed: &'a mut bool,
}

fn apply_streaming_blocks(
    entry: &mut models::ChatRenderCacheEntry,
    blocks: Vec<ParsedChatBlock>,
    show_reasoning_summary: bool,
    acc: &mut StreamingAccum<'_>,
) {
    for block in blocks {
        match block {
            ParsedChatBlock::Think { content, open } => {
                *acc.has_special_blocks = true;
                if *acc.last_block_had_special_text
                    && let Some(last_special) = entry.special_text_blocks.last_mut()
                {
                    let trimmed_len = last_special.trim_end().len();
                    last_special.truncate(trimmed_len);
                }
                *acc.last_block_had_special_text = false;
                if show_reasoning_summary {
                    if open {
                        *acc.explore_group_force_running = true;
                    }
                    flush_explore_summaries(
                        &mut entry.explore_summary_text_blocks,
                        acc.explore_items,
                        *acc.group_idx,
                        *acc.explore_group_force_running,
                    );
                    *acc.explore_group_force_running = open;
                    *acc.group_idx = acc.group_idx.saturating_add(1);
                    let normalized = normalize_display_text(content.trim());
                    *acc.expanded_height +=
                        estimate_text_height(normalized.as_ref()).min(160.0) + 44.0;
                }
                entry.blocks.push(ParsedChatBlock::Think { content, open });
                entry.tool_block_metadata.push(None);
            }
            ParsedChatBlock::Tool { raw } => {
                *acc.has_special_blocks = true;
                if *acc.last_block_had_special_text
                    && let Some(last_special) = entry.special_text_blocks.last_mut()
                {
                    let trimmed_len = last_special.trim_end().len();
                    last_special.truncate(trimmed_len);
                }
                *acc.last_block_had_special_text = false;
                *acc.tool_block_count = acc.tool_block_count.saturating_add(1);
                let metadata = models::ToolBlockRenderMetadata {
                    name: tool_name_from_raw(&raw),
                    identity: tool_identity_from_raw(&raw),
                };
                if metadata.name.as_deref().is_some_and(is_explore_tool) {
                    acc.explore_items.push(raw.clone());
                    *acc.expanded_height += 28.0;
                } else {
                    flush_explore_summaries(
                        &mut entry.explore_summary_text_blocks,
                        acc.explore_items,
                        *acc.group_idx,
                        *acc.explore_group_force_running,
                    );
                    *acc.explore_group_force_running = false;
                    *acc.group_idx = acc.group_idx.saturating_add(1);
                    *acc.expanded_height += 72.0;
                    if let Some(source) = collect_tool_card_source(&raw) {
                        entry.tool_card_text_blocks.push(source);
                        *acc.tool_cards_changed = true;
                    }
                }
                entry.blocks.push(ParsedChatBlock::Tool { raw });
                entry.tool_block_metadata.push(Some(metadata));
            }
            ParsedChatBlock::Text { content } => {
                acc.visible_text.push_str(&content);
                *acc.code_fence_count =
                    acc.code_fence_count.saturating_add(content.match_indices("```").count());

                let stripped = strip_internal_tool_trace(&content);
                let normalized_chunk = normalize_display_text(stripped.as_ref());
                let chunk_str = normalized_chunk.as_ref();
                if entry.display_text.is_empty() {
                    let trimmed = chunk_str.trim_start();
                    if !trimmed.is_empty() {
                        entry.display_text.push_str(trimmed);
                    }
                } else if !chunk_str.is_empty() {
                    entry.display_text.push_str(chunk_str);
                }

                if let Some(ParsedChatBlock::Text { content: existing_raw }) =
                    entry.blocks.last_mut()
                {
                    existing_raw.push_str(&content);
                    if *acc.last_block_had_special_text {
                        if let Some(last_special) = entry.special_text_blocks.last_mut() {
                            last_special.push_str(chunk_str);
                            *acc.expanded_height += estimate_text_height(chunk_str);
                        }
                    } else {
                        let trimmed = chunk_str.trim_start();
                        if !trimmed.trim().is_empty() {
                            flush_explore_summaries(
                                &mut entry.explore_summary_text_blocks,
                                acc.explore_items,
                                *acc.group_idx,
                                *acc.explore_group_force_running,
                            );
                            *acc.explore_group_force_running = false;
                            *acc.group_idx = acc.group_idx.saturating_add(1);
                            *acc.expanded_height += estimate_text_height(trimmed) + 28.0;
                            entry.special_text_blocks.push(trimmed.to_owned());
                            *acc.last_block_had_special_text = true;
                        }
                    }
                } else {
                    entry.blocks.push(ParsedChatBlock::Text { content });
                    entry.tool_block_metadata.push(None);
                    let trimmed = chunk_str.trim_start();
                    if !trimmed.trim().is_empty() {
                        flush_explore_summaries(
                            &mut entry.explore_summary_text_blocks,
                            acc.explore_items,
                            *acc.group_idx,
                            *acc.explore_group_force_running,
                        );
                        *acc.explore_group_force_running = false;
                        *acc.group_idx = acc.group_idx.saturating_add(1);
                        *acc.expanded_height += estimate_text_height(trimmed) + 28.0;
                        entry.special_text_blocks.push(trimmed.to_owned());
                        *acc.last_block_had_special_text = true;
                    } else {
                        *acc.last_block_had_special_text = false;
                    }
                }
            }
        }
    }
}

fn initial_streaming_state() -> models::StreamingCacheState {
    models::StreamingCacheState {
        stable_expanded_height: 40.0,
        stable_raw_hash: STREAM_FNV_OFFSET_BASIS,
        stable_visible_hash: STREAM_FNV_OFFSET_BASIS,
        ..models::StreamingCacheState::default()
    }
}

fn rebuild_streaming_entry_canonical(
    entry: &mut models::ChatRenderCacheEntry,
    full_content: &str,
    show_reasoning_summary: bool,
) {
    let (_, visible_text, _) = super::think::split_think(full_content);
    let copy_hash = non_zero_hash(fnv1a_update(STREAM_FNV_OFFSET_BASIS, visible_text.as_bytes()));
    let mut rebuilt =
        build_render_cache_entry(full_content, &visible_text, copy_hash, show_reasoning_summary);
    rebuilt.content_hash =
        non_zero_hash(fnv1a_update(STREAM_FNV_OFFSET_BASIS, full_content.as_bytes()));
    rebuilt.streaming = Some(models::StreamingCacheState {
        raw_len: full_content.len(),
        stable_expanded_height: 40.0,
        stable_raw_hash: STREAM_FNV_OFFSET_BASIS,
        stable_visible_hash: STREAM_FNV_OFFSET_BASIS,
        visible_text,
        ..models::StreamingCacheState::default()
    });
    *entry = rebuilt;
}

fn apply_streaming_update(
    entry: &mut models::ChatRenderCacheEntry,
    full_content: &str,
    stream_state: &crate::stream_render::StreamRenderState,
    show_reasoning_summary: bool,
) {
    let target_stable = full_content
        .floor_char_boundary(stream_state.stable_prefix_bytes().min(full_content.len()));
    let reusable = entry.show_reasoning_summary == show_reasoning_summary
        && entry.streaming.as_ref().is_some_and(|state| {
            state.stable_prefix_bytes <= target_stable
                && state.raw_len <= full_content.len()
                && (state.stable_prefix_bytes == 0
                    || full_content.is_char_boundary(state.stable_prefix_bytes))
        });

    if !reusable {
        *entry = models::ChatRenderCacheEntry {
            show_reasoning_summary,
            streaming: Some(initial_streaming_state()),
            ..models::ChatRenderCacheEntry::default()
        };
    }

    let mut state = entry.streaming.take().unwrap_or_else(initial_streaming_state);

    // O(1) rollback of the previous unstabilized tail window back to the stable checkpoint.
    entry.blocks.truncate(state.stable_block_count);
    if let Some(len) = state.stable_last_text_block_len
        && let Some(ParsedChatBlock::Text { content }) = entry.blocks.last_mut()
    {
        content.truncate(len);
    }
    entry.tool_block_metadata.truncate(state.stable_block_count);
    entry.special_text_blocks.truncate(state.stable_special_text_count);
    if let Some(len) = state.stable_last_special_text_len
        && let Some(last) = entry.special_text_blocks.last_mut()
    {
        last.truncate(len);
    }
    entry.tool_card_text_blocks.truncate(state.stable_tool_card_count);
    entry.explore_summary_text_blocks.truncate(state.stable_explore_summary_count);
    entry.display_text.truncate(state.stable_display_len);
    state.visible_text.truncate(state.stable_visible_len);

    let mut tool_cards_changed = false;

    // Advance the stable prefix checkpoint incrementally when the newly stabilized slice is closed.
    if target_stable > state.stable_prefix_bytes {
        let commit_candidate = &full_content[state.stable_prefix_bytes..target_stable];
        if !ends_with_partial_block_marker(commit_candidate) {
            let commit_blocks = owned_blocks_from_raw(commit_candidate);
            let has_open_think = commit_blocks
                .iter()
                .any(|block| matches!(block, ParsedChatBlock::Think { open: true, .. }));
            if !has_open_think {
                if has_cross_boundary_acp_merge(&entry.tool_block_metadata, &commit_blocks) {
                    rebuild_streaming_entry_canonical(entry, full_content, show_reasoning_summary);
                    return;
                }
                let prev_visible_len = state.visible_text.len();
                let mut acc = StreamingAccum {
                    explore_items: &mut state.stable_trailing_explore_items,
                    group_idx: &mut state.stable_group_idx,
                    explore_group_force_running: &mut state.stable_explore_force_running,
                    has_special_blocks: &mut state.stable_has_special_blocks,
                    expanded_height: &mut state.stable_expanded_height,
                    tool_block_count: &mut state.stable_tool_block_count,
                    code_fence_count: &mut state.stable_code_fence_count,
                    last_block_had_special_text: &mut state.stable_last_block_had_special_text,
                    visible_text: &mut state.visible_text,
                    tool_cards_changed: &mut tool_cards_changed,
                };
                apply_streaming_blocks(entry, commit_blocks, show_reasoning_summary, &mut acc);

                state.stable_prefix_bytes = target_stable;
                state.stable_raw_hash =
                    fnv1a_update(state.stable_raw_hash, commit_candidate.as_bytes());
                state.stable_raw_lines = state.stable_raw_lines.saturating_add(
                    commit_candidate.as_bytes().iter().filter(|&&b| b == b'\n').count(),
                );
                state.stable_visible_hash = fnv1a_update(
                    state.stable_visible_hash,
                    state.visible_text[prev_visible_len..].as_bytes(),
                );
                state.stable_block_count = entry.blocks.len();
                state.stable_last_text_block_len = match entry.blocks.last() {
                    Some(ParsedChatBlock::Text { content }) => Some(content.len()),
                    _ => None,
                };
                state.stable_special_text_count = entry.special_text_blocks.len();
                state.stable_last_special_text_len = if state.stable_last_block_had_special_text {
                    entry.special_text_blocks.last().map(String::len)
                } else {
                    None
                };
                state.stable_tool_card_count = entry.tool_card_text_blocks.len();
                state.stable_explore_summary_count = entry.explore_summary_text_blocks.len();
                state.stable_display_len = entry.display_text.len();
                state.stable_visible_len = state.visible_text.len();
            }
        }
    }

    // Parse only the bounded active mutable tail after `state.stable_prefix_bytes`.
    let tail = &full_content[state.stable_prefix_bytes..];
    let tail_blocks = owned_blocks_from_raw(tail);
    if has_cross_boundary_acp_merge(&entry.tool_block_metadata, &tail_blocks) {
        rebuild_streaming_entry_canonical(entry, full_content, show_reasoning_summary);
        return;
    }

    let mut explore_items = state.stable_trailing_explore_items.clone();
    let mut group_idx = state.stable_group_idx;
    let mut explore_group_force_running = state.stable_explore_force_running;
    let mut has_special_blocks = state.stable_has_special_blocks;
    let mut expanded_height = state.stable_expanded_height;
    let mut tool_block_count = state.stable_tool_block_count;
    let mut code_fence_count = state.stable_code_fence_count;
    let mut last_block_had_special_text = state.stable_last_block_had_special_text;

    {
        let mut acc = StreamingAccum {
            explore_items: &mut explore_items,
            group_idx: &mut group_idx,
            explore_group_force_running: &mut explore_group_force_running,
            has_special_blocks: &mut has_special_blocks,
            expanded_height: &mut expanded_height,
            tool_block_count: &mut tool_block_count,
            code_fence_count: &mut code_fence_count,
            last_block_had_special_text: &mut last_block_had_special_text,
            visible_text: &mut state.visible_text,
            tool_cards_changed: &mut tool_cards_changed,
        };
        apply_streaming_blocks(entry, tail_blocks, show_reasoning_summary, &mut acc);
    }

    flush_explore_summaries(
        &mut entry.explore_summary_text_blocks,
        &mut explore_items,
        group_idx,
        explore_group_force_running,
    );

    // Trim trailing whitespace only within the active tail slice to preserve checkpoint offsets.
    if entry.display_text.len() > state.stable_display_len {
        let tail_trimmed_len = entry.display_text[state.stable_display_len..].trim_end().len();
        entry.display_text.truncate(state.stable_display_len + tail_trimmed_len);
    }
    if last_block_had_special_text && let Some(last_special) = entry.special_text_blocks.last_mut()
    {
        let base_len = state.stable_last_special_text_len.unwrap_or(0).min(last_special.len());
        let tail_trimmed_len = last_special[base_len..].trim_end().len();
        last_special.truncate(base_len + tail_trimmed_len);
    }

    if entry.display_text.is_empty() && !entry.tool_card_text_blocks.is_empty() {
        entry.display_text = entry
            .tool_card_text_blocks
            .iter()
            .flat_map(|source| {
                source.render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
            })
            .find(|text| !text.trim().is_empty())
            .unwrap_or_default();
    }

    if state.stable_display_len < FOLD_PREVIEW_CHARS || entry.preview_text.is_empty() {
        if entry.display_text.len() > FOLD_PREVIEW_CHARS {
            entry.preview_text =
                truncate_chars(&entry.display_text, FOLD_PREVIEW_CHARS).to_string();
        } else {
            entry.preview_text.clone_from(&entry.display_text);
        }
    }

    if tool_cards_changed {
        entry.thread_rows = super::thread_card::thread_rows(&entry.tool_card_text_blocks);
    }

    let tail_lines = tail.as_bytes().iter().filter(|&&b| b == b'\n').count();
    let line_count = state
        .stable_raw_lines
        .saturating_add(tail_lines)
        .saturating_add(usize::from(!full_content.is_empty()));
    let code_block_count = code_fence_count / 2;

    entry.has_special_blocks = has_special_blocks;
    entry.show_reasoning_summary = show_reasoning_summary;
    entry.is_large_message = full_content.len() >= LARGE_MESSAGE_RAW_CHARS
        || entry.display_text.len() >= LARGE_MESSAGE_VISIBLE_CHARS
        || entry.blocks.len() >= LARGE_MESSAGE_BLOCKS
        || line_count >= LARGE_MESSAGE_LINES
        || tool_block_count >= LARGE_MESSAGE_TOOL_BLOCKS
        || code_block_count >= LARGE_MESSAGE_CODE_BLOCKS;
    entry.foldable = full_content.len() >= FOLDABLE_TOTAL_CHARS
        || entry.display_text.len() >= FOLDABLE_VISIBLE_CHARS
        || entry.blocks.len() >= FOLDABLE_BLOCKS
        || entry.is_large_message;
    entry.estimated_collapsed_height =
        (estimate_text_height(&entry.preview_text) + 96.0).clamp(88.0, 420.0);
    entry.estimated_expanded_height = expanded_height.max(entry.estimated_collapsed_height);

    let content_hash = non_zero_hash(fnv1a_update(state.stable_raw_hash, tail.as_bytes()));
    let copy_hash = non_zero_hash(fnv1a_update(
        state.stable_visible_hash,
        state.visible_text[state.stable_visible_len..].as_bytes(),
    ));
    entry.content_hash = content_hash;
    entry.copy_content_hash = Some(copy_hash);

    state.raw_len = full_content.len();
    entry.streaming = Some(state);
}

pub fn update_streaming_render_cache_entry(
    existing: Option<&mut models::ChatRenderCacheEntry>,
    full_content: &str,
    stream_state: &crate::stream_render::StreamRenderState,
) -> Option<models::ChatRenderCacheEntry> {
    let show_reasoning_summary =
        existing.as_deref().map_or(true, |entry| entry.show_reasoning_summary);
    update_streaming_render_cache_entry_with_options(
        existing,
        full_content,
        stream_state,
        show_reasoning_summary,
    )
}

pub fn update_streaming_render_cache_entry_with_options(
    existing: Option<&mut models::ChatRenderCacheEntry>,
    full_content: &str,
    stream_state: &crate::stream_render::StreamRenderState,
    show_reasoning_summary: bool,
) -> Option<models::ChatRenderCacheEntry> {
    match existing {
        Some(entry) => {
            apply_streaming_update(entry, full_content, stream_state, show_reasoning_summary);
            None
        }
        None => {
            let mut entry = models::ChatRenderCacheEntry {
                show_reasoning_summary,
                ..models::ChatRenderCacheEntry::default()
            };
            apply_streaming_update(&mut entry, full_content, stream_state, show_reasoning_summary);
            Some(entry)
        }
    }
}

fn flush_explore_summaries(
    out: &mut Vec<(usize, desktop_i18n::chat::ExploreCounts)>,
    items: &mut Vec<String>,
    group_idx: usize,
    force_running: bool,
) {
    if let Some(summary) =
        summarize_explore_semantics(items.iter().map(String::as_str), group_idx, force_running)
    {
        out.push(summary);
    }
    items.clear();
}

pub fn build_render_cache_entry(
    raw: &str,
    visible_for_copy: &str,
    copy_hash: u64,
    show_reasoning_summary: bool,
) -> models::ChatRenderCacheEntry {
    build_render_cache_entry_from_blocks(
        raw,
        owned_blocks_from_raw(raw),
        visible_for_copy,
        copy_hash,
        show_reasoning_summary,
    )
}

pub fn build_render_cache_entry_from_blocks(
    raw: &str,
    blocks: Vec<ParsedChatBlock>,
    visible_for_copy: &str,
    copy_hash: u64,
    show_reasoning_summary: bool,
) -> models::ChatRenderCacheEntry {
    #[cfg(test)]
    {
        crate::performance::record_full_content_parse(raw.len());
        crate::performance::record_full_content_hash(raw.len());
    }
    const FOLD_PREVIEW_CHARS: usize = 2400;
    const FOLDABLE_VISIBLE_CHARS: usize = 6000;
    const FOLDABLE_TOTAL_CHARS: usize = 9000;
    const FOLDABLE_BLOCKS: usize = 18;

    let tool_block_metadata = blocks
        .iter()
        .map(|block| match block {
            ParsedChatBlock::Tool { raw } => Some(models::ToolBlockRenderMetadata {
                name: tool_name_from_raw(raw),
                identity: tool_identity_from_raw(raw),
            }),
            _ => None,
        })
        .collect::<Vec<_>>();
    let has_special_blocks = blocks
        .iter()
        .any(|block| matches!(block, ParsedChatBlock::Think { .. } | ParsedChatBlock::Tool { .. }));

    let mut special_text_blocks = Vec::new();
    let mut tool_card_text_blocks = Vec::new();
    let mut explore_summary_text_blocks = Vec::new();
    let mut explore_items: Vec<String> = Vec::new();
    let mut group_idx = 0usize;
    let mut estimated_expanded_height = 40.0;
    let mut explore_group_force_running = false;

    for (block_idx, block) in borrowed_blocks(&blocks).enumerate() {
        match block {
            RenderBlock::Think { content, open } => {
                if show_reasoning_summary {
                    if open {
                        explore_group_force_running = true;
                    }
                    flush_explore_summaries(
                        &mut explore_summary_text_blocks,
                        &mut explore_items,
                        group_idx,
                        explore_group_force_running,
                    );
                    explore_group_force_running = open;
                    group_idx = group_idx.saturating_add(1);
                    let normalized = normalize_display_text(content.trim()).into_owned();
                    estimated_expanded_height +=
                        estimate_text_height(&normalized).min(160.0) + 44.0;
                }
            }
            RenderBlock::Tool { raw } => {
                if let Some(name) = tool_block_metadata
                    .get(block_idx)
                    .and_then(Option::as_ref)
                    .and_then(|metadata| metadata.name.as_deref())
                    && is_explore_tool(name)
                {
                    explore_items.push(raw.to_string());
                    estimated_expanded_height += 28.0;
                    continue;
                }

                flush_explore_summaries(
                    &mut explore_summary_text_blocks,
                    &mut explore_items,
                    group_idx,
                    explore_group_force_running,
                );
                explore_group_force_running = false;
                group_idx = group_idx.saturating_add(1);
                estimated_expanded_height += 72.0;

                if let Some(source) = collect_tool_card_source(raw) {
                    tool_card_text_blocks.push(source);
                }
            }
            RenderBlock::Text { content } => {
                let Some(normalized) = normalized_visible_text(content) else {
                    continue;
                };

                flush_explore_summaries(
                    &mut explore_summary_text_blocks,
                    &mut explore_items,
                    group_idx,
                    explore_group_force_running,
                );
                explore_group_force_running = false;
                group_idx = group_idx.saturating_add(1);
                estimated_expanded_height += estimate_text_height(&normalized) + 28.0;
                special_text_blocks.push(normalized);
            }
        }
    }

    flush_explore_summaries(
        &mut explore_summary_text_blocks,
        &mut explore_items,
        group_idx,
        explore_group_force_running,
    );

    let stripped_display =
        normalize_display_text(strip_internal_tool_trace(visible_for_copy).trim()).into_owned();
    let display_text = if stripped_display.is_empty() {
        tool_card_text_blocks
            .iter()
            .flat_map(|source| {
                source.render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
            })
            .find(|text| !text.trim().is_empty())
            .or_else(|| {
                blocks.iter().find_map(|block| match block {
                    ParsedChatBlock::Tool { raw } => collect_tool_card_texts(raw)
                        .and_then(|texts| texts.into_iter().find(|text| !text.trim().is_empty())),
                    _ => None,
                })
            })
            .unwrap_or_default()
    } else {
        stripped_display
    };
    let normalized_preview = display_text.clone();
    let preview_text = if normalized_preview.len() > FOLD_PREVIEW_CHARS {
        truncate_chars(&normalized_preview, FOLD_PREVIEW_CHARS).to_string()
    } else {
        normalized_preview.clone()
    };
    let line_count = raw.lines().count().max(normalized_preview.lines().count());
    let tool_block_count =
        blocks.iter().filter(|block| matches!(block, ParsedChatBlock::Tool { .. })).count();
    let code_block_count = count_code_blocks(&normalized_preview);
    let is_large_message = raw.len() >= LARGE_MESSAGE_RAW_CHARS
        || normalized_preview.len() >= LARGE_MESSAGE_VISIBLE_CHARS
        || blocks.len() >= LARGE_MESSAGE_BLOCKS
        || line_count >= LARGE_MESSAGE_LINES
        || tool_block_count >= LARGE_MESSAGE_TOOL_BLOCKS
        || code_block_count >= LARGE_MESSAGE_CODE_BLOCKS;
    let foldable = raw.len() >= FOLDABLE_TOTAL_CHARS
        || normalized_preview.len() >= FOLDABLE_VISIBLE_CHARS
        || blocks.len() >= FOLDABLE_BLOCKS
        || is_large_message;
    let estimated_collapsed_height =
        (estimate_text_height(&preview_text) + 96.0).clamp(88.0, 420.0);

    let content_hash = hash_chat_content(raw);

    models::ChatRenderCacheEntry {
        revision_key: None,
        content_hash,
        show_reasoning_summary,
        copy_content_hash: Some(copy_hash),
        blocks,
        tool_block_metadata,
        has_special_blocks,
        special_text_blocks,
        thread_rows: super::thread_card::thread_rows(&tool_card_text_blocks),
        tool_card_text_blocks,
        explore_summary_text_blocks,
        display_text,
        preview_text,
        foldable,
        is_large_message,
        estimated_collapsed_height,
        estimated_expanded_height: estimated_expanded_height.max(estimated_collapsed_height),
        streaming: None,
    }
}

pub fn resolve_visible_text_and_copy_hash<'a>(
    visible_text: Option<&'a str>,
    copy_hash: Option<u64>,
    content: &str,
    current_content_hash: u64,
    render_cache: &'a models::ChatRenderCacheEntry,
) -> (Cow<'a, str>, u64) {
    let cache_is_fresh = render_cache.content_hash == current_content_hash;

    if cache_is_fresh {
        if let (Some(visible_text), Some(copy_hash)) = (visible_text, copy_hash) {
            return (Cow::Borrowed(visible_text), copy_hash);
        }
        if let (Some(streaming), Some(copy_hash)) =
            (render_cache.streaming.as_ref(), render_cache.copy_content_hash)
        {
            return (Cow::Borrowed(streaming.visible_text.as_str()), copy_hash);
        }
    }

    let (_, visible_text, _) = super::think::split_think(content);
    #[cfg(test)]
    crate::performance::record_full_content_hash(visible_text.len());
    let copy_hash = hash_chat_content(&visible_text);
    (Cow::Owned(visible_text), copy_hash)
}

pub fn effective_assistant_render_cache<'a>(
    content: &str,
    current_content_hash: u64,
    render_cache: &'a models::ChatRenderCacheEntry,
    visible_for_copy: &str,
    copy_hash: u64,
    _is_streaming_assistant: bool,
    show_reasoning_summary: bool,
) -> Cow<'a, models::ChatRenderCacheEntry> {
    if render_cache.content_hash != current_content_hash
        || render_cache.show_reasoning_summary != show_reasoning_summary
    {
        Cow::Owned(build_render_cache_entry(
            content,
            visible_for_copy,
            copy_hash,
            show_reasoning_summary,
        ))
    } else {
        Cow::Borrowed(render_cache)
    }
}

pub fn assistant_render_blocks<'a>(
    content: &str,
    current_content_hash: u64,
    render_cache: &'a models::ChatRenderCacheEntry,
    _is_streaming_assistant: bool,
) -> (Cow<'a, [ParsedChatBlock]>, bool) {
    if render_cache.content_hash != current_content_hash {
        #[cfg(test)]
        crate::performance::record_full_content_parse(content.len());
        let blocks = owned_blocks_from_raw(content);
        let has_special_blocks =
            blocks.iter().any(|block| !matches!(block, ParsedChatBlock::Text { .. }));
        (Cow::Owned(blocks), has_special_blocks)
    } else {
        (Cow::Borrowed(render_cache.blocks.as_slice()), render_cache.has_special_blocks)
    }
}

/// Independent of the text cache. Permissions can change at the same run sequence.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct CollaborationKey {
    pub run: String,
    pub revision: u64,
    pub expanded: bool,
    pub stopping: bool,
    pub locale: u8,
}
