use super::*;
use agent_project as project;
use vw_api_transport::id::TenantScope;
pub(super) async fn test_default_tenant_scope(
    mut request: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if request.extensions().get::<TenantScope>().is_none() {
        request.extensions_mut().insert(project::default_tenant_scope());
    }
    next.run(request).await
}
#[path = "agent_scheduler_tests.rs"]
mod agent_scheduler_tests;
