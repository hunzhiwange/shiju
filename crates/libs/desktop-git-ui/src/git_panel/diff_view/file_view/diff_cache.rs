use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};

use similar::{ChangeTag, DiffOp, TextDiff};

use crate::git_panel::utils::get_word_diff_ranges;

pub(crate) const MAX_CACHED_DIFF_FILES: usize = 32;
pub(crate) const DIFF_LINE_VIRTUALIZATION_THRESHOLD: usize = 120;
pub(crate) const DIFF_VIRTUAL_ROW_HEIGHT_PX: f32 = 22.0;
pub(crate) const DIFF_VIRTUAL_OVERSCAN_LINES: usize = 20;
const WORD_DIFF_MAX_LINE_LEN: usize = 512;
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[cfg(test)]
thread_local! {
    static FILE_DIFF_COMPUTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static CUSTOM_DIFF_COMPUTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static WORD_DIFF_COMPUTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_diff_cache_stats() {
    FILE_DIFF_COMPUTES.with(|counter| counter.set(0));
    CUSTOM_DIFF_COMPUTES.with(|counter| counter.set(0));
    WORD_DIFF_COMPUTES.with(|counter| counter.set(0));
}

#[cfg(test)]
pub(crate) fn file_diff_compute_count() -> usize {
    FILE_DIFF_COMPUTES.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn custom_diff_compute_count() -> usize {
    CUSTOM_DIFF_COMPUTES.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn word_diff_compute_count() -> usize {
    WORD_DIFF_COMPUTES.with(std::cell::Cell::get)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ContentFingerprint {
    len: usize,
    hash_a: u64,
    hash_b: u64,
}

impl ContentFingerprint {
    fn of(content: &str) -> Self {
        let mut default_hasher = std::collections::hash_map::DefaultHasher::new();
        content.hash(&mut default_hasher);
        let hash_a = default_hasher.finish();

        let mut fnv = FNV_OFFSET_BASIS;
        for &byte in content.as_bytes() {
            fnv ^= u64::from(byte);
            fnv = fnv.wrapping_mul(FNV_PRIME);
        }

        Self { len: content.len(), hash_a, hash_b: fnv }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DiffCacheKey {
    file_path: String,
    old_fp: ContentFingerprint,
    new_fp: ContentFingerprint,
}

impl DiffCacheKey {
    fn new(file_path: &str, old_content: &str, new_content: &str) -> Self {
        Self {
            file_path: file_path.to_owned(),
            old_fp: ContentFingerprint::of(old_content),
            new_fp: ContentFingerprint::of(new_content),
        }
    }
}

pub(crate) type WordDiffRanges = (Vec<Range<usize>>, Vec<Range<usize>>);
pub(crate) type WordDiffMap = HashMap<(usize, usize), WordDiffRanges>;

#[derive(Debug, Clone)]
pub(crate) struct CachedFileDiff {
    pub(crate) grouped_ops: Vec<Vec<DiffOp>>,
    pub(crate) changed_old_lines: HashSet<usize>,
    pub(crate) changed_new_lines: HashSet<usize>,
    pub(crate) word_diffs: WordDiffMap,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedCustomLine {
    pub(crate) tag: ChangeTag,
    pub(crate) old_idx: Option<usize>,
    pub(crate) new_idx: Option<usize>,
    pub(crate) text: String,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedCustomTextDiff {
    pub(crate) lines: Vec<CachedCustomLine>,
    pub(crate) insertions: usize,
    pub(crate) deletions: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DiffVirtualWindow {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) top_spacer_px: f32,
    pub(crate) bottom_spacer_px: f32,
}

pub(crate) fn compute_diff_line_virtual_window(
    total_lines: usize,
    scroll_offset_y: f32,
    viewport_h: f32,
) -> DiffVirtualWindow {
    if total_lines <= DIFF_LINE_VIRTUALIZATION_THRESHOLD {
        return DiffVirtualWindow {
            start: 0,
            end: total_lines,
            top_spacer_px: 0.0,
            bottom_spacer_px: 0.0,
        };
    }

    let effective_viewport = if viewport_h > 0.0 { viewport_h } else { 720.0 };
    let total_height = total_lines as f32 * DIFF_VIRTUAL_ROW_HEIGHT_PX;
    let max_scroll = (total_height - effective_viewport).max(0.0);
    let scroll_top = scroll_offset_y.clamp(0.0, 1.0) * max_scroll;
    let visible_start = (scroll_top / DIFF_VIRTUAL_ROW_HEIGHT_PX).floor() as usize;
    let visible_count = (effective_viewport / DIFF_VIRTUAL_ROW_HEIGHT_PX).ceil() as usize;

    let start = visible_start.saturating_sub(DIFF_VIRTUAL_OVERSCAN_LINES).min(total_lines);
    let end = visible_start
        .saturating_add(visible_count)
        .saturating_add(DIFF_VIRTUAL_OVERSCAN_LINES)
        .min(total_lines);
    let end = end.max(start.saturating_add(1)).min(total_lines);

    DiffVirtualWindow {
        start,
        end,
        top_spacer_px: start as f32 * DIFF_VIRTUAL_ROW_HEIGHT_PX,
        bottom_spacer_px: total_lines.saturating_sub(end) as f32 * DIFF_VIRTUAL_ROW_HEIGHT_PX,
    }
}

struct BoundedLruCache<V> {
    entries: HashMap<DiffCacheKey, Arc<V>>,
    order: VecDeque<DiffCacheKey>,
    capacity: usize,
}

impl<V> BoundedLruCache<V> {
    fn new(capacity: usize) -> Self {
        Self { entries: HashMap::new(), order: VecDeque::new(), capacity }
    }

    fn get(&mut self, key: &DiffCacheKey) -> Option<Arc<V>> {
        let value = Arc::clone(self.entries.get(key)?);
        if self.order.back() != Some(key) {
            if let Some(pos) = self.order.iter().position(|item| item == key) {
                self.order.remove(pos);
            }
            self.order.push_back(key.clone());
        }
        Some(value)
    }

    fn insert(&mut self, key: DiffCacheKey, value: Arc<V>) {
        if self.entries.contains_key(&key) {
            if let Some(pos) = self.order.iter().position(|item| item == &key) {
                self.order.remove(pos);
            }
        } else if self.entries.len() >= self.capacity
            && let Some(evicted) = self.order.pop_front()
        {
            self.entries.remove(&evicted);
        }
        self.entries.insert(key.clone(), value);
        self.order.push_back(key);
    }
}

fn file_diff_cache() -> &'static Mutex<BoundedLruCache<CachedFileDiff>> {
    static CACHE: OnceLock<Mutex<BoundedLruCache<CachedFileDiff>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BoundedLruCache::new(MAX_CACHED_DIFF_FILES)))
}

fn custom_diff_cache() -> &'static Mutex<BoundedLruCache<CachedCustomTextDiff>> {
    static CACHE: OnceLock<Mutex<BoundedLruCache<CachedCustomTextDiff>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BoundedLruCache::new(MAX_CACHED_DIFF_FILES)))
}

pub(crate) fn cached_file_diff(
    file_path: &str,
    old_content: &str,
    new_content: &str,
) -> Arc<CachedFileDiff> {
    let key = DiffCacheKey::new(file_path, old_content, new_content);
    if let Ok(mut cache) = file_diff_cache().lock()
        && let Some(hit) = cache.get(&key)
    {
        return hit;
    }

    #[cfg(test)]
    FILE_DIFF_COMPUTES.with(|counter| counter.set(counter.get().saturating_add(1)));

    let diff = TextDiff::from_lines(old_content, new_content);
    let grouped_ops = diff.grouped_ops(desktop_git::DIFF_CONTEXT);
    let (changed_old_lines, changed_new_lines) = super::changed_diff_line_sets(&grouped_ops);

    let old_lines: Vec<&str> = old_content.lines().collect();
    let new_lines: Vec<&str> = new_content.lines().collect();
    let mut word_diffs = HashMap::new();
    for group in &grouped_ops {
        for op in group {
            if let DiffOp::Replace { old_index, old_len, new_index, new_len } = op
                && old_len == new_len
            {
                for k in 0..*old_len {
                    let old_idx = old_index + k;
                    let new_idx = new_index + k;
                    let old_line = old_lines.get(old_idx).copied().unwrap_or("");
                    let new_line = new_lines.get(new_idx).copied().unwrap_or("");
                    if old_line != new_line
                        && old_line.len() <= WORD_DIFF_MAX_LINE_LEN
                        && new_line.len() <= WORD_DIFF_MAX_LINE_LEN
                    {
                        #[cfg(test)]
                        WORD_DIFF_COMPUTES
                            .with(|counter| counter.set(counter.get().saturating_add(1)));
                        word_diffs
                            .insert((old_idx, new_idx), get_word_diff_ranges(old_line, new_line));
                    }
                }
            }
        }
    }

    let entry =
        Arc::new(CachedFileDiff { grouped_ops, changed_old_lines, changed_new_lines, word_diffs });
    if let Ok(mut cache) = file_diff_cache().lock() {
        cache.insert(key, Arc::clone(&entry));
    }
    entry
}

pub(crate) fn cached_custom_text_diff(
    file_path: &str,
    old_content: &str,
    new_content: &str,
) -> Arc<CachedCustomTextDiff> {
    let key = DiffCacheKey::new(file_path, old_content, new_content);
    if let Ok(mut cache) = custom_diff_cache().lock()
        && let Some(hit) = cache.get(&key)
    {
        return hit;
    }

    #[cfg(test)]
    CUSTOM_DIFF_COMPUTES.with(|counter| counter.set(counter.get().saturating_add(1)));

    let diff = TextDiff::from_lines(old_content, new_content);
    let mut lines = Vec::new();
    let mut old_line = 0usize;
    let mut new_line = 0usize;
    let mut insertions = 0usize;
    let mut deletions = 0usize;

    for change in diff.iter_all_changes() {
        let tag = change.tag();
        match tag {
            ChangeTag::Insert => insertions = insertions.saturating_add(1),
            ChangeTag::Delete => deletions = deletions.saturating_add(1),
            ChangeTag::Equal => {}
        }
        let old_idx = (!matches!(tag, ChangeTag::Insert)).then_some(old_line);
        let new_idx = (!matches!(tag, ChangeTag::Delete)).then_some(new_line);
        let text = change.value().strip_suffix('\n').unwrap_or(change.value()).to_owned();
        lines.push(CachedCustomLine { tag, old_idx, new_idx, text });
        if old_idx.is_some() {
            old_line = old_line.saturating_add(1);
        }
        if new_idx.is_some() {
            new_line = new_line.saturating_add(1);
        }
    }

    let entry = Arc::new(CachedCustomTextDiff { lines, insertions, deletions });
    if let Ok(mut cache) = custom_diff_cache().lock() {
        cache.insert(key, Arc::clone(&entry));
    }
    entry
}
