//! 任务路由兼容入口；实现归 gateway-task。
pub use gateway_task::task_pool::{
    handle_api_task_pool_worktree_acquire, handle_api_task_pool_worktree_maintain,
    handle_api_task_pool_worktree_merge_lock, handle_api_task_pool_worktree_merge_unlock,
    handle_api_task_pool_worktree_recycle, handle_api_task_pool_worktree_release,
    handle_api_task_pool_worktree_slot_recycle, handle_api_task_pool_worktree_snapshot,
};
#[cfg(test)]
pub use gateway_task::task_pool::task_worktree_pool_service;

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    gateway_task::task_pool::router()
        .route_layer(axum::middleware::from_fn(crate::gateway::user_scope::session_user))
}
