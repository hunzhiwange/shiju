use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

const FILE_INDEX_LIMIT: usize = 300_000usize;
const FILE_INDEX_MAX_DEPTH: usize = 40usize;
const FILE_INDEX_CACHE_VERSION: u8 = 1;
#[cfg(not(target_arch = "wasm32"))]
const PARALLEL_SCAN_THRESHOLD: usize = 4;

const DEFAULT_IGNORE_PATTERNS: [&str; 11] = [
    ".git/",
    "target/",
    "node_modules/",
    "dist/",
    "build/",
    "coverage/",
    ".cache/",
    ".next/",
    "out/",
    ".idea/",
    ".vscode/",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct FileMtime {
    secs: u64,
    nanos: u32,
}

impl FileMtime {
    #[cfg(not(target_arch = "wasm32"))]
    fn from_system_time(time: SystemTime) -> Option<Self> {
        let duration = time.duration_since(UNIX_EPOCH).ok()?;
        Some(Self { secs: duration.as_secs(), nanos: duration.subsec_nanos() })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CacheFileStamp {
    mtime: Option<FileMtime>,
    len: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    ctime: i64,
    #[cfg(unix)]
    ctime_nsec: i64,
}

impl CacheFileStamp {
    fn from_metadata(meta: &std::fs::Metadata) -> Self {
        #[cfg(target_arch = "wasm32")]
        let mtime = None;
        #[cfg(not(target_arch = "wasm32"))]
        let mtime = meta.modified().ok().and_then(FileMtime::from_system_time);

        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Self {
                mtime,
                len: meta.len(),
                ino: meta.ino(),
                ctime: meta.ctime(),
                ctime_nsec: meta.ctime_nsec(),
            }
        }
        #[cfg(not(unix))]
        {
            Self { mtime, len: meta.len() }
        }
    }
}

struct LoadedCacheHandoff {
    cache_path: PathBuf,
    root: String,
    stamp: CacheFileStamp,
    cache: FileIndexCache,
}

static LOADED_CACHE_HANDOFF: Mutex<Option<LoadedCacheHandoff>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DirEntry {
    path: String,
    mtime: Option<FileMtime>,
    files: Vec<String>,
    subdirs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FileIndexCache {
    version: u8,
    root: String,
    root_mtime: Option<FileMtime>,
    gitignore_mtime: Option<FileMtime>,
    entries: Vec<DirEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct FileIndexLoadResult {
    pub files: Vec<String>,
    pub needs_refresh: bool,
}

#[derive(Clone)]
struct IgnoreRule {
    negated: bool,
    directory_only: bool,
    anchored: bool,
    has_slash: bool,
    exact: String,
    glob: Option<glob::Pattern>,
}

impl IgnoreRule {
    fn matches(&self, rel: &str, name: &str, is_dir: bool) -> bool {
        if self.directory_only && !is_dir {
            return false;
        }

        if let Some(glob) = &self.glob {
            if self.has_slash || self.anchored { glob.matches(rel) } else { glob.matches(name) }
        } else if self.has_slash || self.anchored {
            rel == self.exact
        } else {
            name == self.exact
        }
    }
}

enum IgnoreMatcher {
    Fast {
        exact_dir_names: HashSet<String>,
        exact_any_names: HashSet<String>,
        exact_dir_paths: HashSet<String>,
        exact_any_paths: HashSet<String>,
        glob_rules: Vec<IgnoreRule>,
    },
    Ordered(Vec<IgnoreRule>),
}

impl IgnoreMatcher {
    fn for_root(root: &Path) -> Self {
        let mut rules =
            DEFAULT_IGNORE_PATTERNS.into_iter().filter_map(parse_ignore_rule).collect::<Vec<_>>();
        rules.extend(load_gitignore_rules(root));

        if rules.iter().any(|rule| rule.negated) {
            return Self::Ordered(rules);
        }

        let mut exact_dir_names = HashSet::new();
        let mut exact_any_names = HashSet::new();
        let mut exact_dir_paths = HashSet::new();
        let mut exact_any_paths = HashSet::new();
        let mut glob_rules = Vec::new();

        for rule in rules {
            if rule.glob.is_some() {
                glob_rules.push(rule);
            } else if rule.directory_only {
                if rule.has_slash || rule.anchored {
                    exact_dir_paths.insert(rule.exact);
                } else {
                    exact_dir_names.insert(rule.exact);
                }
            } else if rule.has_slash || rule.anchored {
                exact_any_paths.insert(rule.exact);
            } else {
                exact_any_names.insert(rule.exact);
            }
        }

        Self::Fast {
            exact_dir_names,
            exact_any_names,
            exact_dir_paths,
            exact_any_paths,
            glob_rules,
        }
    }

    fn is_ignored(&self, rel: &str, name: &str, is_dir: bool) -> bool {
        match self {
            Self::Fast {
                exact_dir_names,
                exact_any_names,
                exact_dir_paths,
                exact_any_paths,
                glob_rules,
            } => {
                if is_dir
                    && ((!exact_dir_names.is_empty() && exact_dir_names.contains(name))
                        || (!exact_dir_paths.is_empty() && exact_dir_paths.contains(rel)))
                {
                    return true;
                }
                if (!exact_any_names.is_empty() && exact_any_names.contains(name))
                    || (!exact_any_paths.is_empty() && exact_any_paths.contains(rel))
                {
                    return true;
                }
                glob_rules.iter().any(|rule| rule.matches(rel, name, is_dir))
            }
            Self::Ordered(rules) => rules
                .iter()
                .rev()
                .find(|rule| rule.matches(rel, name, is_dir))
                .is_some_and(|rule| !rule.negated),
        }
    }
}

fn parse_ignore_rule(line: &str) -> Option<IgnoreRule> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }

    let (negated, raw) =
        trimmed.strip_prefix('!').map_or((false, trimmed), |item| (true, item.trim()));
    if raw.is_empty() || raw.starts_with('#') {
        return None;
    }

    let normalized = raw.replace('\\', "/");
    let anchored = normalized.starts_with('/');
    let directory_only = normalized.ends_with('/');
    let exact = normalized.trim_start_matches('/').trim_end_matches('/').to_string();
    if exact.is_empty() {
        return None;
    }

    let has_slash = exact.contains('/');
    let has_glob = exact.contains('*') || exact.contains('?') || exact.contains('[');
    let glob = has_glob.then(|| glob::Pattern::new(&exact).ok()).flatten();

    Some(IgnoreRule { negated, directory_only, anchored, has_slash, exact, glob })
}

fn load_gitignore_rules(root: &Path) -> Vec<IgnoreRule> {
    let path = root.join(".gitignore");
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };

    content.lines().filter_map(parse_ignore_rule).collect()
}

fn dir_mtime(path: &Path) -> Option<FileMtime> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::metadata(path)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(FileMtime::from_system_time)
    }
}

