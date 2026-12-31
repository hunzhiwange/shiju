use desktop_editor::components::input_mention_highlighter::{file_mention, is_mention_char};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap, VecDeque};
use std::sync::Arc;

pub const SHARED_FILE_SEARCH_INDEX_MAX_ENTRIES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSearchResult {
    pub path: String,
    pub is_dir: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedPath {
    pub path: String,
    pub is_dir: bool,
}
#[derive(Debug)]
struct PreparedEntry {
    result: FileSearchResult,
    normalized_path: String,
}

#[derive(Debug, Clone)]
pub struct FileSearchIndex {
    entries: Arc<[PreparedEntry]>,
}

impl Default for FileSearchIndex {
    fn default() -> Self {
        Self { entries: Arc::from(Vec::new()) }
    }
}

impl FileSearchIndex {
    pub fn new(files: &[String]) -> Self {
        let mut directories = BTreeSet::new();
        let mut entries = Vec::with_capacity(files.len());
        for path in files {
            let mut normalized = path.replace('\\', "/");
            let mut parts = normalized.split('/').filter(|part| !part.is_empty()).peekable();
            let mut prefix = String::new();
            while let Some(part) = parts.next() {
                if parts.peek().is_none() {
                    break;
                }
                prefix.push_str(part);
                prefix.push('/');
                if !directories.contains(prefix.as_str()) {
                    directories.insert(prefix.clone());
                }
            }
            normalized.make_ascii_lowercase();
            entries.push(PreparedEntry {
                result: FileSearchResult { path: path.clone(), is_dir: false },
                normalized_path: normalized,
            });
        }
        entries.extend(directories.into_iter().map(|path| PreparedEntry {
            normalized_path: path.to_ascii_lowercase(),
            result: FileSearchResult { path, is_dir: true },
        }));
        entries.sort_unstable_by(|a, b| {
            a.result.is_dir.cmp(&b.result.is_dir).then_with(|| a.result.path.cmp(&b.result.path))
        });
        Self { entries: Arc::from(entries) }
    }

    pub fn shared(files: &[String]) -> Arc<Self> {
        Arc::new(Self::new(files))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<FileSearchResult> {
        if limit == 0 {
            return Vec::new();
        }
        if query.is_empty() {
            return self.entries.iter().take(limit).map(|entry| entry.result.clone()).collect();
        }

        if limit >= self.entries.len() {
            let mut ranked = self
                .entries
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| {
                    let score = normalized_file_match_score(&entry.normalized_path, query)?;
                    Some((Reverse(score), index))
                })
                .collect::<Vec<_>>();
            ranked.sort_unstable();
            return ranked
                .into_iter()
                .map(|(_, index)| self.entries[index].result.clone())
                .collect();
        }

        let mut top = BinaryHeap::<(Reverse<i64>, usize)>::with_capacity(limit);
        for (index, entry) in self.entries.iter().enumerate() {
            let Some(score) = normalized_file_match_score(&entry.normalized_path, query) else {
                continue;
            };
            let candidate = (Reverse(score), index);
            if top.len() < limit {
                top.push(candidate);
            } else if let Some(mut worst) = top.peek_mut()
                && candidate < *worst
            {
                *worst = candidate;
            }
        }
        top.into_sorted_vec()
            .into_iter()
            .map(|(_, index)| self.entries[index].result.clone())
            .collect()
    }

    pub fn search_substring_paths(&self, query: &str, limit: usize) -> Vec<String> {
        if limit == 0 {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|entry| !entry.result.is_dir)
            .filter(|entry| contains_path_ascii_case_insensitive(&entry.normalized_path, query))
            .take(limit)
            .map(|entry| entry.result.path.clone())
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct SharedFileSearchIndexCache {
    max_entries: usize,
    entries: HashMap<(Option<String>, u64), Arc<FileSearchIndex>>,
    lru: VecDeque<(Option<String>, u64)>,
}

impl Default for SharedFileSearchIndexCache {
    fn default() -> Self {
        Self::with_capacity(SHARED_FILE_SEARCH_INDEX_MAX_ENTRIES)
    }
}

impl SharedFileSearchIndexCache {
    pub fn with_capacity(max_entries: usize) -> Self {
        Self { max_entries: max_entries.max(1), entries: HashMap::new(), lru: VecDeque::new() }
    }

    pub fn get(
        &mut self,
        project_path: Option<&str>,
        revision: u64,
    ) -> Option<Arc<FileSearchIndex>> {
        let key = (project_path.map(str::to_owned), revision);
        let index = self.entries.get(&key).map(Arc::clone)?;
        self.touch(&key);
        Some(index)
    }

    pub fn get_or_build(
        &mut self,
        project_path: Option<&str>,
        revision: u64,
        files: &[String],
    ) -> Arc<FileSearchIndex> {
        let key = (project_path.map(str::to_owned), revision);
        if let Some(index) = self.entries.get(&key).map(Arc::clone) {
            self.touch(&key);
            return index;
        }
        let built = FileSearchIndex::shared(files);
        self.entries.insert(key.clone(), Arc::clone(&built));
        self.touch(&key);
        while self.entries.len() > self.max_entries {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
        built
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru.clear();
    }

    fn touch(&mut self, key: &(Option<String>, u64)) {
        self.lru.retain(|existing| existing != key);
        self.lru.push_back(key.clone());
    }
}

pub fn build_ranked_file_search_entries(files: &[String], query: &str) -> Vec<FileSearchResult> {
    FileSearchIndex::new(files).search(query, usize::MAX)
}

pub fn format_drop_mentions(
    project_root: Option<&str>,
    dropped_paths: &[DroppedPath],
    dropped_position: Option<(usize, usize)>,
) -> Vec<String> {
    let mention_position = if dropped_paths.len() == 1 { dropped_position } else { None };
    dropped_paths
        .iter()
        .map(|entry| {
            format_drop_mention_path(project_root, &entry.path, entry.is_dir, mention_position)
        })
        .collect()
}

fn format_drop_mention_path(
    project_root: Option<&str>,
    file_path: &str,
    is_dir: bool,
    position: Option<(usize, usize)>,
) -> String {
    let normalized = if let Some(project_root) = project_root
        && let Ok(rel_path) = std::path::Path::new(file_path).strip_prefix(project_root)
    {
        rel_path.to_string_lossy().replace('\\', "/")
    } else {
        file_path.replace('\\', "/")
    };
    let mention_path =
        if is_dir && !normalized.ends_with('/') { format!("{normalized}/") } else { normalized };

    match position {
        Some((line, col)) if !is_dir => format!("{mention_path}:{line}:{col}"),
        _ => mention_path,
    }
}

pub fn join_drop_mentions(mentions: &[String]) -> String {
    mentions.iter().map(|mention| format!("{} ", file_mention(mention))).collect()
}

pub fn normalized_lower_path(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

#[inline]
fn fold_ascii_path_byte(byte: u8) -> u8 {
    if byte == b'\\' { b'/' } else { byte.to_ascii_lowercase() }
}

/// Zero-allocation ASCII case-insensitive substring check across UTF-8 strings.
pub fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return true;
    }
    let haystack = haystack.as_bytes();
    if haystack.len() < needle.len() {
        return false;
    }
    let first = needle[0].to_ascii_lowercase();
    let limit = haystack.len() - needle.len();
    for start in 0..=limit {
        if haystack[start].to_ascii_lowercase() != first {
            continue;
        }
        let mut matched = true;
        for offset in 1..needle.len() {
            if haystack[start + offset].to_ascii_lowercase() != needle[offset].to_ascii_lowercase()
            {
                matched = false;
                break;
            }
        }
        if matched {
            return true;
        }
    }
    false
}

/// Zero-allocation ASCII case-insensitive and path-separator-folding substring check.
pub fn contains_path_ascii_case_insensitive(path: &str, query: &str) -> bool {
    let needle = query.as_bytes();
    if needle.is_empty() {
        return true;
    }
    let haystack = path.as_bytes();
    if haystack.len() < needle.len() {
        return false;
    }
    let first = fold_ascii_path_byte(needle[0]);
    let limit = haystack.len() - needle.len();
    for start in 0..=limit {
        if fold_ascii_path_byte(haystack[start]) != first {
            continue;
        }
        let mut matched = true;
        for offset in 1..needle.len() {
            if fold_ascii_path_byte(haystack[start + offset])
                != fold_ascii_path_byte(needle[offset])
            {
                matched = false;
                break;
            }
        }
        if matched {
            return true;
        }
    }
    false
}

fn fuzzy_subsequence_score_folded_ascii(candidate: &[u8], query: &[u8]) -> Option<i64> {
    let mut cursor = 0usize;
    let mut score = 0i64;
    let mut previous_byte: Option<u8> = None;
    let mut previous_match: Option<usize> = None;

    for &query_byte in query {
        let index = loop {
            if cursor >= candidate.len() {
                return None;
            }
            let idx = cursor;
            let folded = fold_ascii_path_byte(candidate[cursor]);
            cursor += 1;
            if folded == query_byte {
                break idx;
            }
            previous_byte = Some(folded);
        };
        score += 10;

        if let Some(previous) = previous_match {
            if index == previous + 1 {
                score += 8;
            } else {
                score -= (index - previous - 1).min(8) as i64;
            }
        }

        if index == 0 {
            score += 15;
        } else if matches!(previous_byte, Some(b'/' | b'_' | b'-' | b'.' | b' ')) {
            score += 5;
        }

        previous_byte = Some(query_byte);
        previous_match = Some(index);
    }

    Some(score)
}

fn eq_folded_ascii(candidate: &[u8], query: &[u8]) -> bool {
    candidate.len() == query.len()
        && candidate.iter().zip(query.iter()).all(|(&c, &q)| fold_ascii_path_byte(c) == q)
}

fn starts_with_folded_ascii(candidate: &[u8], query: &[u8]) -> bool {
    candidate.len() >= query.len()
        && candidate.iter().zip(query.iter()).all(|(&c, &q)| fold_ascii_path_byte(c) == q)
}

fn find_folded_ascii(candidate: &[u8], query: &[u8]) -> Option<usize> {
    if query.is_empty() {
        return Some(0);
    }
    if candidate.len() < query.len() {
        return None;
    }
    let first = query[0];
    let limit = candidate.len() - query.len();
    for start in 0..=limit {
        if fold_ascii_path_byte(candidate[start]) != first {
            continue;
        }
        let mut matched = true;
        for offset in 1..query.len() {
            if fold_ascii_path_byte(candidate[start + offset]) != query[offset] {
                matched = false;
                break;
            }
        }
        if matched {
            return Some(start);
        }
    }
    None
}

pub fn fuzzy_subsequence_score(candidate: &str, query: &str) -> Option<i64> {
    if candidate.is_ascii() && query.is_ascii() {
        let cb = candidate.as_bytes();
        let mut cursor = 0usize;
        let mut score = 0i64;
        let mut previous_byte: Option<u8> = None;
        let mut previous_match: Option<usize> = None;

        for &qb in query.as_bytes() {
            let index = loop {
                if cursor >= cb.len() {
                    return None;
                }
                let idx = cursor;
                let byte = cb[cursor];
                cursor += 1;
                if byte == qb {
                    break idx;
                }
                previous_byte = Some(byte);
            };
            score += 10;

            if let Some(previous) = previous_match {
                if index == previous + 1 {
                    score += 8;
                } else {
                    score -= (index - previous - 1).min(8) as i64;
                }
            }

            if index == 0 {
                score += 15;
            } else if matches!(previous_byte, Some(b'/' | b'_' | b'-' | b'.' | b' ')) {
                score += 5;
            }

            previous_byte = Some(qb);
            previous_match = Some(index);
        }

        return Some(score);
    }

    let mut candidate = candidate.chars().enumerate();
    let mut score = 0i64;
    let mut previous_char = None;
    let mut previous_match: Option<usize> = None;

    for query_char in query.chars() {
        let index = loop {
            let (index, candidate_char) = candidate.next()?;
            if candidate_char == query_char {
                break index;
            }
            previous_char = Some(candidate_char);
        };
        score += 10;

        if let Some(previous) = previous_match {
            if index == previous + 1 {
                score += 8;
            } else {
                score -= (index - previous - 1).min(8) as i64;
            }
        }

        if index == 0 {
            score += 15;
        } else if matches!(previous_char, Some('/' | '_' | '-' | '.' | ' ')) {
            score += 5;
        }

        previous_char = Some(query_char);
        previous_match = Some(index);
    }

    Some(score)
}

pub fn file_match_score(path: &str, query: &str) -> Option<i64> {
    if query.is_empty() {
        return Some(0);
    }
    if path.is_ascii() && query.is_ascii() {
        let pb = path.as_bytes();
        let qb = query.as_bytes();
        let full_subseq = fuzzy_subsequence_score_folded_ascii(pb, qb)?;
        let file_name = match pb.iter().rposition(|&b| b == b'/' || b == b'\\') {
            Some(pos) => &pb[pos + 1..],
            None => pb,
        };
        let name_subseq =
            fuzzy_subsequence_score_folded_ascii(file_name, qb).unwrap_or(i64::MIN / 2);
        let mut score = full_subseq.max(name_subseq.saturating_add(120));

        if eq_folded_ascii(pb, qb) {
            score += 2200;
        }
        if eq_folded_ascii(file_name, qb) {
            score += 2000;
        }
        if starts_with_folded_ascii(file_name, qb) {
            score += 800;
        }
        if let Some(pos) = find_folded_ascii(file_name, qb) {
            score += 600 - (pos as i64).min(200);
        }
        if starts_with_folded_ascii(pb, qb) {
            score += 400;
        }
        if let Some(pos) = find_folded_ascii(pb, qb) {
            score += 280 - (pos as i64).min(200);
        }
        return Some(score);
    }
    normalized_file_match_score(&normalized_lower_path(path), query)
}

fn normalized_file_match_score(normalized: &str, query: &str) -> Option<i64> {
    let full_subseq = fuzzy_subsequence_score(normalized, query)?;
    let file_name = normalized.rsplit('/').next().unwrap_or(normalized);
    let name_subseq = fuzzy_subsequence_score(file_name, query).unwrap_or(i64::MIN / 2);
    let mut score = full_subseq.max(name_subseq.saturating_add(120));

    if normalized == query {
        score += 2200;
    }
    if file_name == query {
        score += 2000;
    }
    if file_name.starts_with(query) {
        score += 800;
    }
    if let Some(pos) = file_name.find(query) {
        score += 600 - (pos as i64).min(200);
    }
    if normalized.starts_with(query) {
        score += 400;
    }
    if let Some(pos) = normalized.find(query) {
        score += 280 - (pos as i64).min(200);
    }

    Some(score)
}

pub fn is_file_search_char(c: char) -> bool {
    is_mention_char(c)
}

pub fn trailing_token(text: &str) -> &str {
    text.rsplit(char::is_whitespace).next().unwrap_or_default()
}

pub fn active_file_search_query(text: &str) -> Option<&str> {
    let token = trailing_token(text);
    let at_index = token.rfind('@')?;
    let query = &token[at_index + 1..];
    query.chars().all(is_file_search_char).then_some(query)
}

pub fn replace_or_append_file_mention(text: &str, mention_with_at: &str) -> String {
    let token = trailing_token(text);
    let token_start = text.len().saturating_sub(token.len());
    let mention_with_space = format!("{} ", mention_with_at);

    if let Some(at_index) = token.rfind('@') {
        let query = &token[at_index + 1..];
        if query.chars().all(is_file_search_char) {
            let replace_start = token_start + at_index;
            let mut new_text = text.to_string();
            new_text.replace_range(replace_start.., &mention_with_space);
            return new_text;
        }
    }

    if token.starts_with('@') && token[1..].chars().all(is_file_search_char) {
        let mut new_text = text.to_string();
        new_text.replace_range(token_start.., &mention_with_space);
        return new_text;
    }

    let mut new_text = text.to_string();
    if !new_text.is_empty() && !new_text.ends_with(' ') {
        new_text.push(' ');
    }
    new_text.push_str(&mention_with_space);
    new_text
}
pub fn normalize_file_search_query(query: &str) -> String {
    query.trim().replace('\\', "/").to_ascii_lowercase()
}

/// Replace the token under the caret, including the untyped suffix after a cursor move.
pub fn mention_token(
    draft: &session_ui_types::CollaborationDraft,
) -> Option<std::ops::Range<usize>> {
    let selection = draft.selection_chars();
    if !selection.is_empty() {
        return None;
    }
    let caret = draft.char_to_byte(selection.start)?;
    let body = draft.body();
    let prefix = &body[..caret];
    let query = active_file_search_query(prefix)?;
    let start = caret - query.len() - 1;
    let end = caret
        + body[caret..]
            .chars()
            .take_while(|c| is_file_search_char(*c))
            .map(char::len_utf8)
            .sum::<usize>();
    (!draft.mentions().iter().any(|m| m.start < end && start < m.end)).then_some(start..end)
}

pub fn path_token(root: Option<&str>, path: &str) -> String {
    let relative = root
        .and_then(|root| std::path::Path::new(path).strip_prefix(root).ok())
        .and_then(|p| p.to_str())
        .unwrap_or(path)
        .replace('\\', "/");
    format!("{} ", file_mention(&relative))
}
