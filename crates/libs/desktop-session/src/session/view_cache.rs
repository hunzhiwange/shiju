use std::collections::{HashMap, VecDeque};
use std::mem;
use web_time::{Duration, Instant};
pub const SESSION_VIEW_CACHE_MAX_ENTRIES: usize = 3;
pub const SESSION_VIEW_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;
pub trait ViewSnapshot {
 fn estimated_bytes(&self) -> usize;
 fn content_signature(&self) -> u64;
}
pub enum SessionViewCacheInsertResult<S> {
    Inserted { evicted_session_ids: Vec<String> },
    RejectedOverCapacity { snapshot: S, estimated_bytes: usize },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SessionViewCacheEvictionReason {
    #[default]
    None,
    EntryLimit,
    ByteLimit,
    EntryAndByteLimit,
    SnapshotOverCapacity,
}

impl SessionViewCacheEvictionReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::EntryLimit => "entry_limit",
            Self::ByteLimit => "byte_limit",
            Self::EntryAndByteLimit => "entry_and_byte_limit",
            Self::SnapshotOverCapacity => "snapshot_over_capacity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOpenUiCommit {
    HotRestore,
    PreparedHistory,
    SameContentRefresh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOpenTraceSummary {
    source: &'static str,
    cache_hit: bool,
    message_count: usize,
    preparation_elapsed: Duration,
    main_thread_commit_elapsed: Duration,
    hot_restore_commits: u32,
    cold_commits: u32,
    same_content_refreshes: u32,
    changed_content_refreshes: u32,
    eviction_reason: SessionViewCacheEvictionReason,
}

impl SessionOpenTraceSummary {
    #[cfg(any(test, feature = "test-support"))]
    pub fn source(&self) -> &'static str {
        self.source
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn cache_hit(&self) -> bool {
        self.cache_hit
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn ui_commit_count(&self) -> u32 {
        self.hot_restore_commits + self.cold_commits + self.changed_content_refreshes
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn eviction_reason(&self) -> SessionViewCacheEvictionReason {
        self.eviction_reason
    }

    pub fn emit(&self) {
        let span = tracing::info_span!(
            "session_open",
            source = self.source,
            cache_hit = self.cache_hit,
            message_count = self.message_count,
            preparation_elapsed_ms = self.preparation_elapsed.as_millis() as u64,
            main_thread_commit_elapsed_ms = self.main_thread_commit_elapsed.as_millis() as u64,
            eviction_reason = self.eviction_reason.as_str(),
        );
        let _entered = span.enter();
        tracing::info!(
            target: "vw_desktop",
            hot_restore_commits = self.hot_restore_commits,
            cold_commits = self.cold_commits,
            same_content_refreshes = self.same_content_refreshes,
            changed_content_refreshes = self.changed_content_refreshes,
            "session open summary"
        );
    }
}

struct ActiveSessionOpen {
    session_id: String,
    generation: u64,
    started_at: Instant,
    message_count: usize,
    main_thread_commit_elapsed: Duration,
    hot_restore_commits: u32,
    cold_commits: u32,
    same_content_refreshes: u32,
    changed_content_refreshes: u32,
    eviction_reason: SessionViewCacheEvictionReason,
}

impl ActiveSessionOpen {
    fn record_commit(
        &mut self,
        kind: SessionOpenUiCommit,
        message_count: usize,
        commit_elapsed: Duration,
    ) {
        self.message_count = message_count;
        self.main_thread_commit_elapsed =
            self.main_thread_commit_elapsed.saturating_add(commit_elapsed);
        match kind {
            SessionOpenUiCommit::HotRestore => self.hot_restore_commits += 1,
            SessionOpenUiCommit::PreparedHistory if self.cold_commits == 0 => {
                self.cold_commits += 1;
            }
            SessionOpenUiCommit::PreparedHistory => self.changed_content_refreshes += 1,
            SessionOpenUiCommit::SameContentRefresh => self.same_content_refreshes += 1,
        }
    }

    fn summary(self) -> SessionOpenTraceSummary {
        let cache_hit = self.hot_restore_commits != 0;
        let source = if cache_hit {
            "view_cache"
        } else if self.cold_commits != 0
            && (self.same_content_refreshes != 0 || self.changed_content_refreshes != 0)
        {
            "ui_store_then_remote_history"
        } else {
            "remote_history"
        };
        SessionOpenTraceSummary {
            source,
            cache_hit,
            message_count: self.message_count,
            preparation_elapsed: self.started_at.elapsed(),
            main_thread_commit_elapsed: self.main_thread_commit_elapsed,
            hot_restore_commits: self.hot_restore_commits,
            cold_commits: self.cold_commits,
            same_content_refreshes: self.same_content_refreshes,
            changed_content_refreshes: self.changed_content_refreshes,
            eviction_reason: self.eviction_reason,
        }
    }
}

pub struct SessionViewCache<S> {
    // Estimating a snapshot may serialize tool output. Reuse that measurement
    // when a session is restored, replaced or evicted.
    entries: HashMap<String, (S, usize)>,
    most_recent_last: VecDeque<String>,
    estimated_bytes: usize,
    active_open: Option<ActiveSessionOpen>,
    next_open_generation: u64,
    pub navigation_generation: u64,
    pending_eviction_reason: SessionViewCacheEvictionReason,
}

impl<S: ViewSnapshot> SessionViewCache<S> {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            most_recent_last: VecDeque::new(),
            estimated_bytes: 0,
            active_open: None,
            next_open_generation: 0,
            navigation_generation: 0,
            pending_eviction_reason: SessionViewCacheEvictionReason::None,
        }
    }

