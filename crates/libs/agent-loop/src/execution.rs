use crate::dispatcher::ParsedToolCall;
use crate::core::errors::ToolLoopCancelled;
use agent_util::credentials::scrub_credentials;
use agent_observability::{Observer, ObserverEvent};
use tool_types::{Tool, ToolCallResult, ToolCallTelemetry, ToolResult};
use tool_services::scheduler::{PendingToolCall, ScheduledToolBatch};
use tool_context::{context::ToolUseContext, host::ContextHost};
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use vw_api_tools::{PermissionRequestDto, ToolResultDto};



async fn execute_one_tool<H: ContextHost>(
    call: &PendingToolCall,
    tools_registry: &[Box<dyn Tool>],
    observer: &dyn Observer,
    tool_use_context: Arc<ToolUseContext<H>>,
    cancellation_token: Option<&CancellationToken>,
) -> Result<ToolExecutionOutcome> {
    observer.record_event(&ObserverEvent::ToolCallStart { tool: call.name.clone() });
    let start = Instant::now();

    let execution = if let Some(token) = cancellation_token {
        tokio::select! {
            () = token.cancelled() => return Err(ToolLoopCancelled.into()),
            result = tool_context::executor::execute_tool_from_registry(
                tools_registry,
                call.name.as_str(),
                call.arguments.clone(),
                tool_use_context,
            ) => result,
        }
    } else {
        tool_context::executor::execute_tool_from_registry(
            tools_registry,
            call.name.as_str(),
            call.arguments.clone(),
            tool_use_context,
        )
        .await
    };

    match execution {
        Ok(executed) => {
            let duration = executed.duration;
            let success = executed.result.is_success();
            observer.record_event(&ObserverEvent::ToolCall {
                tool: executed.tool_name.clone(),
                duration,
                success,
            });

            if success {
                let output = scrub_credentials(&executed.result.model_text());
                let result_dto = tool_result_dto_from_call_result(
                    &executed.tool_name,
                    call.tool_call_id.as_deref(),
                    &executed.result,
                    duration,
                );
                return Ok(ToolExecutionOutcome {
                    tool_name: executed.tool_name,
                    output: output.clone(),
                    success: true,
                    error_reason: None,
                    result_dto: Some(result_dto),
                    duration,
                });
            }

            let reason =
                executed.result.error_text().unwrap_or_else(|| executed.result.model_text());
            let scrubbed_reason = scrub_credentials(&reason);
            let result_dto = tool_result_dto_from_call_result(
                &executed.tool_name,
                call.tool_call_id.as_deref(),
                &executed.result,
                duration,
            );
            Ok(ToolExecutionOutcome {
                tool_name: executed.tool_name,
                output: format!("Error: {scrubbed_reason}"),
                success: false,
                error_reason: Some(scrubbed_reason.clone()),
                result_dto: Some(result_dto),
                duration,
            })
        }
        Err(denied) => {
            let tool_context::ToolCallError::Denied { .. } = &denied else {
                let tool_context::ToolCallError::Failed(reason) = denied else {
                    unreachable!();
                };
                let duration = start.elapsed();
                let scrubbed_reason = scrub_credentials(&reason);
                let result_dto = legacy_result_dto(
                    &call.name,
                    call.tool_call_id.as_deref(),
                    false,
                    Some(scrubbed_reason.clone()),
                    None,
                    duration,
                );
                observer.record_event(&ObserverEvent::ToolCall {
                    tool: call.name.clone(),
                    duration,
                    success: false,
                });
                return Ok(ToolExecutionOutcome {
                    tool_name: call.name.clone(),
                    output: scrubbed_reason.clone(),
                    success: false,
                    error_reason: Some(scrubbed_reason.clone()),
                    result_dto: Some(result_dto),
                    duration,
                });
            };
            let duration = start.elapsed();
            let scrubbed_reason = scrub_credentials(denied.message());
            let result_dto = legacy_result_dto(
                &call.name,
                call.tool_call_id.as_deref(),
                false,
                Some(scrubbed_reason.clone()),
                denied.permission_request().cloned(),
                duration,
            );
            observer.record_event(&ObserverEvent::ToolCall {
                tool: call.name.clone(),
                duration,
                success: false,
            });
            Ok(ToolExecutionOutcome {
                tool_name: call.name.clone(),
                output: scrubbed_reason.clone(),
                success: false,
                error_reason: Some(scrubbed_reason.clone()),
                result_dto: Some(result_dto),
                duration,
            })
        }
    }
}

