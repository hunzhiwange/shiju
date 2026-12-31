#![cfg(not(target_arch = "wasm32"))]

use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::sse::{Event, KeepAlive};
use axum::response::{IntoResponse, Response, Sse};
use futures_util::stream;
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use vw_api_transport::id::{ProjectScope, TenantScope};

use gateway_types::ApiError;

pub const STREAM_REQUEST_ID_HEADER: &str = "x-vw-stream-request-id";
const LAST_EVENT_ID_HEADER: &str = "last-event-id";
const DEFAULT_TERMINAL_CAPACITY: usize = 128;
const DEFAULT_TERMINAL_TTL: Duration = Duration::from_secs(15 * 60);
const DEFAULT_MAX_BUFFERED_BYTES: usize = 16 * 1024 * 1024;
const SUBSCRIPTION_BATCH_SIZE: usize = 32;
const MAX_REQUEST_ID_LEN: usize = 128;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum StreamKind {
    Chat,
    SubagentChat,
    SchedulerChat,
    TaskPlanRun,
}

/// Construct only from the authenticated principal and the authorized project.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CollaborationScope {
    project: ProjectScope,
    principal: String,
}

impl CollaborationScope {
    pub fn new(project: ProjectScope, principal: &str) -> Option<Self> {
        if principal.trim().is_empty() {
            return None;
        }
        Some(Self { project, principal: principal.to_owned() })
    }

    fn key(&self, request_id: &str) -> StreamKey {
        StreamKey {
            namespace: StreamNamespace::Collaboration(self.clone()),
            request_id: request_id.to_owned(),
        }
    }
}

/// The original request (including ordered references) and effective authorization
/// and model inputs. Transport headers and the allocated session are kept separate.
pub struct CollaborationRequest {
    pub parent_session_id: Option<String>,
    pub body: serde_json::Value,
    pub permissions: serde_json::Value,
    pub model: serde_json::Value,
}

impl CollaborationRequest {
    fn signature(&self) -> String {
        let mut inputs =
            serde_json::json!([self.parent_session_id, self.body, self.permissions, self.model]);
        inputs.sort_all_objects();
        request_signature(inputs.to_string().as_bytes())
    }
}

// Keep collaboration outside the public, tenant-only open/cancel namespace.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum StreamNamespace {
    Standard(TenantScope, StreamKind),
    Collaboration(CollaborationScope),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct StreamKey {
    namespace: StreamNamespace,
    request_id: String,
}

