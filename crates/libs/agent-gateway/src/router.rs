use std::sync::Arc;
use axum::{Router, http::HeaderValue, middleware};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use crate::middleware::{basic_auth_middleware, cors_origin_allowed, tenant_scope_middleware};

pub fn build_router_with_auth(
    cors_whitelist: Vec<String>, auth: Router, handlers: Router, versioned_handlers: Router, voice: Router,
) -> Router {
    build_router_with_scoped_api(
        cors_whitelist, auth, handlers, versioned_handlers, voice, Router::new(),
    )
}

pub fn build_router_with_scoped_api(
    cors_whitelist: Vec<String>, auth: Router, handlers: Router, versioned_handlers: Router,
    voice: Router, scoped_api: Router,
) -> Router {
    let whitelist = Arc::new(cors_whitelist);

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            cors_origin_allowed(origin, whitelist.as_ref())
        }))
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .merge(handlers.layer(middleware::from_fn(tenant_scope_middleware)))
        .nest("/v1", versioned_handlers.layer(middleware::from_fn(tenant_scope_middleware)))
        .nest("/api", voice)
        .layer(middleware::from_fn(basic_auth_middleware))
        .merge(auth)
        .nest("/api", scoped_api)
        .layer(cors)
}
