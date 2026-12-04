//! Provider routes with the existing tenant/project context adapter.
use axum::{Router, http::HeaderMap};
use gateway_provider::{
    ConnectionAction, ConnectionContext, ConnectionHost, ConnectionReply, HostFuture,
    InstanceQuery, ProviderHost, SettingsProviderList,
};
use gateway_types::ApiError;
use vw_api_transport::id::TenantScope;

pub(super) struct Host;

impl ProviderHost for Host {
    fn settings_provider_list(
        refresh: bool,
        allow_local_credentials: bool,
    ) -> HostFuture<Result<SettingsProviderList, agent_provider::provider::CatalogError>> {
        Box::pin(async move {
            if allow_local_credentials {
                crate::provider::provider::ensure_host();
                return agent_provider::provider::settings_provider_list_for_local_gateway(refresh).await;
            }
            crate::provider::provider::settings_provider_list(refresh).await
        })
    }

    fn resolve_directory(query: &InstanceQuery, headers: &HeaderMap) -> String {
        crate::gateway::instance::resolve_directory(
            &crate::gateway::instance::InstanceQuery { directory: query.directory.clone() },
            headers,
        )
    }

    fn with_context<T: Send + 'static>(
        tenant: TenantScope,
        directory: String,
        action: impl FnOnce() -> HostFuture<Result<T, ApiError>> + Send + 'static,
    ) -> HostFuture<Result<T, ApiError>> {
        Box::pin(crate::session::ui_store::with_tenant_scope(
            tenant,
            crate::gateway::instance::with_instance(directory, action),
        ))
    }
}

impl ConnectionHost for Host {
    fn connection_request(
        context: ConnectionContext,
        action: ConnectionAction,
    ) -> HostFuture<Result<ConnectionReply, ApiError>> {
        Self::with_context(context.tenant.clone(), context.directory.clone(), move || {
            Box::pin(crate::provider::connections::dispatch(context, action))
        })
    }
}

pub(crate) fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let router = gateway_provider::router::<S, Host>();
    #[cfg(not(target_arch = "wasm32"))]
    let router = router.route(
        agent_gateway::api::media::PROVIDER_MEDIA_MODELS_PATH
            .strip_prefix("/v1")
            .expect("provider media contract prefix"),
        axum::routing::get(super::media::provider_models),
    );
    router.layer(axum::middleware::from_fn(crate::gateway::user_scope::provider_user))
}

#[cfg(test)]
use agent_provider as provider;
#[cfg(test)]
use axum::{Extension, Json, extract::Query};
#[cfg(test)]
use gateway_provider::ProviderListResponse;
#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
async fn provider_list(
    tenant: Extension<TenantScope>,
    query: Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<ProviderListResponse>, ApiError> {
    gateway_provider::provider_list::<Host>(
        tenant,
        query,
        headers,
        None,
        None,
        None,
        axum::http::Uri::from_static("/provider"),
    )
    .await
}

#[cfg(test)]
#[path = "../../../../../libs/gateway-provider/src/provider_tests.rs"]
mod provider_tests;
