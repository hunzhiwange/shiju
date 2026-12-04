//! 聊天 UI 的预处理结果接纳与失效。
use super::*;

impl ChatUi<'_> {
    pub fn invalidate_chat_ui_state(&mut self) {
        self.clear_chat_ui_caches();
        self.chat_height_index.clear();
        self.chat_virtualizer.set_estimated_heights(&[]);
        self.rebuild_chat_message_estimated_heights();
    }

    pub fn invalidate_chat_ui_preserving_scroll(&mut self) {
        self.clear_chat_ui_caches();
        self.sync_chat_message_estimated_heights_len();
    }

    fn clear_chat_ui_caches(&mut self) {
        self.chat_render_cache.clear();
        self.chat_visible_text_cache.clear();
        self.chat_copy_hash_cache.clear();
        self.message_meta_texts.clear();
        self.user_question_markers.clear();
        (*self.user_question_indexed_chat_len) = 0;
        self.prepared_chat_ui_chunks.clear();
        self.preparing_chat_ui_chunks.clear();
        self.dirty_preparing_chat_ui_chunks.clear();
        (*self.last_visited_chat_ui_chunk_start) = None;
        (*self.pinned_chat_ui_chunk_start) = None;
        self.chat_message_expanded.clear();
        self.chat_message_measured_heights.clear();
        self.chat_message_editors.clear();
        self.chat_special_text_editors.clear();
        self.chat_markdown_blocks.clear();
        (*self.chat_markdown_selection) = None;
        self.chat_markdown_block_editors.clear();
        self.chat_tool_text_editors.clear();
        self.chat_think_editors.clear();
        self.chat_think_expanded.clear();
        self.chat_think_collapsed.clear();
        (*self.chat_think_hovered_idx) = None;
        self.chat_tool_file_expanded.clear();
        (*self.chat_tool_file_hovered) = None;
        self.chat_tool_expanded.clear();
        (*self.chat_tool_hovered_idx) = None;
        self.chat_explore_expanded.clear();
        self.chat_explore_summary_animations.clear();
        (*self.tool_detail_dialog) = None;
        self.chat_think_scroll_ids.clear();
        (*self.chat_reset_menu_idx) = None;
    }
}

impl ChatUi<'_> {
    pub fn apply_prepared_chat_ui_phase(&mut self, phase: PreparedChatUiPhase) {
        let chunk = match phase {
            PreparedChatUiPhase::Base(chunk) | PreparedChatUiPhase::Chunk(chunk) => chunk,
            PreparedChatUiPhase::Message(message) => {
                self.apply_prepared_chat_ui_message(message);
                return;
            }
        };

        let PreparedChatUiChunk {
            chunk_start_idx,
            chunk_end_idx,
            render_cache,
            visible_texts,
            copy_hashes,
            message_editor_texts,
        } = chunk;

        let chunk_end_idx = chunk_end_idx.min(self.chat.len());

        self.preparing_chat_ui_chunks.remove(&chunk_start_idx);
        self.dirty_preparing_chat_ui_chunks.remove(&chunk_start_idx);
        if self.chat_visible_text_cache.len() < self.chat.len() {
            self.chat_visible_text_cache.resize(self.chat.len(), None);
        }
        if self.chat_copy_hash_cache.len() < self.chat.len() {
            self.chat_copy_hash_cache.resize(self.chat.len(), None);
        }
        if self.chat_message_editors.len() < self.chat.len() {
            self.chat_message_editors.resize_with(self.chat.len(), text_editor::Content::new);
        }
        let chunk_range = chunk_start_idx..chunk_end_idx;
        let entries: Vec<_> = chunk_range
            .clone()
            .map(|idx| {
                let expected_hash =
                    crate::message_view::parse::hash_chat_content(&self.chat[idx].content);
                let incoming =
                    render_cache.get(&idx).filter(|entry| entry.content_hash == expected_hash);
                let cached_is_fresh = self
                    .chat_render_cache
                    .get(&idx)
                    .is_some_and(|entry| entry.content_hash == expected_hash);
                (incoming, cached_is_fresh)
            })
            .collect();
        // A late chunk can contain an older copy of a reply already finalized locally.
        let keep_editor = |idx: usize| {
            !chunk_range.contains(&idx) || {
                let (incoming, cached_is_fresh) = entries[idx - chunk_start_idx];
                incoming.is_none() && cached_is_fresh
            }
        };
        let keep_markdown = |idx: usize| {
            !chunk_range.contains(&idx) || entries[idx - chunk_start_idx].1
        };
        self.chat_special_text_editors.retain(|key, _| keep_editor((*key >> 32) as usize));
        self.chat_tool_text_editors.retain(|key, _| keep_editor((*key >> 64) as usize));
        self.chat_think_editors.retain(|key, _| keep_editor((*key >> 32) as usize));
        self.chat_markdown_blocks.retain(|key, _| keep_markdown((*key >> 32) as usize));
        self.chat_markdown_block_editors.retain(|key, _| keep_markdown((*key >> 64) as usize));

        let mut is_chunk_fresh = true;
        for (idx, (incoming, cached_is_fresh)) in chunk_range.zip(entries) {
            let Some(render_entry) = incoming else {
                if !cached_is_fresh {
                    is_chunk_fresh = false;
                    self.chat_render_cache.remove(&idx);
                    self.chat_message_editors[idx] = text_editor::Content::new();
                    self.chat_explore_summary_animations
                        .retain(|key, _| (*key >> 64) as usize != idx);
                }
                continue;
            };

            let mut render_entry = render_entry.clone();
            render_entry.revision_key = revision_render_key(self, idx);
            self.chat_render_cache.insert(idx, render_entry.clone());
            sync_chat_aux_text_editors_for_message(self, idx, &render_entry);
            let offset = idx - chunk_start_idx;
            (*self.chat_visible_text_cache)[idx] = visible_texts.get(offset).cloned().flatten();
            (*self.chat_copy_hash_cache)[idx] = copy_hashes.get(offset).copied().flatten();
            self.chat_message_editors[idx] = message_editor_texts
                .get(offset)
                .and_then(Option::as_deref)
                .map(text_editor::Content::with_text)
                .unwrap_or_else(text_editor::Content::new);
        }

        if is_chunk_fresh {
            self.prepared_chat_ui_chunks.insert(chunk_start_idx);
        } else {
            self.prepared_chat_ui_chunks.remove(&chunk_start_idx);
        }

        self.chat_render_cache.retain(|idx, _| *idx < self.chat.len());
        self.chat_visible_text_cache.truncate(self.chat.len());
        self.chat_copy_hash_cache.truncate(self.chat.len());
        self.chat_message_editors.truncate(self.chat.len());
        self.chat_message_expanded.retain(|idx| *idx < self.chat.len());
        self.chat_message_measured_heights.retain(|idx, _| *idx < self.chat.len());
        self.refine_chat_message_estimated_heights(chunk_start_idx, chunk_end_idx);
        let (visible_start_idx, visible_end_idx) = self.visible_chat_message_window();
        self.prune_chat_ui_chunks(visible_start_idx, visible_end_idx);
        self.prune_chat_heavy_editor_caches(visible_start_idx, visible_end_idx);
    }
}

