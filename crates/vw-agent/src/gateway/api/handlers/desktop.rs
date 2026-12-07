//! Desktop route composition is owned by gateway-desktop.

pub fn router<S: Clone + Send + Sync + 'static>() -> axum::Router<S> {
    gateway_desktop::router::<S>().merge(
        gateway_desktop::preferences_router::<S>()
            .route_layer(axum::middleware::from_fn(crate::gateway::user_scope::session_user)),
    )
}
