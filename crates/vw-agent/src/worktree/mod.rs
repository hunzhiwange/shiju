//! Git worktree 服务的宿主组合与兼容入口。
pub mod worktree;

pub use worktree::*;

#[cfg(test)]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
mod host_adapter;