fn gitignore_mtime(root: &Path) -> Option<FileMtime> {
    dir_mtime(&root.join(".gitignore"))
}

fn hex_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn file_index_cache_path(root: &str, cache_dir: Option<&Path>) -> Option<PathBuf> {
    Some(cache_dir?.join(format!("{}.json", hex_encode(root))))
}

fn cache_file_stamp(path: &Path) -> Option<CacheFileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(CacheFileStamp::from_metadata(&meta))
}

fn load_file_index_cache_with_stamp(
    root: &str,
    cache_dir: Option<&Path>,
) -> Option<(PathBuf, CacheFileStamp, FileIndexCache)> {
    let path = file_index_cache_path(root, cache_dir)?;
    let mut file = std::fs::File::open(&path).ok()?;
    let meta = file.metadata().ok()?;
    let stamp = CacheFileStamp::from_metadata(&meta);
    let mut content = String::with_capacity(meta.len().min(usize::MAX as u64) as usize);
    file.read_to_string(&mut content).ok()?;
    let cache = serde_json::from_str::<FileIndexCache>(&content).ok()?;
    if cache.version != FILE_INDEX_CACHE_VERSION || cache.root != root {
        return None;
    }
    Some((path, stamp, cache))
}

fn load_file_index_cache(root: &str, cache_dir: Option<&Path>) -> Option<FileIndexCache> {
    load_file_index_cache_with_stamp(root, cache_dir).map(|(_, _, cache)| cache)
}

