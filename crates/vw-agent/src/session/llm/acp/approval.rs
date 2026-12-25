use std::sync::Arc;

use acp_host_io::permissions::PermissionConfirmation;
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

use crate::agent::loop_::approval::await_non_cli_approval_decision;
use crate::approval::{ACP_APPROVAL_CHANNEL, ApprovalResponse};
use crate::gateway::api::handlers::cli_workbench::approval_changed;

pub(crate) struct PromptApproval<'a> {
    _binding: llm_runtime::acp::approval::PromptApproval<'a>,
}

impl<'a> PromptApproval<'a> {
    pub(super) fn bind(slot: &'a Mutex<Option<PermissionConfirmation>>, session_id: &str) -> Self {
        let context = crate::tools::current_tool_use_context().filter(|context| {
            !session_id.is_empty()
                && context.channel() == Some("desktop")
                && context.approval_manager().is_some()
                && context.non_cli_approval_context().is_some()
        });
        let cancellation = context
            .as_ref()
            .and_then(|context| context.abort_token())
            .map(CancellationToken::child_token)
            .unwrap_or_default();
        let prompt_cancellation = cancellation.clone();
        let confirmation = context.map(|context| {
            let session_id = session_id.to_owned();
            let tenant = crate::session::ui_store::current_tenant_scope();
            let confirm: PermissionConfirmation = Arc::new(move |title, arguments| {
                let context = context.clone();
                let tenant = tenant.clone();
                let session_id = session_id.clone();
                let cancellation = prompt_cancellation.clone();
                Box::pin(async move {
                    if cancellation.is_cancelled() {
                        return false;
                    }
                    let (Some(manager), Some(approval)) =
                        (context.approval_manager(), context.non_cli_approval_context())
                    else {
                        return false;
                    };
                    let arguments = crate::agent::loop_::scrub_credentials(&arguments.to_string());
                    let title = crate::agent::loop_::scrub_credentials(&title);
                    let request = manager.create_non_cli_pending_request(
                        "ACP",
                        &approval.sender,
                        ACP_APPROVAL_CHANNEL,
                        &session_id,
                        Some(title),
                        serde_json::from_str(&arguments)
                            .unwrap_or(serde_json::Value::String(arguments)),
                        context.message_id().map(str::to_owned),
                        Some(uuid::Uuid::new_v4().to_string()),
                    );
                    let pending =
                        agent_acp::prompt_approval::PendingPromptApproval::new(manager, request);
                    let request = pending.request();
                    approval_changed(
                        &tenant,
                        &session_id,
                        context.message_id(),
                        &request.request_id,
                        true,
                    );
                    let decision = await_non_cli_approval_decision(
                        manager,
                        &request.request_id,
                        &request.requested_by,
                        &request.requested_channel,
                        &request.requested_reply_target,
                        Some(&cancellation),
                    )
                    .await;
                    approval_changed(
                        &tenant,
                        &session_id,
                        context.message_id(),
                        &request.request_id,
                        false,
                    );
                    decision == ApprovalResponse::Yes
                })
            });
            confirm
        });
        Self {
            _binding: llm_runtime::acp::approval::PromptApproval::bind(
                slot,
                confirmation,
                cancellation,
            ),
        }
    }
}
