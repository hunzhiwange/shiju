use super::message_ops::Host;
use axum::{
    Router,
    routing::{get, post, put},
};

#[tokio::test]
async fn acp_model_source_ui_http_persists_and_rejects_without_local_fallback() {
    let router = Router::new()
        .route("/session", post(super::session_ops::ui_session_create))
        .route("/acp-model-source/{agent}", post(super::acp_options::validate_source))
        .route("/session/{session_id}/acp-model-source", put(super::acp_options::set_source))
        .route("/session/{session_id}/acp-options", get(super::acp_options::get))
        .route("/chat/stream", post(super::stream::chat_stream))
        .merge(crate::gateway::api::handlers::provider::router())
        .layer(axum::Extension(vw_api_transport::TenantScope::default()));
    gateway_session::acp_source_acceptance::acp_model_source_ui_http_persists_and_rejects_without_local_fallback::<Host>(router).await;
}

#[tokio::test]
async fn acp_public_permission_options_reject_direct_put_and_chat_over_http() {
    let router = Router::new()
        .route("/session", post(super::session_ops::ui_session_create))
        .route("/session/{session_id}/acp-options", put(super::acp_options::set))
        .route("/chat/stream", post(super::stream::chat_stream));
    gateway_session::acp_source_acceptance::acp_public_permission_options_reject_direct_put_and_chat_over_http::<Host>(router).await;
}

mod acp_native_19_chat {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn acp_native_14_http_scope_preview_and_session_conflicts() {
        use crate::gateway::api::handlers::cli_workbench_tests::run_isolated_acp_peer_test;
        if !run_isolated_acp_peer_test(concat!(
            module_path!(),
            "::acp_native_14_http_scope_preview_and_session_conflicts"
        )).await {
            gateway_session::acp_source_acceptance::native_http::<Host>(native_router()).await;
        }
    }
}

pub(super) fn native_router() -> Router {
    let router = Router::new()
        .route("/session", post(super::session_ops::ui_session_create))
        .route("/acp-native-draft", post(super::acp_options::draft))
        .route(
            "/session/{session_id}/acp-options",
            get(super::acp_options::get).put(super::acp_options::set),
        )
        .route("/session/{session_id}/acp-model-source", put(super::acp_options::set_source))
        .route("/chat/stream", post(super::stream::chat_stream))
        .layer(axum::middleware::from_fn(gateway_session::native_ui::session_tenant_scope))
        .layer(axum::Extension(vw_api_transport::TenantScope::default()));
    let other = Router::new()
        .route("/other/acp-native-draft", post(super::acp_options::draft))
        .route("/other/session/{session_id}/acp-options", get(super::acp_options::get))
        .layer(axum::middleware::from_fn(gateway_session::native_ui::session_tenant_scope))
        .layer(axum::Extension(
            vw_api_transport::TenantScope::new("native-other", "test").unwrap(),
        ));
    router.merge(other)
}
