use crate::llm_stream as llm;
use crate::processor_clock::now_ms;
use crate::processor_events::StreamEvent;
use serde_json::Value;
use session_port::{ToolCallStatus, ToolEvent, ToolEventKind};
use std::time::Duration;
use tool_types::ToolSpec;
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
    input_length_range_max, is_prompt_too_long_error, is_request_too_long_error,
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

struct QueueState<T> {
    items: std::collections::VecDeque<T>,
    closed: bool,
    cancelled: bool,
}

pub struct EventSignalQueue<T> {
    state: std::sync::Mutex<QueueState<T>>,
    cv: std::sync::Condvar,
}

impl<T> Default for EventSignalQueue<T> {
    fn default() -> Self {
        Self {
            state: std::sync::Mutex::new(QueueState {
                items: std::collections::VecDeque::new(),
                closed: false,
                cancelled: false,
            }),
            cv: std::sync::Condvar::new(),
        }
    }
}

impl<T> EventSignalQueue<T> {
    pub fn push(&self, item: T) {
        let mut guard = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.closed {
            return;
        }
        guard.items.push_back(item);
        self.cv.notify_one();
    }

    pub fn close(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.closed = true;
        self.cv.notify_all();
    }

    pub fn mark_cancelled(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.cancelled = true;
        self.cv.notify_all();
    }

    fn recv_next(&self, timeout: Option<Duration>) -> QueueRecv<T> {
        let mut guard = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if guard.cancelled {
                return QueueRecv::Cancelled;
            }
            if let Some(item) = guard.items.pop_front() {
                return QueueRecv::Event(item);
            }
            if guard.closed {
                return QueueRecv::Disconnected;
            }
            match timeout {
                Some(remaining) => {
                    if remaining.is_zero() {
                        return QueueRecv::Timeout;
                    }
                    let (next_guard, wait) = self
                        .cv
                        .wait_timeout(guard, remaining)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    guard = next_guard;
                    if guard.cancelled {
                        return QueueRecv::Cancelled;
                    }
                    if let Some(item) = guard.items.pop_front() {
                        return QueueRecv::Event(item);
                    }
                    if guard.closed {
                        return QueueRecv::Disconnected;
                    }
                    if wait.timed_out() {
                        return QueueRecv::Timeout;
                    }
                }
                None => {
                    guard = self.cv.wait(guard).unwrap_or_else(|poisoned| poisoned.into_inner());
                }
            }
        }
    }
}

enum QueueRecv<T> {
    Event(T),
    Timeout,
    Disconnected,
    Cancelled,
}

#[derive(Clone)]
pub struct StreamEventSender {
    queue: std::sync::Arc<EventSignalQueue<llm::StreamEvent>>,
}

impl StreamEventSender {
    pub fn send(&self, event: llm::StreamEvent) {
        self.queue.push(event);
    }

    pub fn close(&self) {
        self.queue.close();
    }
}

pub struct StreamEventSenderGuard {
    queue: std::sync::Arc<EventSignalQueue<llm::StreamEvent>>,
}

impl StreamEventSenderGuard {
    pub fn sender(&self) -> StreamEventSender {
        StreamEventSender { queue: std::sync::Arc::clone(&self.queue) }
    }
}

impl Drop for StreamEventSenderGuard {
    fn drop(&mut self) {
        self.queue.close();
    }
}

pub enum StreamTaskHandle {
    Thread(std::thread::JoinHandle<()>),
    #[cfg(not(target_arch = "wasm32"))]
    Tokio {
        done_rx: std::sync::mpsc::Receiver<Result<(), String>>,
    },
}

impl StreamTaskHandle {
    pub fn join(self) -> Result<(), String> {
        match self {
            Self::Thread(handle) => {
                handle.join().map_err(|_| "model stream worker crashed".to_string())
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Tokio { done_rx } => match done_rx.recv() {
                Ok(result) => result,
                Err(_) => Err("model stream worker crashed".to_string()),
            },
        }
    }
}

pub enum SpawnedStream {
    Mpsc { rx: std::sync::mpsc::Receiver<llm::StreamEvent>, handle: StreamTaskHandle },
    Queued { queue: std::sync::Arc<EventSignalQueue<llm::StreamEvent>>, handle: StreamTaskHandle },
}

pub fn new_queued_stream_channel()
-> (StreamEventSenderGuard, std::sync::Arc<EventSignalQueue<llm::StreamEvent>>) {
    let queue = std::sync::Arc::new(EventSignalQueue::default());
    (StreamEventSenderGuard { queue: std::sync::Arc::clone(&queue) }, queue)
}

pub trait LlmStreamHost {
    fn spawn(
        session_id: String,
        messages: Vec<Value>,
        system: Vec<String>,
        model: Option<String>,
        options: Value,
        tools: std::collections::HashMap<String, ToolSpec>,
        abort_rx: tokio::sync::watch::Receiver<bool>,
        tx: std::sync::mpsc::Sender<crate::llm_stream::StreamEvent>,
    ) -> std::thread::JoinHandle<()>;

