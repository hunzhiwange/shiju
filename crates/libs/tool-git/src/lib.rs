pub mod enter_worktree;
pub mod exit_worktree;
pub use enter_worktree::EnterWorktreeTool;
pub use exit_worktree::ExitWorktreeTool;

pub trait GitToolHost: tool_context::host::ContextHost {
    #[cfg(not(target_arch = "wasm32"))]
    fn initialize_worktree_host();
}
