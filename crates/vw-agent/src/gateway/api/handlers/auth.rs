//! Legacy model authentication routes use the same authenticated provider host.

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    gateway_auth::router::<S, super::provider::Host>()
        .layer(axum::middleware::from_fn(crate::gateway::user_scope::provider_user))
}