fn take_handoff_cache(root: &str, cache_dir: Option<&Path>) -> Option<FileIndexCache> {
    let path = file_index_cache_path(root, cache_dir)?;
    let current_stamp = cache_file_stamp(&path)?;
    let mut slot = LOADED_CACHE_HANDOFF.lock().ok()?;
    let matches = slot.as_ref().is_some_and(|entry| {
        entry.cache_path == path && entry.root == root && entry.stamp == current_stamp
    });
    if matches { slot.take().map(|entry| entry.cache) } else { None }
}

fn invalidate_handoff_cache(path: &Path) {
    if let Ok(mut slot) = LOADED_CACHE_HANDOFF.lock()
        && slot.as_ref().is_some_and(|entry| entry.cache_path == path)
    {
        *slot = None;
    }
}

fn save_file_index_cache(root: &str, cache_dir: Option<&Path>, cache: &FileIndexCache) {
    let Some(path) = file_index_cache_path(root, cache_dir) else {
        return;
    };
    invalidate_handoff_cache(&path);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(content) = serde_json::to_string(cache) else {
        return;
    };
    let _ = std::fs::write(path, content);
}

#[cfg(test)]
fn cache_map(cache: &FileIndexCache) -> HashMap<String, DirEntry> {
    cache.entries.iter().cloned().map(|entry| (entry.path.clone(), entry)).collect()
}

#[cfg(test)]
fn collect_cached_subtree(
    rel_dir: &str,
    cache: &HashMap<String, DirEntry>,
    files_out: &mut Vec<String>,
    entries_out: &mut Vec<DirEntry>,
) {
    let Some(entry) = cache.get(rel_dir) else {
        return;
    };
    entries_out.push(entry.clone());
    for file in &entry.files {
        if files_out.len() >= FILE_INDEX_LIMIT {
            return;
        }
        files_out.push(file.clone());
    }
    for subdir in &entry.subdirs {
        if files_out.len() >= FILE_INDEX_LIMIT {
            return;
        }
        collect_cached_subtree(subdir, cache, files_out, entries_out);
    }
}

fn collect_cached_files_ref(
    rel_dir: &str,
    cache: &HashMap<&str, &DirEntry>,
    files_out: &mut Vec<String>,
) {
    let Some(entry) = cache.get(rel_dir) else {
        return;
    };
    for file in &entry.files {
        if files_out.len() >= FILE_INDEX_LIMIT {
            return;
        }
        files_out.push(file.clone());
    }
    for subdir in &entry.subdirs {
        if files_out.len() >= FILE_INDEX_LIMIT {
            return;
        }
        collect_cached_files_ref(subdir.as_str(), cache, files_out);
    }
}

fn collect_cached_subtree_owned(
    rel_dir: &str,
    cache: &mut HashMap<String, DirEntry>,
    files_out: &mut Vec<String>,
    entries_out: &mut Vec<DirEntry>,
) {
    let Some(mut entry) = cache.remove(rel_dir) else {
        return;
    };
    for file in &entry.files {
        if files_out.len() >= FILE_INDEX_LIMIT {
            entries_out.push(entry);
            return;
        }
        files_out.push(file.clone());
    }
    let subdirs = std::mem::take(&mut entry.subdirs);
    let idx = entries_out.len();
    entries_out.push(entry);
    for subdir in &subdirs {
        if files_out.len() >= FILE_INDEX_LIMIT {
            break;
        }
        collect_cached_subtree_owned(subdir, cache, files_out, entries_out);
    }
    entries_out[idx].subdirs = subdirs;
}

