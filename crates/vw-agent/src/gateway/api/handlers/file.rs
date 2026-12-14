struct FileHost;

impl gateway_file::Host for FileHost {
    fn bootstrap(worktree: std::path::PathBuf) -> agent_project::BoxFuture<()> {
        Box::pin(async move {
            crate::app::agent::project::instance_bootstrap(worktree).await;
        })
    }
}

pub(crate) fn router<S>() -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    gateway_file::router::<S, FileHost>()
        .route_layer(axum::middleware::from_fn(crate::gateway::user_scope::session_user))
}

#[cfg(test)]
#[path = "file_drag_integration_tests.rs"]
mod file_drag_integration_tests;
