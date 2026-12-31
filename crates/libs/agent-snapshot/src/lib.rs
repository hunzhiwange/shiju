mod common;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use common::{Error, Patch, SnapshotDiffSummary};
pub use snapshot_types::{DiffStatus, FileDiff};

#[cfg(not(target_arch = "wasm32"))]
pub use native::{cleanup, diff, diff_full, patch, restore, revert, track, track_and_diff};
#[cfg(target_arch = "wasm32")]
pub use wasm::{cleanup, diff, diff_full, init, patch, restore, revert, track, track_and_diff};
