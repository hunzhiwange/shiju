use std::collections::{HashMap, VecDeque, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};
use std::path::{Component, Path, PathBuf};

const DEFAULT_MAX_ENTRIES: usize = 256;

const DEFAULT_MAX_TOTAL_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSnapshot {
    pub size_bytes: u64,
    pub content_digest: u64,
}

impl FileSnapshot {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        Self { size_bytes: bytes.len() as u64, content_digest: hasher.finish() }
    }

    pub fn from_text(text: &str) -> Self {
        Self::from_bytes(text.as_bytes())
    }

    pub fn matches_text(&self, text: &str) -> bool {
        self == &Self::from_text(text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReadStateEntry {
    pub path: PathBuf,
    pub bytes_read: usize,
    pub partial_view: bool,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
    pub snapshot: Option<FileSnapshot>,
}

#[derive(Debug, Clone)]
pub struct FileReadStateCache {
    max_entries: usize,
    max_total_bytes: usize,
    total_bytes: usize,
    entries: HashMap<PathBuf, FileReadStateEntry>,
    lru: VecDeque<PathBuf>,
}

impl Default for FileReadStateCache {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ENTRIES, DEFAULT_MAX_TOTAL_BYTES)
    }
}

impl FileReadStateCache {
    pub fn new(max_entries: usize, max_total_bytes: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            max_total_bytes: max_total_bytes.max(1),
            total_bytes: 0,
            entries: HashMap::new(),
            lru: VecDeque::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru.clear();
        self.total_bytes = 0;
    }

    pub fn get(
        &mut self,
        root: Option<&Path>,
        path: impl AsRef<Path>,
    ) -> Option<FileReadStateEntry> {
        let normalized = Self::normalized_path(root, path);
        let entry = self.entries.get(&normalized).cloned();
        if entry.is_some() {
            self.touch(&normalized);
        }
        entry
    }

    pub fn note_read(
        &mut self,
        root: Option<&Path>,
        path: impl AsRef<Path>,
        bytes_read: usize,
        partial_view: bool,
        offset: Option<usize>,
        limit: Option<usize>,
        snapshot: Option<FileSnapshot>,
    ) -> PathBuf {
        let normalized = Self::normalized_path(root, path);
        let entry = FileReadStateEntry {
            path: normalized.clone(),
            bytes_read,
            partial_view,
            offset,
            limit,
            snapshot,
        };
        self.insert_entry(entry);
        normalized
    }

    pub fn invalidate(
        &mut self,
        root: Option<&Path>,
        path: impl AsRef<Path>,
    ) -> Option<FileReadStateEntry> {
        let normalized = Self::normalized_path(root, path);
        self.remove_entry(&normalized)
    }

    pub fn merge(&mut self, other: &Self) {
        for path in &other.lru {
            if let Some(entry) = other.entries.get(path).cloned() {
                self.insert_entry(entry);
            }
        }
    }

    pub fn normalized_path(root: Option<&Path>, path: impl AsRef<Path>) -> PathBuf {
        let path = path.as_ref();
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else if let Some(root) = root {
            root.join(path)
        } else {
            path.to_path_buf()
        };

        joined.canonicalize().unwrap_or_else(|_| normalize_lexically(&joined))
    }

    fn insert_entry(&mut self, entry: FileReadStateEntry) {
        if let Some(old) = self.entries.insert(entry.path.clone(), entry.clone()) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes_read);
        }

        self.total_bytes = self.total_bytes.saturating_add(entry.bytes_read);
        self.touch(&entry.path);
        self.evict_if_needed();
    }

    fn remove_entry(&mut self, path: &Path) -> Option<FileReadStateEntry> {
        self.lru.retain(|candidate| candidate != path);
        let removed = self.entries.remove(path);
        if let Some(entry) = &removed {
            self.total_bytes = self.total_bytes.saturating_sub(entry.bytes_read);
        }
        removed
    }

    fn touch(&mut self, path: &Path) {
        self.lru.retain(|candidate| candidate != path);
        self.lru.push_back(path.to_path_buf());
    }

    fn evict_if_needed(&mut self) {
        while self.entries.len() > self.max_entries || self.total_bytes > self.max_total_bytes {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(entry.bytes_read);
            }
        }
    }
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();

    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new("/")),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }

    if normalized.as_os_str().is_empty() { PathBuf::from(".") } else { normalized }
}
#[cfg(test)]
mod tests;