impl StreamKey {
    fn standard(tenant: TenantScope, kind: StreamKind, request_id: String) -> Self {
        Self { namespace: StreamNamespace::Standard(tenant, kind), request_id }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StreamOpenError {
    RequestConflict,
    ResumeUnavailable,
}

#[derive(Clone, Debug)]
pub struct StoredEvent {
    pub id: u64,
    pub data: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SharedStoredEvent {
    pub id: u64,
    pub data: Arc<str>,
}

impl SharedStoredEvent {
    pub fn data(&self) -> &str {
        &self.data
    }
}

#[derive(Debug)]
struct RunState {
    events: VecDeque<SharedStoredEvent>,
    base_id: u64,
    next_id: u64,
    buffered_bytes: usize,
    terminal: bool,
    cancellation: Option<StreamCancellation>,
    cancellation_requested: bool,
}

impl RunState {
    fn new() -> Self {
        Self {
            events: VecDeque::new(),
            base_id: 1,
            next_id: 1,
            buffered_bytes: 0,
            terminal: false,
            cancellation: None,
            cancellation_requested: false,
        }
    }

    fn has_published(&self) -> bool {
        self.next_id > 1
    }

    fn last_event_id(&self) -> u64 {
        self.next_id.saturating_sub(1)
    }

    fn is_cursor_evicted(&self, cursor: u64) -> bool {
        cursor.saturating_add(1) < self.base_id
    }
}

#[derive(Clone)]
struct StreamCancellation(Arc<dyn Fn() + Send + Sync>);

impl fmt::Debug for StreamCancellation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("StreamCancellation(..)")
    }
}

impl StreamCancellation {
    fn invoke(&self) {
        (self.0)();
    }
}

#[derive(Debug)]
struct StreamRun {
    run_id: u64,
    key: StreamKey,
    request_signature: String,
    chat_session_id: Option<String>,
    allocated_parent: bool,
    state: Mutex<RunState>,
    changes: watch::Sender<u64>,
}

#[derive(Debug)]
struct CompletedRunEntry {
    key: StreamKey,
    run_id: u64,
    completed_at: Instant,
}

#[derive(Debug, Default)]
struct StoreState {
    runs: HashMap<StreamKey, Arc<StreamRun>>,
    completed_order: VecDeque<CompletedRunEntry>,
    next_run_id: u64,
}

#[derive(Clone, Debug)]
pub struct ResumableStreamStore {
    state: Arc<Mutex<StoreState>>,
    terminal_capacity: usize,
    terminal_ttl: Duration,
    max_buffered_bytes: usize,
}

#[derive(Debug)]
pub struct OpenedStream {
    pub chat_session_id: Option<String>,
    pub subscription: ResumableSubscription,
    pub producer: Option<ResumableProducer>,
}

#[derive(Debug)]
pub struct ResumableSubscription {
    run: Arc<StreamRun>,
    cursor: u64,
    pending: VecDeque<SharedStoredEvent>,
    changes: watch::Receiver<u64>,
}

#[derive(Debug)]
pub struct ResumableProducer {
    store: ResumableStreamStore,
    run: Arc<StreamRun>,
}

impl ResumableStreamStore {
    pub fn new(terminal_capacity: usize, terminal_ttl: Duration) -> Self {
        Self::with_max_buffered_bytes(terminal_capacity, terminal_ttl, DEFAULT_MAX_BUFFERED_BYTES)
    }

