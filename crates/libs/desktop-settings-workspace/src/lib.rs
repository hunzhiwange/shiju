//! Workspace settings state, reducers and views.
pub mod state;
pub mod messages;
pub mod worktrees;
pub mod project_worktrees;
#[cfg(test)] mod worktrees_tests;
pub mod system_settings_projects;
pub mod projects;
pub mod managed;
pub mod cleanup;
pub mod lifecycle;
#[cfg(test)] mod cleanup_tests;

#[cfg(test)]
mod desktop_split_17_tests;

#[cfg(test)]
mod host_module_27_tests;

#[cfg(test)]
mod host_module_36_tests;

/// Explicit native acceptance fixtures.
pub mod acceptance;
