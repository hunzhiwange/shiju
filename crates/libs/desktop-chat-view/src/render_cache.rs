use crate::message_view::ParsedChatBlock;
use desktop_session::timeline_identity::{ChatEntryKey, ChatEntryRevision};

#[derive(Debug, Clone, Default)]
pub struct StreamingCacheState {
    pub stable_prefix_bytes: usize,
    pub raw_len: usize,
    pub stable_block_count: usize,
    pub stable_last_text_block_len: Option<usize>,
    pub stable_special_text_count: usize,
    pub stable_last_special_text_len: Option<usize>,
    pub stable_last_block_had_special_text: bool,
    pub stable_tool_card_count: usize,
    pub stable_explore_summary_count: usize,
    pub stable_trailing_explore_items: Vec<String>,
    pub stable_group_idx: usize,
    pub stable_explore_force_running: bool,
    pub stable_has_special_blocks: bool,
    pub stable_expanded_height: f32,
    pub stable_display_len: usize,
    pub stable_visible_len: usize,
    pub stable_raw_lines: usize,
    pub stable_tool_block_count: usize,
    pub stable_code_fence_count: usize,
    pub stable_raw_hash: u64,
    pub stable_visible_hash: u64,
    pub visible_text: String,
}

#[derive(Debug, Clone, Default)]
pub struct ChatRenderCacheEntry {
    pub revision_key: Option<RevisionRenderKey>,
    pub content_hash: u64,
    pub show_reasoning_summary: bool,
    pub copy_content_hash: Option<u64>,
    pub blocks: Vec<ParsedChatBlock>,
    pub tool_block_metadata: Vec<Option<ToolBlockRenderMetadata>>,
    pub has_special_blocks: bool,
    pub special_text_blocks: Vec<String>,
    pub thread_rows: Vec<desktop_chat_tools::threads::ThreadRow>,
    pub tool_card_text_blocks: Vec<ToolCardTextSource>,
    pub explore_summary_text_blocks: Vec<(usize, desktop_i18n::chat::ExploreCounts)>,
    pub display_text: String,
    pub preview_text: String,
    pub foldable: bool,
    pub is_large_message: bool,
    pub estimated_collapsed_height: f32,
    pub estimated_expanded_height: f32,
    pub streaming: Option<StreamingCacheState>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolBlockRenderMetadata {
    pub name: Option<String>,
    pub identity: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ToolCardTextSource {
    pub tool_name: String,
    pub value: serde_json::Value,
}

const RENDER_WIDTH_BUCKET_PX: f32 = 32.0;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionRenderKey {
    entry_key: ChatEntryKey,
    revision: ChatEntryRevision,
    width_bucket: u32,
    dark_theme: bool,
    show_reasoning_summary: bool,
}

impl RevisionRenderKey {
    pub fn new(
        entry_key: ChatEntryKey,
        revision: ChatEntryRevision,
        width: f32,
        dark_theme: bool,
        show_reasoning_summary: bool,
    ) -> Self {
        Self {
            entry_key,
            revision,
            width_bucket: width_bucket(width),
            dark_theme,
            show_reasoning_summary,
        }
    }

    pub fn matches_key(&self, other: &Self) -> bool {
        self == other
    }
}

fn width_bucket(width: f32) -> u32 {
    (width.max(0.0) / RENDER_WIDTH_BUCKET_PX).floor() as u32
}

#[cfg(test)]
#[path = "render_cache_tests.rs"]
mod render_cache_tests;