fn cache_files(cache: &FileIndexCache) -> Vec<String> {
    let estimated: usize =
        cache.entries.iter().map(|entry| entry.files.len()).sum::<usize>().min(FILE_INDEX_LIMIT);
    let map: HashMap<&str, &DirEntry> =
        cache.entries.iter().map(|entry| (entry.path.as_str(), entry)).collect();
    let mut files = Vec::with_capacity(estimated);
    collect_cached_files_ref("", &map, &mut files);
    files
}

fn entry_is_dir(entry: &std::fs::DirEntry, path: &Path) -> bool {
    match entry.file_type() {
        Ok(ft) if ft.is_dir() => true,
        Ok(ft) if ft.is_file() => false,
        Ok(ft) if ft.is_symlink() => path.is_dir(),
        Ok(_) => false,
        Err(_) => path.is_dir(),
    }
}

fn lowercase_name(name: &str) -> String {
    if name.is_ascii() { name.to_ascii_lowercase() } else { name.to_lowercase() }
}

fn join_rel(rel_dir: &str, name: &str) -> String {
    let normalized_name: Cow<'_, str> =
        if name.contains('\\') { Cow::Owned(name.replace('\\', "/")) } else { Cow::Borrowed(name) };
    if rel_dir.is_empty() {
        normalized_name.into_owned()
    } else {
        let mut rel = String::with_capacity(rel_dir.len() + 1 + normalized_name.len());
        rel.push_str(rel_dir);
        rel.push('/');
        rel.push_str(&normalized_name);
        rel
    }
}

fn read_sorted_dir_entries(
    dir: &Path,
    rel_dir: &str,
    matcher: &IgnoreMatcher,
    collect_subdirs: bool,
) -> Option<(Vec<String>, Vec<(String, PathBuf)>)> {
    let read_dir = std::fs::read_dir(dir).ok()?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut subdirs: Vec<(String, String, PathBuf)> = Vec::new();

    for entry in read_dir.flatten() {
        let path = entry.path();
        let is_dir = entry_is_dir(&entry, &path);
        if is_dir && !collect_subdirs {
            continue;
        }
        let raw_name = entry.file_name();
        let name = raw_name.to_string_lossy();
        let rel = join_rel(rel_dir, name.as_ref());
        if matcher.is_ignored(&rel, name.as_ref(), is_dir) {
            continue;
        }
        let lower = lowercase_name(name.as_ref());
        if is_dir {
            subdirs.push((lower, rel, path));
        } else {
            files.push((lower, path));
        }
    }

    files.sort_by(|left, right| left.0.cmp(&right.0));
    if !subdirs.is_empty() {
        subdirs.sort_by(|left, right| left.0.cmp(&right.0));
    }

    let file_paths = files
        .into_iter()
        .filter_map(|(_, path)| path.into_os_string().into_string().ok())
        .collect();
    let subdir_items = subdirs.into_iter().map(|(_, rel, path)| (rel, path)).collect();
    Some((file_paths, subdir_items))
}

#[cfg(not(target_arch = "wasm32"))]
fn scan_worker_count(work_items: usize) -> usize {
    let cpus = std::thread::available_parallelism().map(|count| count.get()).unwrap_or(1);
    cpus.clamp(1, 8).min(work_items)
}

pub fn load_file_index(root: &str, cache_dir: Option<&Path>) -> FileIndexLoadResult {
    let Some((cache_path, stamp, cache)) = load_file_index_cache_with_stamp(root, cache_dir) else {
        return FileIndexLoadResult { files: Vec::new(), needs_refresh: true };
    };
    let current_gitignore = gitignore_mtime(Path::new(root));
    if cache.gitignore_mtime != current_gitignore {
        return FileIndexLoadResult { files: Vec::new(), needs_refresh: true };
    }
    let files = cache_files(&cache);
    if let Ok(mut slot) = LOADED_CACHE_HANDOFF.lock() {
        *slot = Some(LoadedCacheHandoff { cache_path, root: root.to_string(), stamp, cache });
    }
    FileIndexLoadResult { files, needs_refresh: true }
}

