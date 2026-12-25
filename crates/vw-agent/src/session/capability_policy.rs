pub(crate) use session_engine::capability_policy::NativeAgentDefaults;
pub(crate) async fn native_agent_defaults(
    config: &crate::config::Config,
    key: &str,
    explicit_model: Option<&str>,
    workspace: &std::path::Path,
) -> anyhow::Result<Option<NativeAgentDefaults>> {
    session_engine::capability_policy::native_agent_defaults::<super::agent_binding::AdmissionHost>(
        config,
        key,
        explicit_model,
        workspace,
    )
    .await
}
