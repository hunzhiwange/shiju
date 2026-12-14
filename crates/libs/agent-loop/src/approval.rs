use agent_approval::{ApprovalManager, ApprovalResponse};
use tokio::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const NON_CLI_APPROVAL_WAIT_TIMEOUT_SECS: u64 = 300;

const NON_CLI_APPROVAL_POLL_INTERVAL_MS: u64 = 250;

pub use tool_context::approval::{NonCliApprovalPrompt, NonCliApprovalContext};

tokio::task_local! {
    pub static TOOL_LOOP_NON_CLI_APPROVAL_CONTEXT: Option<NonCliApprovalContext>;
}

#[cfg(test)]
#[path = "approval_tests.rs"]
mod approval_tests;

pub async fn await_non_cli_approval_decision(
    mgr: &ApprovalManager,
    request_id: &str,
    sender: &str,
    channel_name: &str,
    reply_target: &str,
    cancellation_token: Option<&CancellationToken>,
) -> ApprovalResponse {
    let started = Instant::now();

    loop {
        if cancellation_token.is_some_and(CancellationToken::is_cancelled) {
            let _ =
                mgr.reject_non_cli_pending_request(request_id, sender, channel_name, reply_target);
            let _ = mgr.take_non_cli_pending_resolution(request_id);
            return ApprovalResponse::No;
        }

        if let Some(decision) = mgr.take_non_cli_pending_resolution(request_id) {
            return decision;
        }

        if !mgr.has_non_cli_pending_request(request_id) {
            return mgr.take_non_cli_pending_resolution(request_id).unwrap_or(ApprovalResponse::No);
        }

        if !agent_approval::is_acp_approval_channel(channel_name)
            && started.elapsed() >= Duration::from_secs(NON_CLI_APPROVAL_WAIT_TIMEOUT_SECS)
        {
            let _ =
                mgr.reject_non_cli_pending_request(request_id, sender, channel_name, reply_target);
            let _ = mgr.take_non_cli_pending_resolution(request_id);
            return ApprovalResponse::No;
        }

        tokio::time::sleep(Duration::from_millis(NON_CLI_APPROVAL_POLL_INTERVAL_MS)).await;
    }
}
