use crate::processor_events::StreamEvent;
use session_port::{ToolCallStatus, ToolEvent, ToolEventKind};
use crate::processor_clock::now_ms;
use crate::llm_stream as llm;
use tool_types::ToolSpec;
use serde_json::Value;
use std::time::Duration;
use web_time::Instant;

const DEFAULT_LLM_STEP_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
pub use crate::llm_step::LlmStep;

pub fn is_acp_request(options: &Value) -> bool {
    options.get("acp_test").and_then(Value::as_bool).unwrap_or(false)
        || options
            .get("acp_agent")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
}

pub use crate::recovery::is_acp_retryable_error;

pub use crate::request_overflow::llm_error_message;
pub use crate::request_overflow::{
    is_prompt_too_long_error, input_length_range_max, is_request_too_long_error,
};

pub fn llm_step_retry_allowed(error: &str, is_acp: bool) -> bool {
    crate::recovery::retry_allowed(error, is_acp)
}

pub const STREAM_CONSUMER_STOPPED_ERR: &str = "stream consumer stopped";

fn request_stream_abort(abort_tx: &tokio::sync::watch::Sender<bool>) {
    let _ = abort_tx.send(true);
}

pub fn emit_stream_event(
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    abort_tx: &tokio::sync::watch::Sender<bool>,
    event: StreamEvent,
) -> Result<(), String> {
    if on_event(event) {
        return Ok(());
    }

    request_stream_abort(abort_tx);
    Err(STREAM_CONSUMER_STOPPED_ERR.to_string())
}

pub trait LlmStreamHost {
    fn spawn(session_id: String, messages: Vec<Value>, system: Vec<String>, model: Option<String>, options: Value, tools: std::collections::HashMap<String, ToolSpec>, abort_rx: tokio::sync::watch::Receiver<bool>, tx: std::sync::mpsc::Sender<crate::llm_stream::StreamEvent>) -> std::thread::JoinHandle<()>;
}
pub fn collect_llm_step_from_stream(
    rx: std::sync::mpsc::Receiver<llm::StreamEvent>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    abort_tx: &tokio::sync::watch::Sender<bool>,
    idle_timeout: std::time::Duration,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    collect_llm_step(rx, on_event, abort_tx, idle_timeout, cancellation, false)
}