pub fn refresh_file_index(root: &str, cache_dir: Option<&Path>) -> Vec<String> {
    let cache =
        take_handoff_cache(root, cache_dir).or_else(|| load_file_index_cache(root, cache_dir));
    let (files, updated, changed) = index_files_with_cache(root, cache);
    if changed {
        save_file_index_cache(root, cache_dir, &updated);
    }
    files
}

pub fn index_files(root: String) -> Vec<String> {
    let root_path = Path::new(&root);
    let matcher = IgnoreMatcher::for_root(root_path);

    let mut out = Vec::new();
    let mut level = vec![(PathBuf::from(&root), String::new())];

    for depth in 0..=FILE_INDEX_MAX_DEPTH {
        if level.is_empty() || out.len() >= FILE_INDEX_LIMIT {
            break;
        }
        let collect_subdirs = depth < FILE_INDEX_MAX_DEPTH;
        let mut next_level = Vec::new();

        #[cfg(not(target_arch = "wasm32"))]
        let parallel_workers =
            if level.len() >= PARALLEL_SCAN_THRESHOLD { scan_worker_count(level.len()) } else { 1 };
        #[cfg(target_arch = "wasm32")]
        let parallel_workers = 1usize;

        #[cfg(not(target_arch = "wasm32"))]
        if parallel_workers > 1 {
            let level_ref = &level;
            let matcher_ref = &matcher;
            let next_idx = AtomicUsize::new(0);
            let slots: Vec<Mutex<Option<(Vec<String>, Vec<(String, PathBuf)>)>>> =
                (0..level_ref.len()).map(|_| Mutex::new(None)).collect();

            std::thread::scope(|scope| {
                for _ in 0..parallel_workers {
                    let next_idx = &next_idx;
                    let slots = &slots;
                    scope.spawn(move || {
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= level_ref.len() {
                                break;
                            }
                            let (dir, rel_dir) = &level_ref[idx];
                            if let Some(scanned) =
                                read_sorted_dir_entries(dir, rel_dir, matcher_ref, collect_subdirs)
                                && let Ok(mut guard) = slots[idx].lock()
                            {
                                *guard = Some(scanned);
                            }
                        }
                    });
                }
            });

            for slot in slots {
                if out.len() >= FILE_INDEX_LIMIT {
                    break;
                }
                let Some((dir_files, dir_subdirs)) = slot.into_inner().ok().flatten() else {
                    continue;
                };
                let remaining = FILE_INDEX_LIMIT - out.len();
                if dir_files.len() <= remaining {
                    out.extend(dir_files);
                } else {
                    out.extend(dir_files.into_iter().take(remaining));
                    break;
                }
                for (rel, path) in dir_subdirs {
                    next_level.push((path, rel));
                }
            }
            level = next_level;
            continue;
        }

        for (dir, rel_dir) in level {
            if out.len() >= FILE_INDEX_LIMIT {
                break;
            }
            let Some((dir_files, dir_subdirs)) =
                read_sorted_dir_entries(&dir, &rel_dir, &matcher, collect_subdirs)
            else {
                continue;
            };
            let remaining = FILE_INDEX_LIMIT - out.len();
            if dir_files.len() <= remaining {
                out.extend(dir_files);
            } else {
                out.extend(dir_files.into_iter().take(remaining));
                break;
            }
            for (rel, path) in dir_subdirs {
                next_level.push((path, rel));
            }
        }
        level = next_level;
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn scan_dir_cached(
    dir: &Path,
    rel_dir: &str,
    depth: usize,
    precomputed_mtime: Option<Option<FileMtime>>,
    cache_map: &mut HashMap<String, DirEntry>,
    matcher: &IgnoreMatcher,
    files_out: &mut Vec<String>,
    entries_out: &mut Vec<DirEntry>,
    changed: &mut bool,
) {
    if files_out.len() >= FILE_INDEX_LIMIT || depth > FILE_INDEX_MAX_DEPTH {
        return;
    }

    let mtime = precomputed_mtime.unwrap_or_else(|| dir_mtime(dir));
    if cache_map.get(rel_dir).is_some_and(|cached| cached.mtime == mtime) {
        collect_cached_subtree_owned(rel_dir, cache_map, files_out, entries_out);
        return;
    }

    *changed = true;
    let collect_subdirs = depth < FILE_INDEX_MAX_DEPTH;
    let Some((mut dir_files, subdir_items)) =
        read_sorted_dir_entries(dir, rel_dir, matcher, collect_subdirs)
    else {
        return;
    };

    let remaining = FILE_INDEX_LIMIT - files_out.len();
    if dir_files.len() > remaining {
        dir_files.truncate(remaining);
    }
    files_out.extend(dir_files.iter().cloned());

    let mut subdirs = Vec::with_capacity(subdir_items.len());
    for (rel, path) in subdir_items {
        if files_out.len() >= FILE_INDEX_LIMIT {
            break;
        }
        subdirs.push(rel.clone());
        scan_dir_cached(
            &path,
            &rel,
            depth + 1,
            None,
            cache_map,
            matcher,
            files_out,
            entries_out,
            changed,
        );
    }

    entries_out.push(DirEntry { path: rel_dir.to_string(), mtime, files: dir_files, subdirs });
}

#[allow(clippy::too_many_arguments)]
fn scan_dir_cold(
    dir: &Path,
    rel_dir: &str,
    depth: usize,
    precomputed_mtime: Option<Option<FileMtime>>,
    matcher: &IgnoreMatcher,
    max_files: usize,
    allow_parallel: bool,
    files_out: &mut Vec<String>,
    entries_out: &mut Vec<DirEntry>,
) {
    if files_out.len() >= max_files || depth > FILE_INDEX_MAX_DEPTH {
        return;
    }

    let mtime = precomputed_mtime.unwrap_or_else(|| dir_mtime(dir));
    let collect_subdirs = depth < FILE_INDEX_MAX_DEPTH;
    let Some((mut dir_files, subdir_items)) =
        read_sorted_dir_entries(dir, rel_dir, matcher, collect_subdirs)
    else {
        return;
    };

    let remaining = max_files - files_out.len();
    if dir_files.len() > remaining {
        dir_files.truncate(remaining);
    }
    files_out.extend(dir_files.iter().cloned());

    let mut subdirs = Vec::with_capacity(subdir_items.len());

    #[cfg(not(target_arch = "wasm32"))]
    if allow_parallel
        && files_out.len() < max_files
        && subdir_items.len() >= PARALLEL_SCAN_THRESHOLD
    {
        let workers = scan_worker_count(subdir_items.len());
        if workers > 1 {
            let sub_budget = max_files - files_out.len();
            let items_ref = &subdir_items;
            let next_idx = AtomicUsize::new(0);
            let slots: Vec<Mutex<Option<(Vec<String>, Vec<DirEntry>)>>> =
                (0..items_ref.len()).map(|_| Mutex::new(None)).collect();

            std::thread::scope(|scope| {
                for _ in 0..workers {
                    let next_idx = &next_idx;
                    let slots = &slots;
                    scope.spawn(move || {
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= items_ref.len() {
                                break;
                            }
                            let (rel, path) = &items_ref[idx];
                            let mut local_files = Vec::new();
                            let mut local_entries = Vec::new();
                            scan_dir_cold(
                                path,
                                rel,
                                depth + 1,
                                None,
                                matcher,
                                sub_budget,
                                false,
                                &mut local_files,
                                &mut local_entries,
                            );
                            if let Ok(mut guard) = slots[idx].lock() {
                                *guard = Some((local_files, local_entries));
                            }
                        }
                    });
                }
            });

            for ((rel, _), slot) in subdir_items.into_iter().zip(slots) {
                if files_out.len() >= max_files {
                    break;
                }
                subdirs.push(rel);
                if let Some((local_files, local_entries)) = slot.into_inner().ok().flatten() {
                    let rem = max_files - files_out.len();
                    if local_files.len() <= rem {
                        files_out.extend(local_files);
                    } else {
                        files_out.extend(local_files.into_iter().take(rem));
                    }
                    entries_out.extend(local_entries);
                }
            }

            entries_out.push(DirEntry {
                path: rel_dir.to_string(),
                mtime,
                files: dir_files,
                subdirs,
            });
            return;
        }
    }

    for (rel, path) in subdir_items {
        if files_out.len() >= max_files {
            break;
        }
        subdirs.push(rel.clone());
        scan_dir_cold(
            &path,
            &rel,
            depth + 1,
            None,
            matcher,
            max_files,
            allow_parallel,
            files_out,
            entries_out,
        );
    }

    entries_out.push(DirEntry { path: rel_dir.to_string(), mtime, files: dir_files, subdirs });
}