    pub fn gateway_changed(&mut self) {
        self.entries.clear();
        self.most_recent_last.clear();
        self.estimated_bytes = 0;
        self.active_open = None;
        self.pending_eviction_reason = SessionViewCacheEvictionReason::None;
        self.navigation_generation = self.navigation_generation.wrapping_add(1);
    }

    pub fn begin_open(&mut self, session_id: &str) -> u64 {
        self.next_open_generation = self.next_open_generation.saturating_add(1);
        let generation = self.next_open_generation;
        self.active_open = Some(ActiveSessionOpen {
            session_id: session_id.to_owned(),
            generation,
            started_at: Instant::now(),
            message_count: 0,
            main_thread_commit_elapsed: Duration::ZERO,
            hot_restore_commits: 0,
            cold_commits: 0,
            same_content_refreshes: 0,
            changed_content_refreshes: 0,
            eviction_reason: mem::take(&mut self.pending_eviction_reason),
        });
        generation
    }

    pub fn open_generation(&self) -> u64 {
        self.next_open_generation
    }

    pub fn is_current_open(&self, session_id: &str, generation: u64) -> bool {
        generation == 0
            || self.active_open.as_ref().is_some_and(|active_open| {
                active_open.session_id == session_id && active_open.generation == generation
            })
    }

    pub fn record_open_commit(
        &mut self,
        session_id: &str,
        generation: u64,
        kind: SessionOpenUiCommit,
        message_count: usize,
        commit_elapsed: Duration,
        finalize: bool,
    ) -> Option<SessionOpenTraceSummary> {
        if !self.is_current_open(session_id, generation) {
            return None;
        }
        let active_open = self.active_open.as_mut()?;
        active_open.record_commit(kind, message_count, commit_elapsed);
        if finalize { self.active_open.take().map(ActiveSessionOpen::summary) } else { None }
    }

    pub fn insert(
        &mut self,
        session_id: String,
        snapshot: S,
    ) -> SessionViewCacheInsertResult<S> {
        let snapshot_bytes = snapshot.estimated_bytes();
        if snapshot_bytes > SESSION_VIEW_CACHE_MAX_BYTES {
            self.pending_eviction_reason = SessionViewCacheEvictionReason::SnapshotOverCapacity;
            return SessionViewCacheInsertResult::RejectedOverCapacity {
                snapshot,
                estimated_bytes: snapshot_bytes,
            };
        }

        if let Some((_, previous_bytes)) = self.entries.remove(&session_id) {
            self.estimated_bytes = self.estimated_bytes.saturating_sub(previous_bytes);
            self.most_recent_last.retain(|existing| existing != &session_id);
        }

        self.estimated_bytes = self.estimated_bytes.saturating_add(snapshot_bytes);
        self.most_recent_last.push_back(session_id.clone());
        self.entries.insert(session_id, (snapshot, snapshot_bytes));

        let mut evicted_session_ids = Vec::new();
        let mut evicted_for_entry_limit = false;
        let mut evicted_for_byte_limit = false;
        while self.entries.len() > SESSION_VIEW_CACHE_MAX_ENTRIES
            || self.estimated_bytes > SESSION_VIEW_CACHE_MAX_BYTES
        {
            evicted_for_entry_limit |= self.entries.len() > SESSION_VIEW_CACHE_MAX_ENTRIES;
            evicted_for_byte_limit |= self.estimated_bytes > SESSION_VIEW_CACHE_MAX_BYTES;
            let Some(oldest_session_id) = self.most_recent_last.pop_front() else {
                break;
            };
            if let Some((_, bytes)) = self.entries.remove(&oldest_session_id) {
                self.estimated_bytes = self.estimated_bytes.saturating_sub(bytes);
                evicted_session_ids.push(oldest_session_id);
            }
        }

        self.pending_eviction_reason = if evicted_session_ids.is_empty() {
            SessionViewCacheEvictionReason::None
        } else {
            match (evicted_for_entry_limit, evicted_for_byte_limit) {
                (true, true) => SessionViewCacheEvictionReason::EntryAndByteLimit,
                (true, false) => SessionViewCacheEvictionReason::EntryLimit,
                (false, true) => SessionViewCacheEvictionReason::ByteLimit,
                (false, false) => SessionViewCacheEvictionReason::EntryLimit,
            }
        };

        SessionViewCacheInsertResult::Inserted { evicted_session_ids }
    }

    /// Reading a visible sibling pane must not consume its hot restore entry.
    pub fn peek(&self, session_id: &str) -> Option<&S> {
        self.entries.get(session_id).map(|(snapshot, _)| snapshot)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn get(&mut self, session_id: &str) -> Option<&S> {
        if !self.entries.contains_key(session_id) {
            return None;
        }
        self.most_recent_last.retain(|existing| existing != session_id);
        self.most_recent_last.push_back(session_id.to_owned());
        self.entries.get(session_id).map(|(snapshot, _)| snapshot)
    }

    pub fn take(&mut self, session_id: &str) -> Option<S> {
        let (snapshot, bytes) = self.entries.remove(session_id)?;
        self.estimated_bytes = self.estimated_bytes.saturating_sub(bytes);
        self.most_recent_last.retain(|existing| existing != session_id);
        Some(snapshot)
    }

    pub fn invalidate_if_content_changed(
        &mut self,
        session_id: &str,
        content_signature: u64,
    ) -> bool {
        if self
            .entries
            .get(session_id)
            .is_none_or(|(snapshot, _)| snapshot.content_signature() == content_signature)
        {
            return false;
        }
        self.take(session_id).is_some()
    }

    pub fn remove(&mut self, session_id: &str) -> Option<S> {
        self.take(session_id)
    }

    pub fn contains(&self, session_id: &str) -> bool {
        self.entries.contains_key(session_id)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

impl<S: ViewSnapshot> Default for SessionViewCache<S> {
    fn default() -> Self {
        Self::new()
    }
}