    pub fn with_max_buffered_bytes(
        terminal_capacity: usize,
        terminal_ttl: Duration,
        max_buffered_bytes: usize,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(StoreState::default())),
            terminal_capacity,
            terminal_ttl,
            max_buffered_bytes,
        }
    }

    pub fn open(
        &self,
        tenant: TenantScope,
        kind: StreamKind,
        request_id: impl Into<String>,
        request_signature: String,
        after_event_id: u64,
    ) -> Result<OpenedStream, StreamOpenError> {
        self.open_run(
            StreamKey::standard(tenant, kind, request_id.into()),
            request_signature,
            after_event_id,
            None,
        )
    }

    pub fn open_chat(
        &self,
        tenant: TenantScope,
        request_id: String,
        request_signature: String,
        resume_after: Option<u64>,
        session_id: Option<String>,
    ) -> Result<OpenedStream, StreamOpenError> {
        self.open_run(
            StreamKey::standard(tenant, StreamKind::Chat, request_id),
            request_signature,
            resume_after.unwrap_or_default(),
            Some((session_id, resume_after.is_some())),
        )
    }

    pub fn open_subagent_chat(
        &self,
        tenant: TenantScope,
        child: String,
        turn: u64,
        request_id: String,
    ) -> Result<OpenedStream, StreamOpenError> {
        self.open_run(
            StreamKey::standard(tenant, StreamKind::SubagentChat, request_id),
            turn.to_string(),
            0,
            Some((Some(child), false)),
        )
    }

    pub fn subscribe_subagent_chat(
        &self,
        tenant: &TenantScope,
        child: &str,
        turn: u64,
        request_id: Option<&str>,
        after: u64,
    ) -> Option<ResumableSubscription> {
        let mut state = lock_or_recover(&self.state);
        self.prune_locked(&mut state, Instant::now());
        let turn = turn.to_string();
        let run = state.runs.values().filter(|run| {
            matches!(&run.key.namespace, StreamNamespace::Standard(owner, StreamKind::SubagentChat) if owner == tenant)
                && run.chat_session_id.as_deref() == Some(child) && run.request_signature == turn
        }).max_by(|left, right| left.key.request_id.cmp(&right.key.request_id))?;
        let cursor = if request_id == Some(run.key.request_id.as_str()) { after } else { 0 };
        let stream = lock_or_recover(&run.state);
        if (cursor > 0 && stream.is_cursor_evicted(cursor))
            || (stream.terminal && stream.last_event_id() <= cursor)
        {
            return None;
        }
        Some(ResumableSubscription::new(Arc::clone(run), cursor))
    }

    pub fn open_scheduler_chat(
        &self,
        tenant: TenantScope,
        project_id: String,
        session_id: String,
        request_id: String,
    ) -> Option<ResumableProducer> {
        self.open_run(
            StreamKey::standard(tenant, StreamKind::SchedulerChat, request_id),
            project_id,
            0,
            Some((Some(session_id), false)),
        )
        .ok()?
        .producer
    }

    pub fn subscribe_scheduler_chat(
        &self,
        tenant: &TenantScope,
        project_id: &str,
        session_id: &str,
        resume: Option<(&str, u64)>,
    ) -> Option<ResumableSubscription> {
        let mut state = lock_or_recover(&self.state);
        self.prune_locked(&mut state, Instant::now());
        let run = state
            .runs
            .values()
            .filter(|run| {
                matches!(&run.key.namespace, StreamNamespace::Standard(owner, StreamKind::SchedulerChat) if owner == tenant)
                    && run.request_signature == project_id
                    && run.chat_session_id.as_deref() == Some(session_id)
            })
            .max_by(|left, right| left.key.request_id.cmp(&right.key.request_id))?;
        let cursor = resume
            .filter(|(request_id, _)| *request_id == run.key.request_id.as_str())
            .map_or(0, |(_, after)| after);
        let stream = lock_or_recover(&run.state);
        if (cursor > 0 && stream.is_cursor_evicted(cursor))
            || (stream.terminal && stream.last_event_id() <= cursor)
        {
            return None;
        }
        Some(ResumableSubscription::new(Arc::clone(run), cursor))
    }

    /// A cursor, including zero, is replay-only. On ResumeUnavailable read
    /// the persisted snapshot instead of submitting the request again.
    pub fn open_collaboration(
        &self,
        scope: &CollaborationScope,
        request_id: &str,
        request: &CollaborationRequest,
        resume_after: Option<u64>,
    ) -> Result<OpenedStream, StreamOpenError> {
        if request_id.trim().is_empty()
            || request_id.len() > MAX_REQUEST_ID_LEN
            || request.parent_session_id.as_ref().is_some_and(|id| id.trim().is_empty())
        {
            return Err(StreamOpenError::RequestConflict);
        }
        self.open_run(
            scope.key(request_id),
            request.signature(),
            resume_after.unwrap_or_default(),
            Some((request.parent_session_id.clone(), resume_after.is_some())),
        )
    }

    fn collaboration_run(
        &self,
        scope: &CollaborationScope,
        request_id: &str,
        parent_session_id: &str,
    ) -> Option<Arc<StreamRun>> {
        let mut state = lock_or_recover(&self.state);
        self.prune_locked(&mut state, Instant::now());
        state
            .runs
            .get(&scope.key(request_id))
            .filter(|run| run.chat_session_id.as_deref() == Some(parent_session_id))
            .cloned()
    }

    pub fn subscribe_collaboration(
        &self,
        scope: &CollaborationScope,
        request_id: &str,
        parent_session_id: &str,
        cursor: u64,
    ) -> Result<ResumableSubscription, StreamOpenError> {
        let run = self
            .collaboration_run(scope, request_id, parent_session_id)
            .ok_or(StreamOpenError::ResumeUnavailable)?;
        {
            let stream = lock_or_recover(&run.state);
            if cursor > 0 && stream.is_cursor_evicted(cursor) {
                return Err(StreamOpenError::ResumeUnavailable);
            }
        }
        Ok(ResumableSubscription::new(run, cursor))
    }

    /// Before the first event the caller only knows the original parent binding.
    pub fn cancel_pending_collaboration(
        &self,
        scope: &CollaborationScope,
        request_id: &str,
        parent: Option<&str>,
    ) -> bool {
        let run = lock_or_recover(&self.state).runs.get(&scope.key(request_id)).cloned();
        run.is_some_and(|run| {
            let original = if run.allocated_parent { None } else { run.chat_session_id.as_deref() };
            original == parent && Self::cancel_run(&run, true)
        })
    }

    pub fn cancel_collaboration(
        &self,
        scope: &CollaborationScope,
        request_id: &str,
        parent_session_id: &str,
    ) -> bool {
        self.collaboration_run(scope, request_id, parent_session_id)
            .is_some_and(|run| Self::cancel_run(&run, false))
    }

    fn open_run(
        &self,
        key: StreamKey,
        request_signature: String,
        after_event_id: u64,
        chat: Option<(Option<String>, bool)>,
    ) -> Result<OpenedStream, StreamOpenError> {
        let mut state = lock_or_recover(&self.state);
        self.prune_locked(&mut state, Instant::now());

        let (mut chat_session_id, resume_only) = chat.unwrap_or_default();

        if let Some(run) = state.runs.get(&key) {
            if run.request_signature != request_signature {
                return Err(StreamOpenError::RequestConflict);
            }
            {
                let run_state = lock_or_recover(&run.state);
                if (after_event_id > 0 || resume_only)
                    && run_state.is_cursor_evicted(after_event_id)
                {
                    return Err(StreamOpenError::ResumeUnavailable);
                }
            }
            return Ok(OpenedStream {
                chat_session_id: run.chat_session_id.clone(),
                subscription: ResumableSubscription::new(Arc::clone(run), after_event_id),
                producer: None,
            });
        }

        if resume_only {
            return Err(StreamOpenError::ResumeUnavailable);
        }
        let allocated_parent =
            matches!(key.namespace, StreamNamespace::Collaboration(_)) && chat_session_id.is_none();
        if allocated_parent {
            chat_session_id = Some(format!("ses_{}", uuid::Uuid::new_v4().simple()));
        }
        state.next_run_id = state.next_run_id.saturating_add(1);
        let run_id = state.next_run_id;
        let (changes, _) = watch::channel(0);
        let run = Arc::new(StreamRun {
            run_id,
            key: key.clone(),
            request_signature,
            allocated_parent,
            chat_session_id: chat_session_id.clone(),
            state: Mutex::new(RunState::new()),
            changes,
        });
        state.runs.insert(key, Arc::clone(&run));

        Ok(OpenedStream {
            chat_session_id,
            subscription: ResumableSubscription::new(Arc::clone(&run), after_event_id),
            producer: Some(ResumableProducer { store: self.clone(), run }),
        })
    }

    fn complete(&self, run: &Arc<StreamRun>) {
        let mut store_state = lock_or_recover(&self.state);
        let Some(registered) = store_state.runs.get(&run.key) else {
            return;
        };
        if !Arc::ptr_eq(registered, run) {
            return;
        }

        let now = Instant::now();
        store_state.completed_order.push_back(CompletedRunEntry {
            key: run.key.clone(),
            run_id: run.run_id,
            completed_at: now,
        });
        self.prune_locked(&mut store_state, now);
    }

    pub fn cancel(&self, tenant: TenantScope, kind: StreamKind, request_id: &str) -> bool {
        let key = StreamKey::standard(tenant, kind, request_id.to_string());
        let run = {
            let state = lock_or_recover(&self.state);
            state.runs.get(&key).cloned()
        };
        run.is_some_and(|run| Self::cancel_run(&run, false))
    }

    fn cancel_run(run: &StreamRun, before_first_event: bool) -> bool {
        let cancellation = {
            let mut state = lock_or_recover(&run.state);
            // Serialize with publish so an accepted run requires its versioned stop.
            if before_first_event && (state.terminal || state.has_published()) {
                return false;
            }
            if state.cancellation_requested {
                return true;
            }
            state.cancellation_requested = true;
            state.cancellation.clone()
        };
        if let Some(cancellation) = cancellation {
            cancellation.invoke();
        }
        true
    }

    fn prune_locked(&self, state: &mut StoreState, now: Instant) {
        while let Some(front) = state.completed_order.front() {
            let expired = now.saturating_duration_since(front.completed_at) >= self.terminal_ttl;
            let over_capacity = state.completed_order.len() > self.terminal_capacity;
            if !expired && !over_capacity {
                break;
            }
            let entry = state.completed_order.pop_front().expect("checked front");
            if state.runs.get(&entry.key).is_some_and(|run| run.run_id == entry.run_id) {
                state.runs.remove(&entry.key);
            }
        }
    }
}

