use super::{Error, FileDiff, Patch, SnapshotDiffSummary};
use std::path::Path;

pub fn init(_worktree: impl AsRef<Path>) {}

pub fn cleanup(_worktree: impl AsRef<Path>) -> Result<(), Error> {
    Ok(())
}

pub fn track(_worktree: impl AsRef<Path>) -> Result<Option<String>, Error> {
    Ok(None)
}

pub fn track_and_diff(
    _worktree: impl AsRef<Path>,
    _previous_tree: &str,
) -> Result<Option<SnapshotDiffSummary>, Error> {
    Ok(None)
}

pub fn patch(_worktree: impl AsRef<Path>, hash: &str) -> Result<Patch, Error> {
    Ok(Patch { hash: hash.to_string(), files: Vec::new() })
}

pub fn restore(_worktree: impl AsRef<Path>, _snapshot: &str) -> Result<(), Error> {
    Ok(())
}

pub fn revert(_worktree: impl AsRef<Path>, _patches: &[Patch]) -> Result<(), Error> {
    Ok(())
}

pub fn diff(_worktree: impl AsRef<Path>, _hash: &str) -> Result<String, Error> {
    Ok(String::new())
}

pub fn diff_full(
    _worktree: impl AsRef<Path>,
    _from: &str,
    _to: &str,
) -> Result<Vec<FileDiff>, Error> {
    Ok(Vec::new())
}
#[cfg(test)]
#[path = "wasm_tests.rs"]
mod wasm_tests;
