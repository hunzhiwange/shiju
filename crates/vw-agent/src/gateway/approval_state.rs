#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use agent_gateway::approval_state::{
    approval_managers_for_tenant, clear_approval_manager_for_directory,
};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use agent_gateway::approval_state::{
    ACP_APPROVAL_CHANNEL, approval_managers_for_tenant, clear_approval_manager_for_directory,
};

pub(crate) async fn approval_manager_for_current_instance()
-> std::sync::Arc<agent_approval::ApprovalManager> {
    agent_gateway::approval_state::approval_manager_for_current_instance(
        crate::session::ui_store::current_tenant_scope(),
    )
    .await
}