impl ResumableProducer {
    pub fn install_cancellation(&self, cancel: impl Fn() + Send + Sync + 'static) {
        let cancellation = StreamCancellation(Arc::new(cancel));
        let invoke_now = {
            let mut state = lock_or_recover(&self.run.state);
            if state.terminal || (state.cancellation_requested && state.cancellation.is_some()) {
                return;
            }
            state.cancellation = Some(cancellation.clone());
            state.cancellation_requested
        };
        if invoke_now {
            cancellation.invoke();
        }
    }

    pub fn publish(&self, data: impl Into<String>, terminal: bool) -> bool {
        self.publish_shared(Arc::from(data.into()), terminal)
    }

    pub fn publish_shared(&self, data: Arc<str>, terminal: bool) -> bool {
        let data_len = data.len();
        let mut state = lock_or_recover(&self.run.state);
        if state.terminal {
            return false;
        }

        let id = state.next_id;
        state.next_id = state.next_id.saturating_add(1);
        state.events.push_back(SharedStoredEvent { id, data });
        state.buffered_bytes = state.buffered_bytes.saturating_add(data_len);
        let max_buffered_bytes = self.store.max_buffered_bytes;
        while state.buffered_bytes > max_buffered_bytes && state.events.len() > 1 {
            if let Some(evicted) = state.events.pop_front() {
                state.buffered_bytes = state.buffered_bytes.saturating_sub(evicted.data.len());
            }
        }
        if let Some(front) = state.events.front() {
            state.base_id = front.id;
        }
        if terminal {
            state.terminal = true;
            if !matches!(self.run.key.namespace, StreamNamespace::Standard(_, StreamKind::Chat)) {
                state.cancellation = None;
            }
        }
        drop(state);

        self.run.changes.send_replace(id);
        if terminal {
            self.store.complete(&self.run);
        }
        true
    }

