//! Pure aggregation of committed writes. No workspace or Git reads.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use similar::{DiffTag, TextDiff};
use tool_types::{CommittedFileDelta, FileState};
use vw_api_session::{
    SessionChangeCounts, SessionChangeCoverage, SessionChangeFile, SessionChangeFileDetail,
    SessionChangeStatus,
};

#[derive(Serialize, Deserialize, Clone, Eq, PartialEq, Ord, PartialOrd)]
struct Key {
    environment: String,
    root: PathBuf,
    path: PathBuf,
}

impl Key {
    fn id(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(self.environment.as_bytes());
        hash.update([0]);
        hash.update(self.root.as_os_str().as_encoded_bytes());
        hash.update([0]);
        hash.update(self.path.as_os_str().as_encoded_bytes());
        hex::encode(hash.finalize())
    }
}

// Keep snapshot serialization private to the history store.
#[derive(Serialize, Deserialize)]
#[serde(remote = "FileState")]
enum StoredState {
    Missing,
    Text(String),
    Unknown,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    #[serde(with = "StoredState")]
    baseline: FileState,
    #[serde(with = "StoredState")]
    current: FileState,
    origin: Option<Key>,
}

// JSON object keys cannot represent the composite environment/root/path key.
mod path_entries {
    use super::*;