fn index_files_with_cache(
    root: &str,
    cache: Option<FileIndexCache>,
) -> (Vec<String>, FileIndexCache, bool) {
    let root_path = Path::new(root);
    let gitignore = gitignore_mtime(root_path);
    let root_mtime = dir_mtime(root_path);

    let (mut cache_map, had_usable_cache, prev_entries_len, prev_root_mtime, est_files) =
        match cache {
            Some(cache) if cache.gitignore_mtime == gitignore => {
                let prev_len = cache.entries.len();
                let prev_root_mtime = cache.root_mtime;
                let est_files = cache
                    .entries
                    .iter()
                    .map(|entry| entry.files.len())
                    .sum::<usize>()
                    .min(FILE_INDEX_LIMIT);
                let mut map = HashMap::with_capacity(prev_len);
                for entry in cache.entries {
                    map.insert(entry.path.clone(), entry);
                }
                (Some(map), true, prev_len, prev_root_mtime, est_files)
            }
            _ => (None, false, 0, None, 0),
        };

    if had_usable_cache
        && prev_root_mtime == root_mtime
        && let Some(ref mut map) = cache_map
        && map.get("").is_some_and(|entry| entry.mtime == root_mtime)
    {
        let mut files = Vec::with_capacity(est_files);
        let mut entries = Vec::with_capacity(prev_entries_len);
        collect_cached_subtree_owned("", map, &mut files, &mut entries);
        let changed = entries.len() != prev_entries_len;
        let updated = FileIndexCache {
            version: FILE_INDEX_CACHE_VERSION,
            root: root.to_string(),
            root_mtime,
            gitignore_mtime: gitignore,
            entries,
        };
        return (files, updated, changed);
    }

    let matcher = IgnoreMatcher::for_root(root_path);
    let mut files = Vec::with_capacity(est_files);
    let mut entries = Vec::with_capacity(prev_entries_len);
    let mut changed = !had_usable_cache || prev_root_mtime != root_mtime;

    if let Some(ref mut map) = cache_map {
        scan_dir_cached(
            root_path,
            "",
            0,
            Some(root_mtime),
            map,
            &matcher,
            &mut files,
            &mut entries,
            &mut changed,
        );
        if entries.len() != prev_entries_len {
            changed = true;
        }
    } else {
        scan_dir_cold(
            root_path,
            "",
            0,
            Some(root_mtime),
            &matcher,
            FILE_INDEX_LIMIT,
            true,
            &mut files,
            &mut entries,
        );
        changed = true;
    }

    let updated = FileIndexCache {
        version: FILE_INDEX_CACHE_VERSION,
        root: root.to_string(),
        root_mtime,
        gitignore_mtime: gitignore,
        entries,
    };
    (files, updated, changed)
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

#[cfg(test)]
mod host_module_43_tests;