    pub fn is_terminal(&self) -> bool {
        lock_or_recover(&self.run.state).terminal
    }
}

impl Drop for ResumableProducer {
    fn drop(&mut self) {
        if matches!(self.run.key.namespace, StreamNamespace::Standard(_, StreamKind::TaskPlanRun)) {
            return;
        }
        let started = {
            let state = lock_or_recover(&self.run.state);
            if state.terminal {
                return;
            }
            state.has_published()
        };
        if !started && matches!(self.run.key.namespace, StreamNamespace::Standard(..)) {
            let mut store = lock_or_recover(&self.store.state);
            if store.runs.get(&self.run.key).is_some_and(|run| Arc::ptr_eq(run, &self.run)) {
                store.runs.remove(&self.run.key);
            }
        }
        self.publish(
            serde_json::json!({"type":"chat.error", "error":"chat stream ended before completion"})
                .to_string(),
            true,
        );
    }
}

impl ResumableSubscription {
    fn new(run: Arc<StreamRun>, cursor: u64) -> Self {
        let changes = run.changes.subscribe();
        Self { run, cursor, pending: VecDeque::new(), changes }
    }

    /// None means the producer has already closed its stream.
    pub fn pending_cancellation(&self) -> Option<bool> {
        let state = lock_or_recover(&self.run.state);
        (!state.terminal).then_some(state.cancellation_requested)
    }

