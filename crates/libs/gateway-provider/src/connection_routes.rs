//! Scoped provider connection routes and the gateway host dispatch contract.

use super::{HostFuture, InstanceQuery, ProviderHost};
use agent_database::GlobalDatabase;
use axum::{
    Extension, Json, Router,
    extract::{ConnectInfo, FromRequestParts, Path, Query, rejection::JsonRejection},
    http::{HeaderMap, header, request::Parts},
    response::IntoResponse,
    routing::{get, post},
};
use gateway_types::ApiError;
use model_types::{
    ProviderConnectRequest, ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionKind,
    ProviderConnectionMethod, ProviderConnectionSummary,
};
use serde::Serialize;
use std::{collections::BTreeMap, marker::PhantomData, net::SocketAddr};
use vw_api_transport::id::TenantScope;

pub const API_KEY_METHOD_ID: &str = "api-key";

/// Authentication middleware must validate the user before the router extracts this scope.
#[derive(Default)]
pub struct ConnectionContext {
    pub tenant: TenantScope,
    pub directory: String,
    pub headers: HeaderMap,
    pub database: Option<GlobalDatabase>,
    pub browser_on_gateway_host: bool,
}

pub enum ConnectionAction {
    Methods,
    List,
    Connect { request: ProviderConnectRequest, select: bool },
    Select(String),
    Disconnect(String),
    RemoveApiKey(String),
    FlowStatus { method_id: String, flow_id: String },
    CancelFlow { method_id: String, flow_id: String },
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum ConnectionReply {
    Methods(Vec<ProviderConnectionMethod>),
    List(Vec<ProviderConnectionSummary>),
    Connect(ProviderConnectResult),
    Selected(ProviderConnectionSummary),
    Removed(bool),
    Flow(ProviderConnectionFlow),
}

pub trait ConnectionHost: ProviderHost {
    fn connection_request(
        context: ConnectionContext,
        action: ConnectionAction,
    ) -> HostFuture<Result<ConnectionReply, ApiError>>;
}

pub struct ScopedConnectionRequest<H>(pub ConnectionContext, PhantomData<H>);

impl<S: Send + Sync, H: ProviderHost> FromRequestParts<S> for ScopedConnectionRequest<H> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let Extension(tenant) = Extension::<TenantScope>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::internal("missing gateway tenant context"))?;
        let Query(query) = Query::<InstanceQuery>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::bad_request("invalid provider query"))?;
        let directory = H::resolve_directory(&query, &parts.headers);
        Ok(Self(
            ConnectionContext {
                tenant,
                directory,
                headers: parts.headers.clone(),
                database: parts.extensions.get::<GlobalDatabase>().cloned(),
                browser_on_gateway_host: parts
                    .extensions
                    .get::<ConnectInfo<SocketAddr>>()
                    .is_some_and(|peer| peer.0.ip().is_loopback())
                    && !parts.headers.keys().any(|name| {
                        name == header::FORWARDED || name.as_str().starts_with("x-forwarded-")
                    }),
            },
            PhantomData,
        ))
    }
}

pub(super) fn router<S, H>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    H: ConnectionHost,
{
    Router::new()
        .route("/provider/auth", get(legacy_methods::<H>))
        .route("/provider/connection-methods", get(methods::<H>))
        .route("/provider/connections", get(list::<H>).post(connect::<H>))
        .route("/provider/connections/{connection_id}/select", post(select::<H>))
        .route("/provider/connections/{connection_id}", axum::routing::delete(disconnect::<H>))
        .route(
            "/provider/connections/flows/{method_id}/{flow_id}",
            get(flow_status::<H>).delete(cancel_flow::<H>),
        )
}

async fn methods<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
) -> impl IntoResponse {
    H::connection_request(context, ConnectionAction::Methods).await.map(Json)
}

#[derive(Serialize)]
struct LegacyMethod {
    #[serde(rename = "type")]
    kind: &'static str,
    label: String,
    id: String,
}

async fn legacy_methods<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
) -> Result<impl IntoResponse, ApiError> {
    let ConnectionReply::Methods(methods) =
        H::connection_request(context, ConnectionAction::Methods).await?
    else {
        return Err(ApiError::internal("invalid connection method response"));
    };
    let mut providers = BTreeMap::<_, Vec<_>>::new();
    for method in methods.into_iter().filter(|method| method.kind == ProviderConnectionKind::ApiKey)
    {
        providers.entry(method.provider_id).or_default().push(LegacyMethod {
            kind: "api",
            label: method.label,
            id: method.method_id,
        });
    }
    Ok(Json(providers))
}

async fn list<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
) -> impl IntoResponse {
    H::connection_request(context, ConnectionAction::List).await.map(Json)
}

async fn connect<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
    body: Result<Json<ProviderConnectRequest>, JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let Json(body) = body.map_err(|error| ApiError {
        status: error.status(),
        message: "invalid provider connection request".into(),
    })?;
    H::connection_request(context, ConnectionAction::Connect { request: body, select: false })
        .await
        .map(Json)
}

async fn select<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    H::connection_request(context, ConnectionAction::Select(id)).await.map(Json)
}

async fn disconnect<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    H::connection_request(context, ConnectionAction::Disconnect(id)).await.map(Json)
}

async fn flow_status<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
    Path((method_id, flow_id)): Path<(String, String)>,
) -> impl IntoResponse {
    H::connection_request(context, ConnectionAction::FlowStatus { method_id, flow_id })
        .await
        .map(Json)
}

async fn cancel_flow<H: ConnectionHost>(
    ScopedConnectionRequest(context, _): ScopedConnectionRequest<H>,
    Path((method_id, flow_id)): Path<(String, String)>,
) -> impl IntoResponse {
    H::connection_request(context, ConnectionAction::CancelFlow { method_id, flow_id })
        .await
        .map(Json)
}

pub(super) async fn no_store(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}
