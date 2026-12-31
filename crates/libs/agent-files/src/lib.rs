mod fs_ops;
mod git_status;
mod pathing;
mod search;
mod text;
mod types;

#[cfg(test)]
mod text_tests;

#[cfg(test)]
#[path = "fs_ops_tests.rs"]
mod fs_ops_tests;
#[cfg(test)]
#[path = "git_status_tests.rs"]
mod git_status_tests;
#[cfg(test)]
#[path = "pathing_tests.rs"]
mod pathing_tests;
#[cfg(test)]
#[path = "search_tests.rs"]
mod search_tests;
#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

pub mod event;
pub mod ignore;
pub mod ripgrep;
pub mod time;
pub mod watcher;

#[cfg(test)]
mod tests;

pub use fs_ops::{init_preload, list, list_paths, publish_edited, read};
pub use git_status::{GitWorktreeSummary, git_worktree_summary, has_git_changes, status_git};
pub use search::search;
pub use text::read_text;
pub use types::{Content, ContentType, Error, Info, Node, NodeType, SearchInput, Status};