fn legacy_result_dto(
    tool_name: &str,
    tool_call_id: Option<&str>,
    success: bool,
    error: Option<String>,
    permission_request: Option<PermissionRequestDto>,
    duration: Duration,
) -> ToolResultDto {
    let mut result =
        ToolCallResult::from_legacy_result(ToolResult { success, output: String::new(), error });
    result.permission_request = permission_request;
    tool_result_dto_from_call_result(tool_name, tool_call_id, &result, duration)
}

fn tool_result_dto_from_call_result(
    tool_name: &str,
    tool_call_id: Option<&str>,
    result: &ToolCallResult,
    duration: Duration,
) -> ToolResultDto {
    let mut enriched = result.clone();
    let telemetry = enriched.telemetry.get_or_insert_with(ToolCallTelemetry::default);
    telemetry.success = result.is_success();
    telemetry.attributes.insert(
        "duration_ms".to_string(),
        Value::from(u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)),
    );
    telemetry.attributes.insert("duration_secs".to_string(), json!(duration.as_secs()));
    enriched.to_dto_with_meta(Some(tool_name), tool_call_id)
}

pub struct ToolExecutionOutcome {
    pub tool_name: String,
    pub output: String,
    pub success: bool,
    pub error_reason: Option<String>,
    pub result_dto: Option<ToolResultDto>,
    pub duration: Duration,
}

pub fn schedule_tool_batches(
    tool_calls: &[ParsedToolCall],
    tools_registry: &[Box<dyn Tool>],
) -> Vec<ScheduledToolBatch> {
    let pending: Vec<PendingToolCall> = tool_calls
        .iter()
        .map(|call| PendingToolCall {
            name: call.name.clone(),
            arguments: call.arguments.clone(),
            tool_call_id: call.tool_call_id.clone(),
        })
        .collect();
    tool_services::scheduler::schedule_tool_calls(&pending, tools_registry)
}

pub async fn execute_tools_parallel<H: ContextHost>(
    tool_calls: &[PendingToolCall],
    tools_registry: &[Box<dyn Tool>],
    observer: &dyn Observer,
    tool_use_context: Arc<ToolUseContext<H>>,
    cancellation_token: Option<&CancellationToken>,
) -> Result<Vec<ToolExecutionOutcome>> {
    let futures: Vec<_> = tool_calls
        .iter()
        .map(|call| {
            execute_one_tool(
                call,
                tools_registry,
                observer,
                tool_use_context.clone(),
                cancellation_token,
            )
        })
        .collect();

    let results = futures_util::future::join_all(futures).await;
    results.into_iter().collect()
}

pub async fn execute_tools_sequential<H: ContextHost>(
    tool_calls: &[PendingToolCall],
    tools_registry: &[Box<dyn Tool>],
    observer: &dyn Observer,
    tool_use_context: Arc<ToolUseContext<H>>,
    cancellation_token: Option<&CancellationToken>,
) -> Result<Vec<ToolExecutionOutcome>> {
    let mut outcomes = Vec::with_capacity(tool_calls.len());

    for call in tool_calls {
        outcomes.push(
            execute_one_tool(
                call,
                tools_registry,
                observer,
                tool_use_context.clone(),
                cancellation_token,
            )
            .await?,
        );
    }

    Ok(outcomes)
}

pub fn should_execute_tools_in_parallel(
    tool_calls: &[ParsedToolCall],
    tools_registry: &[Box<dyn Tool>],
) -> bool {
    let batches = schedule_tool_batches(tool_calls, tools_registry);
    matches!(
        batches.as_slice(),
        [ScheduledToolBatch { mode: tool_services::scheduler::ScheduledToolBatchMode::Parallel, .. }]
    )
}

#[cfg(test)]
#[path = "execution_dto_tests.rs"]
mod dto_tests;

#[cfg(test)]
#[path = "execution_scheduling_tests.rs"]
mod scheduling_tests;

pub fn schedule_parsed_tool_batches(
    calls: &[crate::parsing::ParsedToolCall],
    registry: &[Box<dyn Tool>],
) -> Vec<tool_services::scheduler::ScheduledToolBatch> {
    let calls: Vec<_> = calls.iter().map(|call| crate::dispatcher::ParsedToolCall {
        name: call.name.clone(), arguments: call.arguments.clone(), tool_call_id: call.tool_call_id.clone(),
    }).collect();
    schedule_tool_batches(&calls, registry)
}
