mod filesystem;
mod parse;
mod replace;
mod types;

pub use filesystem::{apply_hunks_to_files, apply_patch, preview_changes};
pub use parse::parse_patch;
pub use replace::derive_new_contents_from_chunks;
pub use types::{AffectedPaths, ApplyPatchFileUpdate, Error, Hunk, ParseResult, UpdateFileChunk};
