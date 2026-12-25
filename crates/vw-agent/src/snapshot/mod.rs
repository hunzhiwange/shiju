pub use agent_snapshot::{
    DiffStatus, Error, FileDiff, Patch, cleanup, diff, diff_full, patch, restore, revert, track,
};

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
pub use agent_snapshot::init;
#[cfg(not(target_arch = "wasm32"))]
pub use native::init;