impl ChatUi<'_> {
    pub(super) fn apply_prepared_chat_ui_message(&mut self, prepared: PreparedChatUiMessage) {
        let PreparedChatUiMessage {
            message_idx,
            render_cache,
            visible_text,
            copy_hash,
            message_editor_text,
        } = prepared;
        let Some(message) = self.chat.get(message_idx) else {
            return;
        };
        let expected_hash =
            crate::message_view::parse::hash_chat_content(&message.content);
        if render_cache.content_hash != expected_hash {
            return;
        }

        if self.chat_visible_text_cache.len() < self.chat.len() {
            self.chat_visible_text_cache.resize(self.chat.len(), None);
        }
        if self.chat_copy_hash_cache.len() < self.chat.len() {
            self.chat_copy_hash_cache.resize(self.chat.len(), None);
        }
        if self.chat_message_editors.len() < self.chat.len() {
            self.chat_message_editors.resize_with(self.chat.len(), text_editor::Content::new);
        }

        self.chat_special_text_editors.retain(|key, _| (*key >> 32) as usize != message_idx);
        self.chat_tool_text_editors.retain(|key, _| (*key >> 64) as usize != message_idx);
        self.chat_think_editors.retain(|key, _| (*key >> 32) as usize != message_idx);

        let reuse_markdown_cache = self
            .chat_render_cache
            .get(&message_idx)
            .is_some_and(|cached| cached.content_hash == render_cache.content_hash);
        if !reuse_markdown_cache {
            self.chat_markdown_blocks.retain(|key, _| (*key >> 32) as usize != message_idx);
            self.chat_markdown_block_editors.retain(|key, _| (*key >> 64) as usize != message_idx);
        }
        let mut render_cache = render_cache;
        render_cache.revision_key = revision_render_key(self, message_idx);
        self.chat_render_cache.insert(message_idx, render_cache.clone());
        sync_chat_aux_text_editors_for_message(self, message_idx, &render_cache);
        (*self.chat_visible_text_cache)[message_idx] = Some(visible_text);
        (*self.chat_copy_hash_cache)[message_idx] = Some(copy_hash);
        (*self.chat_message_editors)[message_idx] = message_editor_text
            .as_deref()
            .map(text_editor::Content::with_text)
            .unwrap_or_else(text_editor::Content::new);
        self.refine_chat_message_estimated_heights(message_idx, message_idx + 1);
    }
}