fn collect_llm_step(
    rx: std::sync::mpsc::Receiver<llm::StreamEvent>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    abort_tx: &tokio::sync::watch::Sender<bool>,
    idle_timeout: Duration,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
    employee: bool,
) -> Result<LlmStep, String> {
    const FLUSH_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(33);
    const FLUSH_MIN_CHARS: usize = 1024;

    let mut reasoning_content = String::new();
    let mut text = String::new();
    #[cfg(not(target_arch = "wasm32"))]
    let mut call_collector = crate::native_call_collector::NativeCallCollector::default();
    let mut tool_calls: Vec<crate::processor_events::ToolCall> = Vec::new();
    let mut saw_tool_calls = false;
    let mut full_messages: Vec<serde_json::Value> = Vec::new();

    let mut pending = String::new();
    let mut pending_reasoning = String::new();
    let mut last_flush = Instant::now();
    let mut last_reasoning_flush = Instant::now();
    let mut content_started = false;
    let mut text_delta_emitted = false;
    let mut reasoning_delta_emitted = false;
    let mut thinking_open = false;
    let mut streamed_reasoning_len = 0;

    let mut saw_event = false;
    let mut monitor_idle = true;
    let mut last_event = Instant::now();
    let completion = loop {
        if cancellation.is_some_and(|token| token.is_cancelled()) {
            request_stream_abort(abort_tx);
            return Err("执行已取消".into());
        }
        let ev = match rx.recv_timeout(idle_timeout.min(Duration::from_millis(50))) {
            Ok(v) => {
                saw_event = true;
                last_event = Instant::now();
                v
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                if !monitor_idle || last_event.elapsed() < idle_timeout =>
            {
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if !pending.is_empty() {
                    let chunk = std::mem::take(&mut pending);
                    emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                }
                if !pending_reasoning.is_empty() {
                    let chunk = std::mem::take(&mut pending_reasoning);
                    emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                }
                if thinking_open {
                    emit_stream_event(
                        on_event,
                        abort_tx,
                        StreamEvent::Delta("</think>\n\n".to_string()),
                    )?;
                }
                request_stream_abort(abort_tx);
                let message = "模型响应超时".to_string();
                if saw_tool_calls {
                    let mut error = crate::message::AssistantError::Unknown { message };
                    crate::replay_safety::prevent_error_replay(&mut error);
                    return Err(serde_json::to_string(&error).expect("assistant error serializes"));
                }
                return Err(message);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break None,
        };

        match ev {
            llm::StreamEvent::AcpStarted => monitor_idle = false,
            llm::StreamEvent::Delta(delta) => {
                if delta.is_empty() {
                    continue;
                }
                if !content_started {
                    content_started = true;
                    if thinking_open {
                        if !pending_reasoning.is_empty() {
                            let chunk = std::mem::take(&mut pending_reasoning);
                            emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                        }
                        emit_stream_event(
                            on_event,
                            abort_tx,
                            StreamEvent::Delta("</think>\n\n".to_string()),
                        )?;
                        thinking_open = false;
                    }
                }
                text.push_str(&delta);
                pending.push_str(&delta);
                if !text_delta_emitted
                    || pending.len() >= FLUSH_MIN_CHARS
                    || last_flush.elapsed() >= FLUSH_MIN_INTERVAL
                {
                    let chunk = std::mem::take(&mut pending);
                    last_flush = Instant::now();
                    emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                    text_delta_emitted = true;
                }
            }
            llm::StreamEvent::ReasoningDelta(delta) => {
                if delta.is_empty() {
                    continue;
                }
                reasoning_content.push_str(&delta);
                if !content_started {
                    streamed_reasoning_len = reasoning_content.len();
                    if !thinking_open {
                        pending_reasoning.push_str("<think>");
                        thinking_open = true;
                    }
                    pending_reasoning.push_str(&delta);
                    if !reasoning_delta_emitted
                        || pending_reasoning.len() >= FLUSH_MIN_CHARS
                        || last_reasoning_flush.elapsed() >= FLUSH_MIN_INTERVAL
                    {
                        let chunk = std::mem::take(&mut pending_reasoning);
                        last_reasoning_flush = Instant::now();
                        emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                        reasoning_delta_emitted = true;
                    }
                }
            }
            llm::StreamEvent::ToolCalls(calls) => {
                saw_tool_calls |= !calls.is_empty();
                #[cfg(not(target_arch = "wasm32"))]
                for call in &calls {
                    call_collector.record(call.clone()).map_err(|error| error.to_string())?;
                }
                let mut ids = std::collections::HashSet::new();
                tool_calls = calls.into_iter().filter(|call| ids.insert(call.id.clone())).collect();
            }
            llm::StreamEvent::RemoteToolUpdate { call_id, name, is_initial, payload } => {
                if !pending.is_empty() {
                    let chunk = std::mem::take(&mut pending);
                    emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                }
                let status = match payload.get("status").and_then(Value::as_str) {
                    Some("running") => ToolCallStatus::Running,
                    Some("waiting") => ToolCallStatus::Waiting,
                    Some("completed") => ToolCallStatus::Completed,
                    Some("error" | "failed") => ToolCallStatus::Failed,
                    Some("denied") => ToolCallStatus::Denied,
                    Some("cancelled") => ToolCallStatus::Cancelled,
                    Some(other) => ToolCallStatus::Other(other.to_string()),
                    None => ToolCallStatus::Other("unknown".to_string()),
                };
                let kind = match (&status, is_initial) {
                    (_, true) => ToolEventKind::Start,
                    (ToolCallStatus::Running | ToolCallStatus::Waiting, false) => {
                        ToolEventKind::Update
                    }
                    _ => ToolEventKind::Complete,
                };
                emit_stream_event(
                    on_event,
                    abort_tx,
                    StreamEvent::Tool(ToolEvent {
                        call_id,
                        name,
                        kind,
                        status,
                        occurred_ms: now_ms(),
                        payload,
                    }),
                )?;
            }
            llm::StreamEvent::FullMessages(msgs) => {
                full_messages = msgs;
            }
            llm::StreamEvent::Done { usage, finish_reason } => {
                break Some((usage, finish_reason));
            }
            llm::StreamEvent::Error(mut e) => {
                if !pending.is_empty() {
                    let chunk = std::mem::take(&mut pending);
                    emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                }
                if !pending_reasoning.is_empty() {
                    let chunk = std::mem::take(&mut pending_reasoning);
                    emit_stream_event(on_event, abort_tx, StreamEvent::Delta(chunk))?;
                }
                if thinking_open {
                    emit_stream_event(
                        on_event,
                        abort_tx,
                        StreamEvent::Delta("</think>\n\n".to_string()),
                    )?;
                }
                if saw_tool_calls {
                    crate::replay_safety::prevent_error_replay(&mut e);
                }
                return Err(
                    serde_json::to_string(&e).unwrap_or_else(|_| "模型调用失败".to_string())
                );
            }
        }
    };

    if !pending.is_empty() {
        emit_stream_event(on_event, abort_tx, StreamEvent::Delta(pending))?;
    }

    if !pending_reasoning.is_empty() {
        emit_stream_event(on_event, abort_tx, StreamEvent::Delta(pending_reasoning))?;
    }

    if thinking_open {
        emit_stream_event(on_event, abort_tx, StreamEvent::Delta("</think>\n\n".to_string()))?;
    }

    let late_reasoning = &reasoning_content[streamed_reasoning_len..];
    if !late_reasoning.trim().is_empty() {
        emit_stream_event(
            on_event,
            abort_tx,
            StreamEvent::Delta(format!("\n\n<think>{}</think>\n\n", late_reasoning.trim_end())),
        )?;
    }

    let Some((usage, finish_reason)) = completion else {
        // A closed producer alone does not prove a network outage. Only a
        // completely empty stream may use the bounded service retry budget.
        let message = "模型响应流中断".to_string();
        let mut error = if !saw_event && !employee {
            crate::message::AssistantError::APIError {
                message,
                status_code: None,
                is_retryable: true,
                response_headers: None,
                response_body: None,
                metadata: None,
            }
        } else {
            crate::message::AssistantError::Unknown { message }
        };
        if saw_tool_calls {
            crate::replay_safety::prevent_error_replay(&mut error);
        }
        return Err(serde_json::to_string(&error).expect("assistant error serializes"));
    };

    if text.trim().is_empty() && tool_calls.is_empty()
        && !(employee && finish_reason.as_deref() == Some("cancelled"))
    {
        return Err("模型未返回内容".to_string());
    }

    Ok(LlmStep { usage, finish_reason, reasoning_content, text, tool_calls, full_messages })
}

pub fn run_llm_step<H: LlmStreamHost>(
    session_id: &str,
    messages: &[serde_json::Value],
    system: &[String],
    model: Option<String>,
    options: &serde_json::Value,
    available_tools: &[ToolSpec],
    allowed_tools: &std::collections::HashSet<String>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    let (tx, rx) = std::sync::mpsc::channel::<llm::StreamEvent>();
    let (abort_tx, abort_rx) = tokio::sync::watch::channel(false);

    let session_id = session_id.to_string();
    let messages = messages.to_vec();
    let system = system.to_vec();
    let options = options.clone();
    let available_tools = available_tools.to_vec();

    let tools = available_tools
        .into_iter()
        .filter(|s| allowed_tools.contains(&s.id))
        .map(|s| (s.id.clone(), s))
        .collect::<std::collections::HashMap<_, _>>();

    let employee = llm_runtime::stream::requests_employee_acp(&options);
    let stream_task =
        H::spawn(session_id, messages, system, model, options, tools, abort_rx, tx);

    let result = collect_llm_step(
        rx,
        on_event,
        &abort_tx,
        DEFAULT_LLM_STEP_IDLE_TIMEOUT,
        cancellation,
        employee,
    );
    if result.is_err() {
        request_stream_abort(&abort_tx);
    }
    stream_task.join().map_err(|_| "model stream worker crashed".to_string())?;
    result
}

#[cfg(test)]
#[expect(clippy::too_many_arguments, reason = "Keep the existing request forwarding interface")]
pub(crate) fn run_llm_step_with_retry<H: LlmStreamHost>(
    session_id: &str,
    messages: &[serde_json::Value],
    system: &[String],
    model: Option<String>,
    options: &serde_json::Value,
    available_tools: &[ToolSpec],
    allowed_tools: &std::collections::HashSet<String>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    additional_retries: u32,
    initial_backoff_ms: u64,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    let mut budget = crate::recovery::RetryBudget::new(additional_retries, initial_backoff_ms);
    run_llm_step_with_budget::<H>(
        session_id,
        messages,
        system,
        model,
        options,
        available_tools,
        allowed_tools,
        on_event,
        &mut budget,
        cancellation,
    )
}

pub fn run_llm_step_with_budget<H: LlmStreamHost>(
    session_id: &str,
    messages: &[Value],
    system: &[String],
    model: Option<String>,
    options: &Value,
    available_tools: &[ToolSpec],
    allowed_tools: &std::collections::HashSet<String>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    budget: &mut crate::recovery::RetryBudget,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    budget.run(is_acp_request(options), cancellation, on_event, |sink| {
        run_llm_step::<H>(
            session_id,
            messages,
            system,
            model.clone(),
            options,
            available_tools,
            allowed_tools,
            sink,
            cancellation,
        )
    })
}

pub use crate::recovery::provider_retry_backoff_ms;

#[cfg(test)]
#[path = "llm_runner_test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "llm_runner_buffer_tests.rs"]
mod buffer_tests;

#[cfg(test)]
#[path = "llm_runner_consumer_tests.rs"]
mod consumer_tests;

#[cfg(test)]
#[path = "llm_runner_retry_tests.rs"]
mod retry_tests;
