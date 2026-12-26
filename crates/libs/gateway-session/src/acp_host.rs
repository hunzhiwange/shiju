use vw_api_acp_model::native_options::{AcpNativeDraft, AcpNativeResponse, AcpNativeSelection, AcpNativeSessionUpdate};
use vw_api_acp_model::{acp_session::{AcpSessionOptions, AcpSessionSelection}, acp_model_source::AcpModelSourceUpdate};
use session_engine::agent_binding::AgentBinding;
use std::future::Future;
use crate::message_host::MessageHost;
pub trait AcpHost: MessageHost {
    fn native_draft(
        draft: AcpNativeDraft, backend: String, directory: String, form: String,
        intent: Option<AcpNativeSelection>,
    ) -> impl Future<Output = AcpNativeResponse> + Send;
    fn native_session(
        session: &str, directory: &str, backend: &str, update: Option<AcpNativeSessionUpdate>,
    ) -> impl Future<Output = AcpNativeResponse> + Send;
    fn annotate_model_source(options: &mut AcpSessionOptions, agent: &str);
    fn read_options(session: &str, directory: &str) -> impl Future<Output = Result<AcpSessionOptions, String>> + Send;
    fn select_option(session: &str, directory: &str, selection: AcpSessionSelection) -> impl Future<Output = Result<AcpSessionOptions, String>> + Send;
    fn select_model_source(session: &str, directory: &str, update: AcpModelSourceUpdate) -> impl Future<Output = Result<AcpSessionOptions, String>> + Send;
    fn validate_model_source(session: &str, update: &AcpModelSourceUpdate) -> impl Future<Output = Result<AcpSessionOptions, String>> + Send;
    fn load_binding(project: &str, session: &str) -> impl Future<Output = anyhow::Result<Option<AgentBinding>>> + Send;
    fn save_binding(project: &str, session: &str, binding: &AgentBinding) -> impl Future<Output = anyhow::Result<()>> + Send;
    fn fork_started(project: &str, session: &str) -> impl Future<Output = anyhow::Result<Option<bool>>> + Send;
    fn agent(name: &str) -> impl Future<Output = Option<config_agent::DelegateAgentConfig>> + Send;
}