    pub fn serialize<S: serde::Serializer>(
        paths: &BTreeMap<Key, Entry>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(paths.iter())
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<Key, Entry>, D::Error> {
        Ok(Vec::<(Key, Entry)>::deserialize(deserializer)?.into_iter().collect())
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct TurnDiffTracker {
    #[serde(with = "path_entries")]
    paths: BTreeMap<Key, Entry>,
    blocked: BTreeSet<Key>,
    partial: bool,
    invalid: bool,
    #[serde(skip)]
    cache: BTreeMap<Key, (Key, SessionChangeFileDetail)>,
    #[cfg(test)]
    #[serde(skip)]
    pub(crate) render_count: usize,
}

impl TurnDiffTracker {
    pub fn coverage(&self) -> SessionChangeCoverage {
        if self.invalid {
            SessionChangeCoverage::Unavailable
        } else if self.partial {
            SessionChangeCoverage::Partial
        } else {
            SessionChangeCoverage::Complete
        }
    }

    pub fn invalidate(&mut self) {
        *self = Self { invalid: true, ..Self::default() };
    }

    /// Supply successive batches in commit order. A batch can contain callbacks
    /// from parallel calls that arrived out of order.
    pub fn track_batch(
        &mut self,
        environment: &str,
        deltas: impl IntoIterator<Item = CommittedFileDelta>,
    ) {
        if self.invalid {
            return;
        }
        let mut ordered: Vec<_> = deltas.into_iter().collect();
        ordered.sort_by_key(|delta| delta.sequence);
        ordered.dedup_by_key(|delta| delta.sequence);
        for delta in ordered {
            let Some(change) = delta.change else {
                self.partial = true;
                continue;
            };
            let source =
                Key { environment: environment.into(), root: delta.root, path: change.old_path };
            let target = Key { path: change.new_path, ..source.clone() };
            let moving = source != target;
            let valid = self.continuous(&source, &change.before)
                && change.after != FileState::Unknown
                && if moving {
                    matches!(change.before, FileState::Text(_))
                        && matches!(change.after, FileState::Text(_))
                        && change
                            .overwritten
                            .as_ref()
                            .is_some_and(|old| self.continuous(&target, old))
                } else {
                    change.overwritten.is_none()
                };
            if !valid {
                // Freeze both ends of a broken chain. Even a later matching
                // snapshot cannot prove continuity across an external edit.
                self.partial = true;
                self.blocked.extend([source, target]);
                continue;
            }
            self.cache.remove(&source);
            self.cache.remove(&target);
            let entry = self.paths.entry(source.clone()).or_insert_with(|| Entry {
                baseline: change.before,
                current: FileState::Missing,
                origin: Some(source.clone()),
            });
            if moving {
                entry.current = FileState::Missing;
                let origin = entry.origin.take();
                let dest = self.paths.entry(target.clone()).or_insert_with(|| Entry {
                    baseline: change.overwritten.expect("validated move destination"),
                    current: FileState::Missing,
                    origin: None,
                });
                dest.current = change.after;
                dest.origin = origin;
            } else {
                entry.current = change.after;
                if entry.current == FileState::Missing {
                    entry.origin = None;
                }
            }
        }
    }

    fn continuous(&self, key: &Key, before: &FileState) -> bool {
        before != &FileState::Unknown
            && !self.blocked.contains(key)
            && self.paths.get(key).is_none_or(|entry| entry.current == *before)
    }

    fn net_paths(paths: &BTreeMap<Key, Entry>) -> Vec<(&Key, &Key)> {
        // A destination with its own baseline is an overwrite. Show the source
        // deletion and the destination update independently in that case.
        let mut pairs = BTreeMap::new();
        for (key, entry) in paths {
            if let Some(origin) = &entry.origin
                && origin != key
                && entry.baseline == FileState::Missing
                && paths[origin].baseline != FileState::Missing
                && paths[origin].current == FileState::Missing
            {
                pairs.insert(origin, key);
            }
        }
        let destinations: BTreeSet<_> = pairs.values().copied().collect();
        let mut files = Vec::new();
        for (left, entry) in paths {
            if destinations.contains(left) {
                continue;
            }
            let right = pairs.get(left).copied().unwrap_or(left);
            let after = &paths[right].current;
            if left == right && &entry.baseline == after {
                continue;
            }
            files.push((left, right));
        }
        files
    }

    pub(crate) fn legacy_files(&self) -> Vec<agent_snapshot::FileDiff> {
        use agent_snapshot::{DiffStatus, FileDiff};
        let text = |state: &FileState| match state {
            FileState::Text(value) => value.clone(),
            _ => String::new(),
        };
        Self::net_paths(&self.paths)
            .into_iter()
            .filter_map(|(left, right)| {
                let before = &self.paths[left].baseline;
                let after = &self.paths[right].current;
                let file = render(left, right, before, after).file;
                let counts = file.counts?;
                Some(FileDiff {
                    file: file.path,
                    before: text(before),
                    after: text(after),
                    additions: counts.additions as i64,
                    deletions: counts.deletions as i64,
                    status: Some(match file.status {
                        SessionChangeStatus::Added => DiffStatus::Added,
                        SessionChangeStatus::Deleted => DiffStatus::Deleted,
                        SessionChangeStatus::Modified | SessionChangeStatus::Renamed => {
                            DiffStatus::Modified
                        }
                    }),
                })
            })
            .collect()
    }

    pub fn files(&mut self) -> Vec<SessionChangeFileDetail> {
        let mut files = Vec::new();
        for (left, right) in Self::net_paths(&self.paths) {
            let entry = &self.paths[left];
            let after = &self.paths[right].current;
            // The baseline is immutable. Reusing a source path can change
            // pairing without changing the destination's current content.
            if self.cache.get(right).is_none_or(|(cached, _)| cached != left) {
                #[cfg(test)]
                {
                    self.render_count += 1;
                }
                self.cache.insert(
                    right.clone(),
                    (left.clone(), render(left, right, &entry.baseline, after)),
                );
            }
            files.push(self.cache[right].1.clone());
        }
        files
    }
}

fn display(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn render(
    left: &Key,
    right: &Key,
    before: &FileState,
    after: &FileState,
) -> SessionChangeFileDetail {
    let path = display(&right.path);
    let old = display(&left.path);
    let status = match (before, after) {
        (FileState::Missing, _) => SessionChangeStatus::Added,
        (_, FileState::Missing) => SessionChangeStatus::Deleted,
        _ if left != right => SessionChangeStatus::Renamed,
        _ => SessionChangeStatus::Modified,
    };
    let (old_text, old_header) = match before {
        FileState::Text(text) => (text.as_str(), format!("a/{old}")),
        _ => ("", "/dev/null".into()),
    };
    let (new_text, new_header) = match after {
        FileState::Text(text) => (text.as_str(), format!("b/{path}")),
        _ => ("", "/dev/null".into()),
    };
    let diff =
        TextDiff::configure().timeout(Duration::from_millis(100)).diff_lines(old_text, new_text);
    let mut counts = SessionChangeCounts { additions: 0, deletions: 0 };
    for op in diff.ops() {
        if op.tag() != DiffTag::Equal {
            counts.additions += op.new_range().len() as u64;
            counts.deletions += op.old_range().len() as u64;
        }
    }
    let unified = diff.unified_diff().header(&old_header, &new_header).to_string();
    SessionChangeFileDetail {
        file: SessionChangeFile {
            file_id: left.id(),
            path,
            old_path: (left != right).then_some(old),
            status,
            counts: Some(counts),
            detail_available: true,
        },
        unified_diff: Some(unified),
    }
}
