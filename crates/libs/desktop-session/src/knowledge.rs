use crate::session_gateway::changes::ChangeContext;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use vw_api_chat::{KnowledgeIndexEvent, KnowledgeRetrievalEvent, KnowledgeSourcesEvent};
pub use vw_api_chat::{
    KnowledgeIndexStatus as Index, KnowledgeRetrievalStatus as Retrieval,
    KnowledgeSourceDto as Source,
};

#[derive(Clone)]
pub enum Event {
    Sources(KnowledgeSourcesEvent),
    Retrieval(KnowledgeRetrievalEvent),
    Index(KnowledgeIndexEvent),
}

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KnowledgeEvent")
    }
}

pub fn parse(mut payload: Value) -> Option<Event> {
    let kind = payload.as_object_mut()?.remove("type")?;
    match kind.as_str()? {
        "chat.knowledge_sources" => serde_json::from_value(payload).ok().map(Event::Sources),
        "chat.knowledge_retrieval" => serde_json::from_value(payload).ok().map(Event::Retrieval),
        "chat.knowledge_index" => serde_json::from_value(payload).ok().map(Event::Index),
        _ => None,
    }
}

pub trait SourceIdentity {
    fn matches(&self, dataset: &str, document: &str, chunk: &str) -> bool;
}
impl SourceIdentity for Source {
    fn matches(&self, dataset: &str, document: &str, chunk: &str) -> bool {
        self.dataset_id == dataset && self.document_id == document && self.chunk_id == chunk
    }
}

#[derive(Default, Clone)]
pub struct Answer {
    pub sources: Vec<Source>,
    pub status: Option<Retrieval>,
    pub jobs: Vec<String>,
    pub results: BTreeMap<String, ResultSummary>,
}
#[derive(Clone)]
pub enum ResultSummary {
    Import { queued: u64, failed: u64, uncertain: bool },
    Reindex { success: u64, failed: u64, skipped: u64, remaining: u64 },
    Document(Index),
}
impl Answer {
    fn extend(&mut self, mut sources: Vec<Source>) {
        sources.sort_by_key(|s| s.number);
        if sources.len() > self.sources.len()
            && self.sources.iter().zip(&sources).all(|(a, b)| {
                a.number == b.number && a.matches(&b.dataset_id, &b.document_id, &b.chunk_id)
            })
        {
            self.sources = sources;
        }
    }
    pub fn metadata(&mut self, id: &str, map: &Map<String, Value>) {
        if let Some(sources) = map.get("knowledge_sources")
            && let Ok(event) = serde_json::from_value::<KnowledgeSourcesEvent>(
                serde_json::json!({"message_id":id,"sources":sources}),
            )
        {
            self.extend(event.sources);
        }
        if let Some(status) = map.get("knowledge_retrieval") {
            self.status = serde_json::from_value(status.clone()).ok();
        }
    }
    fn job(&mut self, id: &str) {
        if !self.jobs.iter().any(|j| j == id) {
            self.jobs.push(id.into());
        }
    }
}

