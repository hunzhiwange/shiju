#![cfg(not(target_arch = "wasm32"))]
use std::{future::Future, pin::Pin, sync::Arc};
use gateway_types::ApiError;

mod git;
mod git_command;

pub trait Host: Send + Sync {
    fn resolve_linked_directory(
        &self,
        primary: String,
        requested: String,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>, ApiError>> + Send + '_>>;
}
#[derive(Clone)]
pub(crate) struct WorktreeHost(pub Arc<dyn Host>);

pub fn router<S: Clone + Send + Sync + 'static>(host: Arc<dyn Host>) -> axum::Router<S> {
    git::router().layer(axum::Extension(WorktreeHost(host)))
}

#[cfg(test)]
mod test_support;
