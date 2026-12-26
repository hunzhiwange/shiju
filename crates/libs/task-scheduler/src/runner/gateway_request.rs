use anyhow::Result;
use serde_json::{Map, Value, json};
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_agent_scheduler::TASK_MODEL_ACP_NATIVE;
use vw_api_chat::chat::{GatewayChatStreamRequest, SCHEDULER_EXECUTION_SESSION_PREFIX, SCHEDULER_HANDOFF_OPTION};
use vw_api_transport::common::TimestampMs;
use crate::domain::{RunId, TaskId};
use crate::runner::local::LocalAgentExecutionRequest;
use crate::store::AgentSchedulerStore;
use crate::store::logs::AppendAgentTaskLogRequest;
pub(crate) const GATEWAY_STREAM_DELTA_LOG_LIMIT: usize = 280;
pub(crate) const GATEWAY_STREAM_FIELD_LOG_LIMIT: usize = 160;
pub fn append_gateway_stream_payload_task_log(
    store: &AgentSchedulerStore,
    project_path: &(impl crate::store::AgentSchedulerStorageContext + ?Sized),
    task_id: &TaskId,
    run_id: &RunId,
    timestamp_ms: TimestampMs,
    payload: &Value,
) -> Result<()> {
    for message in gateway_stream_payload_log_messages(payload) {
        store.append_task_log(
            project_path,
            AppendAgentTaskLogRequest {
                task_id: task_id.clone(),
                run_id: Some(run_id.clone()),
                timestamp_ms,
                from_status: None,
                to_status: None,
                from_status_key: None,
                to_status_key: None,
                message,
            },
        )?;
    }
    Ok(())
}

pub fn gateway_stream_payload_log_messages(payload: &Value) -> Vec<String> {
    match payload.get("type").and_then(Value::as_str) {
        Some("task_plan.event") => {
            let Some(event) = payload.get("event") else { return Vec::new() };
            let Some(kind) = event["type"].as_str() else { return Vec::new() };
            let session = event["session_id"].as_str().unwrap_or_default();
            let subtask = event["subtask_id"].as_str().unwrap_or_default();
            let batch = event["batch"].as_u64().map(|value| value.to_string()).unwrap_or_default();
            let outcome = match event["success"].as_bool() {
                Some(true) => "succeeded",
                Some(false) => "failed",
                None => event["status"].as_str().unwrap_or_default(),
            };
            let fields = [batch.as_str(), subtask, session, outcome]
                .into_iter()
                .filter(|value| !value.is_empty())
                .map(|value| truncate_log_text(value, GATEWAY_STREAM_FIELD_LOG_LIMIT))
                .collect::<Vec<_>>()
                .join(" ");
            vec![format!("task plan {kind} {fields}").trim_end().to_owned()]
        }
        Some("chat.step_start") => vec![gateway_stream_step_message(
            payload,
            "started",
            payload.get("model").and_then(Value::as_str).and_then(non_empty_str).map(|model| {
                format!(" model={}", truncate_log_text(model, GATEWAY_STREAM_FIELD_LOG_LIMIT))
            }),
        )],
        Some("chat.step_finish") => vec![gateway_stream_step_message(
            payload,
            "finished",
            payload.get("finish_reason").and_then(Value::as_str).and_then(non_empty_str).map(
                |reason| {
                    format!(
                        " finish_reason={}",
                        truncate_log_text(reason, GATEWAY_STREAM_FIELD_LOG_LIMIT)
                    )
                },
            ),
        )],
        Some("chat.post_tool_round") => {
            vec![gateway_stream_step_message(payload, "completed tool round", None)]
        }
        Some("chat.error") => payload
            .get("error")
            .and_then(Value::as_str)
            .and_then(non_empty_str)
            .map(|error| {
                format!(
                    "gateway stream error: {}",
                    truncate_log_text(error, GATEWAY_STREAM_DELTA_LOG_LIMIT)
                )
            })
            .into_iter()
            .collect(),
        Some("chat.done") => vec!["gateway stream completed".to_string()],
        _ => Vec::new(),
    }
}

pub fn gateway_stream_step_message(payload: &Value, action: &str, suffix: Option<String>) -> String {
    let step_index =
        i64_field(payload, "step_index").map_or_else(|| "?".to_string(), |value| value.to_string());
    format!("gateway stream step {step_index} {action}{}", suffix.unwrap_or_default())
}

pub fn truncate_log_text(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let mut truncated: String = trimmed.chars().take(keep).collect();
    truncated.push_str("...");
    truncated
}

pub fn gateway_local_agent_stream_request(
    request: &LocalAgentExecutionRequest,
) -> GatewayChatStreamRequest {
    let native_model = request.model.as_deref() == Some(TASK_MODEL_ACP_NATIVE);
    let cli_local = native_model && request.acp_agent.is_some();
    let agent = if cli_local && request.workflow_execution.is_none() {
        None
    } else {
        request.agent.as_deref()
    };
    let mut options = gateway_local_agent_options(request.workspace.path.clone());
    if let Some(handoff) = &request.workflow_execution {
        options.insert(SCHEDULER_HANDOFF_OPTION.into(), json!(handoff));
    } else if let Some(selection) = &request.acp_native_selection {
        options.insert(vw_api_acp_model::native_options::ACP_NATIVE_SELECTION.into(), json!(selection));
    }
    if let Some(agent) = agent {
        options.insert("agent".to_string(), json!(agent));
    }
    if request.acp_agent.is_some() {
        options.insert("acp_force_new_session".to_string(), json!(true));
        options.insert("acp_close_client_after_request".to_string(), json!(true));
        options.insert("acp_history_strategy".to_string(), json!("discard"));
        options.insert("acp_history_recent_count".to_string(), json!(1));
        options.insert("full_access".to_string(), json!(false));
        options.insert("acp_permission_mode".to_string(), json!("approve-reads"));
        options.insert("acp_non_interactive_permissions".to_string(), json!("deny"));
    }

    GatewayChatStreamRequest {
        acp_model_source: request.workflow_execution.as_ref()
            .and_then(|handoff| handoff.acp_model_source)
            .unwrap_or(if cli_local { AcpModelSource::CliLocal } else { AcpModelSource::SessionModel }),
        session_id: Some(gateway_execution_session_id(&request.task_id, &request.run_id).into()),
        messages: vec![json!({ "role": "user", "content": request.prompt.clone() })],
        system: None,
        model: request.model.clone().filter(|_| !native_model),
        reasoning_effort: request.reasoning_effort,
        agent: agent.map(str::to_owned).or_else(|| {
            request.acp_agent.as_ref().map(|backend| format!("acp-{backend}"))
        }),
        allowed_tools: None,
        acp_allowed_tools: None,
        options: Some(Value::Object(options)),
    }
}

pub fn gateway_execution_session_id(task_id: &TaskId, run_id: &RunId) -> String {
    format!("{SCHEDULER_EXECUTION_SESSION_PREFIX}{}-{}", task_id.as_str(), run_id.as_str())
}

pub fn gateway_local_agent_options(cwd: String) -> Map<String, Value> {
    let mut options = Map::new();
    options.insert("cwd".to_string(), json!(cwd));
    options
}

pub fn i64_field(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_i64)
}

pub fn non_empty_str(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}
