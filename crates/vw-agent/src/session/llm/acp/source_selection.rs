//! Bind source selection to the trusted host catalog and tenant.
impl llm_runtime::acp::source_selection::SelectionHost for super::request::RuntimeHost {
    fn annotate_model_source(options: &mut vw_api_acp_model::acp_session::AcpSessionOptions, agent: &str) { super::controls::annotate_model_source(options, agent); }
    fn resolve_model(
        model: Option<String>,
        agent: &str,
    ) -> llm_runtime::acp::host::HostFuture<'_, Result<model_types::Model, String>> {
        Box::pin(async move {
            super::super::prompt::ensure_host();
            if llm_runtime::prompt::is_auto_model_request(model.as_deref()) {
                let options =
                    serde_json::json!({"acp_agent": agent, "acp_model_source": "session_model"});
                return llm_runtime::prompt::resolve_auto_model("", &options, true).await;
            }
            llm_runtime::prompt::resolve_model(model).await
        })
    }
    fn provider(
        model: &model_types::Model,
    ) -> llm_runtime::acp::host::HostFuture<'_, anyhow::Result<Option<model_types::Info>>> {
        use crate::provider::provider;
        Box::pin(async move {
            let id = &model.provider_id;
            Ok(if let Some(connection) = model.connection() {
                provider::get_provider_for_connection(id, &connection.id).await?
            } else {
                provider::get_provider(id).await?
            })
        })
    }
}
pub(crate) async fn select(session: &str, directory: &str, update: vw_api_acp_model::acp_model_source::AcpModelSourceUpdate) -> Result<vw_api_acp_model::acp_session::AcpSessionOptions, String> {
    llm_runtime::acp::source_selection::select::<super::request::RuntimeHost>(session, directory, update).await
}

pub(crate) async fn validate(
    session: &str,
    update: &vw_api_acp_model::acp_model_source::AcpModelSourceUpdate,
) -> Result<vw_api_acp_model::acp_session::AcpSessionOptions, String> {
    llm_runtime::acp::source_selection::validate::<super::request::RuntimeHost>(session, update).await
}
