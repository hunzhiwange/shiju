use super::*;
struct TestHost;
impl Host for TestHost {
    fn resolve_linked_directory(
        &self,
        primary: String,
        requested: String,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>, ApiError>> + Send + '_>> {
        Box::pin(async move {
            agent_project::instance::provide(std::path::PathBuf::from(primary), None, move || {
                Box::pin(async move {
                    worktree_core::registry::resolve_linked_directory(requested)
                        .await
                        .map_err(|error| ApiError::bad_request(error.to_string()))
                })
            })
            .await
            .map_err(|error| ApiError::bad_request(error.to_string()))?
        })
    }
}
pub fn host() -> WorktreeHost {
    WorktreeHost(Arc::new(TestHost))
}
