use std::path::Path;

use vw_api_task::TaskPlanRunRequest;
use vw_gateway_client::{GatewayStreamAttemptResult, GatewayStreamResume};

use cli_gateway_transport::gateway::{GatewayUiRuntime, block_on_gateway};
use cli_interaction_model::UiRuntimeEvent;
use cli_gateway_transport::stream_adapter::adapt_task_plan_run_event;

pub fn plan_run_request(
    query: &str,
    root: &Path,
    model: Option<String>,
    agent: Option<String>,
    acp_agent: Option<String>,
    parent_session_id: Option<String>,
) -> Result<TaskPlanRunRequest, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("plan/goal run requires a non-empty request".to_string());
    }
    let root =
        root.to_str().ok_or_else(|| "plan/goal workspace root is not valid UTF-8".to_string())?;
    Ok(TaskPlanRunRequest {
        query: query.to_string(),
        root: root.to_string(),
        model,
        agent,
        acp_agent,
        parent_session_id,
    })
}

pub fn stream_plan_run_resumable_blocking(
    runtime: &GatewayUiRuntime,
    request: &TaskPlanRunRequest,
    request_id: &str,
    mut on_event: impl FnMut(UiRuntimeEvent) -> bool,
) -> Result<GatewayStreamAttemptResult, String> {
    let resume = GatewayStreamResume { request_id: request_id.to_string(), last_event_id: None };
    let mut consumer_stopped = false;
    block_on_gateway(gateway_task_pool::GatewayTaskPoolClient::stream_task_plan_run_resumable(
        runtime.endpoint(),
        request,
        &resume,
        |event| {
            for event in adapt_task_plan_run_event(event.event) {
                if !on_event(event) {
                    consumer_stopped = true;
                    return false;
                }
            }
            true
        },
    ))
    .map(
        |result| {
            if consumer_stopped { GatewayStreamAttemptResult::CallerStopped } else { result }
        },
    )
}

pub fn validate_owned_plan_run(
    owned_request_id: Option<&str>,
    owned_task_id: Option<&str>,
    request_id: &str,
    task_id: &str,
) -> Result<(), String> {
    if request_id.trim().is_empty() || task_id.trim().is_empty() {
        return Err("plan-run stop requires non-empty request and task IDs".to_string());
    }
    if owned_request_id != Some(request_id) || owned_task_id != Some(task_id) {
        return Err("plan-run stop target is not owned by the active TUI run".to_string());
    }
    Ok(())
}

pub fn stop_owned_plan_run_blocking(
    runtime: &GatewayUiRuntime,
    owned_request_id: Option<&str>,
    owned_task_id: Option<&str>,
    request_id: &str,
    task_id: &str,
) -> Result<bool, String> {
    validate_owned_plan_run(owned_request_id, owned_task_id, request_id, task_id)?;
    let client = gateway_task_pool::GatewayTaskPoolClient::new(runtime.client().transport().clone());
    let stream_cancelled = block_on_gateway(client.task_plan_run_stream_stop(request_id))?;
    let status = block_on_gateway(client.task_plan_run_stop(task_id))?;
    Ok(stream_cancelled || status.status.is_terminal())
}