    pub async fn next_shared(&mut self) -> Option<SharedStoredEvent> {
        if let Some(event) = self.pending.pop_front() {
            self.cursor = event.id;
            return Some(event);
        }

        loop {
            let _ = self.changes.borrow_and_update();
            {
                let state = lock_or_recover(&self.run.state);
                if self.cursor > 0 && state.is_cursor_evicted(self.cursor) {
                    return None;
                }
                let next_id = self.cursor.saturating_add(1);
                let offset =
                    usize::try_from(next_id.saturating_sub(state.base_id)).unwrap_or(usize::MAX);
                if offset < state.events.len() {
                    let end =
                        offset.saturating_add(SUBSCRIPTION_BATCH_SIZE).min(state.events.len());
                    self.pending.extend(state.events.range(offset..end).cloned());
                    if let Some(event) = self.pending.pop_front() {
                        self.cursor = event.id;
                        return Some(event);
                    }
                }
                if state.terminal {
                    return None;
                }
            }

            if self.changes.changed().await.is_err() {
                return None;
            }
        }
    }

    pub async fn next(&mut self) -> Option<StoredEvent> {
        self.next_shared()
            .await
            .map(|event| StoredEvent { id: event.id, data: event.data.to_string() })
    }
}

pub fn request_signature(serialized_request: &[u8]) -> String {
    hex::encode(Sha256::digest(serialized_request))
}

pub fn stream_request_id(headers: &HeaderMap) -> Result<String, ApiError> {
    let Some(value) = headers.get(STREAM_REQUEST_ID_HEADER) else {
        return Ok(uuid::Uuid::new_v4().to_string());
    };
    let value = value
        .to_str()
        .map_err(|_| ApiError::bad_request("x-vw-stream-request-id 必须是有效文本"))?
        .trim();
    if value.is_empty() || value.len() > MAX_REQUEST_ID_LEN {
        return Err(ApiError::bad_request("x-vw-stream-request-id 必须为 1 到 128 字节的非空文本"));
    }
    Ok(value.to_string())
}

pub fn last_event_id(headers: &HeaderMap) -> Result<u64, ApiError> {
    let Some(value) = headers.get(LAST_EVENT_ID_HEADER) else {
        return Ok(0);
    };
    value
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or_else(|| ApiError::bad_request("Last-Event-ID 必须是非负整数"))
}

pub fn global_stream_store() -> &'static ResumableStreamStore {
    static STORE: OnceLock<ResumableStreamStore> = OnceLock::new();
    STORE.get_or_init(|| ResumableStreamStore::new(DEFAULT_TERMINAL_CAPACITY, DEFAULT_TERMINAL_TTL))
}

pub fn sse_response(subscription: ResumableSubscription) -> Response {
    sse_response_until(subscription, std::future::pending())
}

pub fn sse_response_until(
    subscription: ResumableSubscription,
    stop: impl std::future::Future<Output = ()> + Send + 'static,
) -> Response {
    let stream =
        stream::unfold((subscription, Box::pin(stop)), |(mut subscription, mut stop)| async move {
            let stored = tokio::select! {
                biased;
                _ = stop.as_mut() => return None,
                next = subscription.next_shared() => next?,
            };
            let event = Event::default().id(stored.id.to_string()).data(stored.data.as_ref());
            Some((Ok::<Event, Infallible>(event), (subscription, stop)))
        });
    let mut response = Sse::new(stream).keep_alive(KeepAlive::new()).into_response();
    response.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    response
}

fn lock_or_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
#[path = "resumable_stream_tests.rs"]
mod resumable_stream_tests;
