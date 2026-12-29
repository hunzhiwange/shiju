#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;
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

#[derive(Debug)]
struct RunState {
    events: Vec<StoredEvent>,
    terminal: bool,
    completed_at: Option<Instant>,
    completion_order: Option<u64>,
    cancellation: Option<StreamCancellation>,
    cancellation_requested: bool,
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
    key: StreamKey,
    request_signature: String,
    chat_session_id: Option<String>,
    state: Mutex<RunState>,
    changes: watch::Sender<u64>,
}

#[derive(Debug, Default)]
struct StoreState {
    runs: HashMap<StreamKey, Arc<StreamRun>>,
    next_completion_order: u64,
}

#[derive(Clone, Debug)]
pub struct ResumableStreamStore {
    state: Arc<Mutex<StoreState>>,
    terminal_capacity: usize,
    terminal_ttl: Duration,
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
    changes: watch::Receiver<u64>,
}

#[derive(Debug)]
pub struct ResumableProducer {
    store: ResumableStreamStore,
    run: Arc<StreamRun>,
}

impl ResumableStreamStore {
    pub fn new(terminal_capacity: usize, terminal_ttl: Duration) -> Self {
        Self { state: Arc::new(Mutex::new(StoreState::default())), terminal_capacity, terminal_ttl }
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
        if stream.terminal && stream.events.last().is_none_or(|event| event.id <= cursor) {
            return None;
        }
        Some(ResumableSubscription {
            run: Arc::clone(run),
            cursor,
            changes: run.changes.subscribe(),
        })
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
        if stream.terminal && stream.events.last().is_none_or(|event| event.id <= cursor) {
            return None;
        }
        Some(ResumableSubscription {
            run: Arc::clone(run),
            cursor,
            changes: run.changes.subscribe(),
        })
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
        Ok(ResumableSubscription { changes: run.changes.subscribe(), run, cursor })
    }

    pub fn cancel_collaboration(
        &self,
        scope: &CollaborationScope,
        request_id: &str,
        parent_session_id: &str,
    ) -> bool {
        self.collaboration_run(scope, request_id, parent_session_id)
            .is_some_and(|run| Self::cancel_run(&run))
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

        if let Some(run) = state.runs.get(&key) {
            if run.request_signature != request_signature {
                return Err(StreamOpenError::RequestConflict);
            }
            return Ok(OpenedStream {
                chat_session_id: run.chat_session_id.clone(),
                subscription: ResumableSubscription {
                    run: Arc::clone(run),
                    cursor: after_event_id,
                    changes: run.changes.subscribe(),
                },
                producer: None,
            });
        }

        let (mut chat_session_id, resume_only) = chat.unwrap_or_default();
        if resume_only {
            return Err(StreamOpenError::ResumeUnavailable);
        }
        if matches!(key.namespace, StreamNamespace::Collaboration(_)) && chat_session_id.is_none() {
            chat_session_id = Some(format!("ses_{}", uuid::Uuid::new_v4().simple()));
        }
        let (changes, _) = watch::channel(0);
        let run = Arc::new(StreamRun {
            key: key.clone(),
            request_signature,
            chat_session_id: chat_session_id.clone(),
            state: Mutex::new(RunState {
                events: Vec::new(),
                terminal: false,
                completed_at: None,
                completion_order: None,
                cancellation: None,
                cancellation_requested: false,
            }),
            changes,
        });
        state.runs.insert(key, Arc::clone(&run));

        Ok(OpenedStream {
            chat_session_id,
            subscription: ResumableSubscription {
                run: Arc::clone(&run),
                cursor: after_event_id,
                changes: run.changes.subscribe(),
            },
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

        store_state.next_completion_order = store_state.next_completion_order.saturating_add(1);
        let completion_order = store_state.next_completion_order;
        let mut run_state = lock_or_recover(&run.state);
        run_state.completion_order = Some(completion_order);
        drop(run_state);
        self.prune_locked(&mut store_state, Instant::now());
    }

    pub fn cancel(&self, tenant: TenantScope, kind: StreamKind, request_id: &str) -> bool {
        let key = StreamKey::standard(tenant, kind, request_id.to_string());
        let run = {
            let state = lock_or_recover(&self.state);
            state.runs.get(&key).cloned()
        };
        run.is_some_and(|run| Self::cancel_run(&run))
    }

    fn cancel_run(run: &StreamRun) -> bool {
        let cancellation = {
            let mut state = lock_or_recover(&run.state);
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
        state.runs.retain(|_, run| {
            let run_state = lock_or_recover(&run.state);
            run_state
                .completed_at
                .is_none_or(|completed_at| now.duration_since(completed_at) < self.terminal_ttl)
        });

        let mut terminal_runs = state
            .runs
            .iter()
            .filter_map(|(key, run)| {
                lock_or_recover(&run.state).completion_order.map(|order| (order, key.clone()))
            })
            .collect::<Vec<_>>();
        if terminal_runs.len() <= self.terminal_capacity {
            return;
        }

        terminal_runs.sort_unstable_by_key(|(order, _)| *order);
        let evict_count = terminal_runs.len() - self.terminal_capacity;
        for (_, key) in terminal_runs.into_iter().take(evict_count) {
            state.runs.remove(&key);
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
        let mut state = lock_or_recover(&self.run.state);
        if state.terminal {
            return false;
        }

        let id = state.events.len() as u64 + 1;
        state.events.push(StoredEvent { id, data: data.into() });
        if terminal {
            state.terminal = true;
            state.completed_at = Some(Instant::now());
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
            !state.events.is_empty()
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
    /// None means the producer has already closed its stream.
    pub fn pending_cancellation(&self) -> Option<bool> {
        let state = lock_or_recover(&self.run.state);
        (!state.terminal).then_some(state.cancellation_requested)
    }

    pub async fn next(&mut self) -> Option<StoredEvent> {
        loop {
            {
                let state = lock_or_recover(&self.run.state);
                if let Some(event) = state.events.iter().find(|event| event.id > self.cursor) {
                    let event = event.clone();
                    self.cursor = event.id;
                    return Some(event);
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
                next = subscription.next() => next?,
            };
            let event = Event::default().id(stored.id.to_string()).data(stored.data);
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