#[derive(Default, Clone)]
pub struct Session {
    pub answers: HashMap<String, Answer>,
    pending: HashMap<u64, (Option<String>, Answer)>,
    pub jobs: BTreeMap<String, Index>,
    pub polling: Option<u64>,
    pub history_window: Option<(u64, Option<String>)>,
    pub unavailable: std::collections::HashSet<String>,
}
impl Session {
    pub fn live(&self, id: u64) -> Option<(&str, &Answer)> {
        let (target, answer) = self.pending.get(&id)?;
        Some((target.as_deref().unwrap_or_default(), answer))
    }
    pub fn stream(&mut self, id: u64, event: Event) {
        let (target, answer) = self.pending.entry(id).or_default();
        match event {
            Event::Sources(e)
                if target.get_or_insert_with(|| e.message_id.0.clone()).as_str()
                    == e.message_id.0.as_str() =>
            {
                answer.extend(e.sources)
            }
            Event::Retrieval(e)
                if target.get_or_insert_with(|| e.message_id.0.clone()).as_str()
                    == e.message_id.0.as_str() =>
            {
                answer.status = Some(e.status)
            }
            Event::Index(e) => {
                answer.job(&e.job_id);
                self.progress(&e.job_id, e.status);
            }
            _ => {}
        }
    }
    pub fn finish(&mut self, id: u64, message: &str) {
        if let Some((target, answer)) = self.pending.remove(&id)
            && target.as_deref().is_none_or(|t| t == message)
            && !message.is_empty()
        {
            self.merge(message, answer);
        }
    }
    fn merge(&mut self, id: &str, answer: Answer) {
        let current = self.answers.entry(id.into()).or_default();
        current.extend(answer.sources);
        if answer.status.is_some() {
            current.status = answer.status;
        }
        for job in answer.jobs {
            current.job(&job);
        }
        current.results.extend(answer.results);
    }
    pub fn progress(&mut self, id: &str, status: Index) {
        if !id.trim().is_empty()
            && !matches!(self.jobs.get(id), Some(Index::Completed | Index::Failed))
            && !(self.jobs.get(id) == Some(&Index::Running) && status == Index::Queued)
        {
            self.unavailable.remove(id);
            self.jobs.insert(id.into(), status);
        }
    }
    pub fn active_jobs(&self) -> Vec<String> {
        self.jobs
            .iter()
            .filter(|(id, s)| {
                matches!(s, Index::Queued | Index::Running) && !self.unavailable.contains(*id)
            })
            .map(|(id, _)| id.clone())
            .collect()
    }
    pub fn tool(&mut self, id: u64, name: &str, call: &str, output: &str) {
        if !matches!(
            name,
            "knowledge_import" | "knowledge_create" | "knowledge_reindex" | "knowledge_status"
        ) {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(output) else { return };
        let count = |key: &str| v[key].as_u64().unwrap_or_default();
        let result = match name {
            "knowledge_import" | "knowledge_create" if v["items"].is_array() => {
                for item in v["items"].as_array().into_iter().flatten() {
                    if let Some(job) = item["job_id"].as_str().filter(|s| !s.trim().is_empty()) {
                        self.pending.entry(id).or_default().1.job(job);
                        self.progress(job, Index::Queued);
                    }
                }
                ResultSummary::Import {
                    queued: count("queued"),
                    failed: count("failed"),
                    uncertain: v["warning"].is_string(),
                }
            }
            "knowledge_reindex" if v["succeeded"].is_number() => ResultSummary::Reindex {
                success: count("succeeded"),
                failed: count("failed"),
                skipped: count("skipped"),
                remaining: count("remaining"),
            },
            "knowledge_status" => {
                let status = match v["status"].as_str() {
                    Some("queued" | "pending") => Index::Queued,
                    Some("processing" | "running") => Index::Running,
                    Some("completed") => Index::Completed,
                    Some("failed") => Index::Failed,
                    _ => return,
                };
                if let Some(job) = v["job_id"].as_str().filter(|s| !s.trim().is_empty()) {
                    self.pending.entry(id).or_default().1.job(job);
                    self.progress(job, status);
                    return;
                }
                ResultSummary::Document(status)
            }
            _ => return,
        };
        self.pending.entry(id).or_default().1.results.insert(call.into(), result);
    }
    pub fn restore(&mut self, history: History) {
        for (id, answer) in history.0.answers {
            self.merge(&id, answer);
        }
        for (job, status) in history.0.jobs {
            self.progress(&job, status);
        }
    }
}

#[derive(Default)]
pub struct Cache {
    generation: u64,
    sessions: HashMap<String, Session>,
    pub preview: Option<(ChangeContext, Target, Option<String>)>,
    pub preview_generation: u64,
}
impl Cache {
    pub fn session(&mut self, generation: u64, id: &str) -> &mut Session {
        if self.generation != generation {
            *self = Self { generation, ..Default::default() };
        }
        self.sessions.entry(id.into()).or_default()
    }
    pub fn get(&self, ctx: &ChangeContext) -> Option<&Session> {
        if self.generation != ctx.user_generation {
            return None;
        }
        self.sessions.get(&ctx.session_id)
    }
}
#[derive(Clone)]
pub struct History(Session);
impl History {
    pub fn read(session: &str, messages: &[message_types::WithParts]) -> Self {
        use message_types::{Info, Part, ToolState};
        let mut state = Session::default();
        for m in messages {
            let Info::Assistant(info) = &m.info else { continue };
            if info.session_id != session {
                continue;
            }
            for part in &m.parts {
                if part.session_id() != session || part.message_id() != info.id.as_str() {
                    continue;
                }
                match part {
                    Part::Text(t) => {
                        if let Some(map) = &t.metadata
                            && (map.contains_key("knowledge_sources")
                                || map.contains_key("knowledge_retrieval"))
                        {
                            state.pending.entry(0).or_default().1.metadata(&info.id, map);
                        }
                    }
                    Part::Tool(t) => {
                        if let ToolState::Completed(result) = &t.state {
                            state.tool(0, &t.tool, &t.call_id, &result.output);
                        }
                    }
                    _ => {}
                }
            }
            state.finish(0, &info.id);
        }
        Self(state)
    }
}
#[derive(Clone, PartialEq)]
pub struct Target {
    pub answer: String,
    pub source: Source,
}
#[derive(Clone)]
pub struct Action(pub ChangeContext, pub Operation);
impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KnowledgeDisplay")
    }
}
#[derive(Clone)]
pub enum Operation {
    Open(Target),
    Close,
    Loaded(u64, Option<String>),
    History(std::sync::Arc<History>),
    Poll,
    Polled(Vec<(String, Option<Index>)>),
}
