//! Legacy API-key routes forward writes and removals to the scoped provider host.

use super::*;
use axum::{
    Extension,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode},
};
use gateway_provider::{
    ConnectionContext, HostFuture, InstanceQuery, ProviderHost, SettingsProviderList,
};
use model_types::ProviderConnectionSummary;
use tower::ServiceExt;
use vw_api_transport::{TenantScope, UserId};

struct Host;

impl ProviderHost for Host {
    fn settings_provider_list(
        _: bool,
        _: bool,
    ) -> HostFuture<Result<SettingsProviderList, gateway_provider::SettingsProviderError>> {
        unreachable!()
    }

    fn resolve_directory(query: &InstanceQuery, _: &HeaderMap) -> String {
        query.directory.clone().unwrap()
    }

    fn with_context<T: Send + 'static>(
        _: TenantScope,
        _: String,
        action: impl FnOnce() -> HostFuture<Result<T, ApiError>> + Send + 'static,
    ) -> HostFuture<Result<T, ApiError>> {
        action()
    }
}

impl ConnectionHost for Host {
    fn connection_request(
        context: ConnectionContext,
        action: ConnectionAction,
    ) -> HostFuture<Result<ConnectionReply, ApiError>> {
        Box::pin(async move {
            assert_eq!(context.tenant.user_id().as_ref(), "alice");
            assert_eq!(context.directory, "/work");
            match action {
                ConnectionAction::Connect { request, select: true } => {
                    assert_eq!(request.provider_id, "openai");
                    assert_eq!(request.method_id, API_KEY_METHOD_ID);
                    assert_eq!(request.input, serde_json::json!({"key":"fixture-key"}));
                    Ok(ConnectionReply::Connect(ProviderConnectResult::Connected {
                        connection: ProviderConnectionSummary {
                            inference_available: None,
                            account_provider: None,
                            account_scope: None,
                            billing_unit: None,
                            connection_id: "connection".into(),
                            provider_id: request.provider_id,
                            method_id: request.method_id,
                            selected: true,
                        },
                    }))
                }
                ConnectionAction::RemoveApiKey(provider) => {
                    assert_eq!(provider, "openai");
                    Ok(ConnectionReply::Removed(true))
                }
                _ => panic!("unexpected provider action"),
            }
        })
    }
}

async fn request(method: Method, body: &'static str) -> axum::response::Response {
    let tenant = TenantScope::default().with_user_id(UserId::new("alice").unwrap());
    router::<(), Host>()
        .layer(Extension(tenant))
        .oneshot(
            Request::builder()
                .method(method)
                .uri("/auth/openai?directory=%2Fwork")
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn legacy_api_key_operations_use_scoped_host() {
    let response = request(Method::PUT, r#"{"type":"api","key":"fixture-key"}"#).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
    let response = request(Method::DELETE, "").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn legacy_auth_rejects_unsupported_and_invalid_credentials() {
    let response =
        request(Method::PUT, r#"{"type":"wellknown","key":"name","token":"fixture-token"}"#).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let response =
        request(Method::PUT, r#"{"type":"api","key":"fixture-secret","principal":"bob"}"#).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = axum::body::to_bytes(response.into_body(), 1024).await.unwrap();
    assert!(!String::from_utf8_lossy(&body).contains("fixture-secret"));
}
