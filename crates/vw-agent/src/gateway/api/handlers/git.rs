use crate::gateway::{ApiError, instance::with_instance};
use std::{future::Future, pin::Pin, sync::Arc};

struct GitHost;
impl gateway_git::Host for GitHost {
    fn resolve_linked_directory(
        &self,
        primary: String,
        requested: String,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>, ApiError>> + Send + '_>> {
        Box::pin(with_instance(primary, move || {
            Box::pin(async move {
                crate::worktree::registry::resolve_linked_directory(requested)
                    .await
                    .map_err(|error| ApiError::bad_request(error.to_string()))
            })
        }))
    }
}

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    gateway_git::router(Arc::new(GitHost))
}