    fn spawn_stream(
        session_id: String,
        messages: Vec<Value>,
        system: Vec<String>,
        model: Option<String>,
        options: Value,
        tools: std::collections::HashMap<String, ToolSpec>,
        abort_rx: tokio::sync::watch::Receiver<bool>,
    ) -> SpawnedStream {
        let (tx, rx) = std::sync::mpsc::channel::<llm::StreamEvent>();
        let handle = Self::spawn(session_id, messages, system, model, options, tools, abort_rx, tx);
        SpawnedStream::Mpsc { rx, handle: StreamTaskHandle::Thread(handle) }
    }
}

enum StepEventSource {
    Mpsc(std::sync::mpsc::Receiver<llm::StreamEvent>),
    Queued(std::sync::Arc<EventSignalQueue<llm::StreamEvent>>),
}

struct CancelWakeupGuard {
    done: tokio_util::sync::CancellationToken,
}

impl Drop for CancelWakeupGuard {
    fn drop(&mut self) {
        self.done.cancel();
    }
}

fn attach_cancellation_wakeup(
    queue: &std::sync::Arc<EventSignalQueue<llm::StreamEvent>>,
    abort_tx: &tokio::sync::watch::Sender<bool>,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Option<CancelWakeupGuard> {
    let token = cancellation?;
    if token.is_cancelled() {
        queue.mark_cancelled();
        request_stream_abort(abort_tx);
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let done = tokio_util::sync::CancellationToken::new();
        let done_watch = done.clone();
        let token = token.clone();
        let queue = std::sync::Arc::clone(queue);
        let abort_tx = abort_tx.clone();
        let handle = tokio::runtime::Handle::try_current()
            .unwrap_or_else(|_| llm_runtime::prompt::shared_runtime().handle().clone());
        handle.spawn(async move {
            tokio::select! {
                biased;
                _ = done_watch.cancelled() => {}
                _ = token.cancelled() => {
                    queue.mark_cancelled();
                    request_stream_abort(&abort_tx);
                }
            }
        });
        Some(CancelWakeupGuard { done })
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (queue, abort_tx);
        None
    }
}

pub fn collect_llm_step_from_stream(
    rx: std::sync::mpsc::Receiver<llm::StreamEvent>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    abort_tx: &tokio::sync::watch::Sender<bool>,
    idle_timeout: std::time::Duration,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    collect_llm_step(
        StepEventSource::Mpsc(rx),
        on_event,
        abort_tx,
        idle_timeout,
        cancellation,
        false,
    )
}

#[cfg(test)]
pub(crate) fn collect_llm_step_from_queue(
    queue: std::sync::Arc<EventSignalQueue<llm::StreamEvent>>,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    abort_tx: &tokio::sync::watch::Sender<bool>,
    idle_timeout: std::time::Duration,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
) -> Result<LlmStep, String> {
    collect_llm_step(
        StepEventSource::Queued(queue),
        on_event,
        abort_tx,
        idle_timeout,
        cancellation,
        false,
    )
}

fn collect_llm_step(
    source: StepEventSource,
    on_event: &mut dyn FnMut(StreamEvent) -> bool,
    abort_tx: &tokio::sync::watch::Sender<bool>,
    idle_timeout: Duration,
    cancellation: Option<&tokio_util::sync::CancellationToken>,
    employee: bool,
) -> Result<LlmStep, String> {
    const FLUSH_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(33);
    const FLUSH_MIN_CHARS: usize = 1024;

    let _cancel_wakeup = match &source {
        StepEventSource::Queued(queue) => attach_cancellation_wakeup(queue, abort_tx, cancellation),
        StepEventSource::Mpsc(_) => None,
    };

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
        let next_event = match &source {
            StepEventSource::Queued(queue) => {
                let timeout = if monitor_idle {
                    Some(idle_timeout.saturating_sub(last_event.elapsed()))
                } else {
                    None
                };
                queue.recv_next(timeout)
            }
            StepEventSource::Mpsc(rx) => {
                if !monitor_idle && cancellation.is_none() {
                    match rx.recv() {
                        Ok(v) => QueueRecv::Event(v),
                        Err(_) => QueueRecv::Disconnected,
                    }
                } else {
                    let wait = if !monitor_idle {
                        Duration::from_millis(50)
                    } else if cancellation.is_none() {
                        idle_timeout.saturating_sub(last_event.elapsed())
                    } else {
                        idle_timeout
                            .saturating_sub(last_event.elapsed())
                            .min(Duration::from_millis(50))
                    };
                    match rx.recv_timeout(wait) {
                        Ok(v) => QueueRecv::Event(v),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => QueueRecv::Timeout,
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            QueueRecv::Disconnected
                        }
                    }
                }
            }
        };
        let ev = match next_event {
            QueueRecv::Cancelled => {
                request_stream_abort(abort_tx);
                return Err("执行已取消".into());
            }
            QueueRecv::Event(v) => {
                saw_event = true;
                last_event = Instant::now();
                v
            }
            QueueRecv::Timeout if !monitor_idle || last_event.elapsed() < idle_timeout => {
                continue;
            }
            QueueRecv::Timeout => {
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
            QueueRecv::Disconnected => break None,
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

    if text.trim().is_empty()
        && tool_calls.is_empty()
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
    let (source, stream_task) =
        match H::spawn_stream(session_id, messages, system, model, options, tools, abort_rx) {
            SpawnedStream::Mpsc { rx, handle } => (StepEventSource::Mpsc(rx), handle),
            SpawnedStream::Queued { queue, handle } => (StepEventSource::Queued(queue), handle),
        };

    let result = collect_llm_step(
        source,
        on_event,
        &abort_tx,
        DEFAULT_LLM_STEP_IDLE_TIMEOUT,
        cancellation,
        employee,
    );
    if result.is_err() {
        request_stream_abort(&abort_tx);
    }
    stream_task.join()?;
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
