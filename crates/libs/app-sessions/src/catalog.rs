use std::collections::HashMap;
use std::time::{Duration, Instant};
use uuid::Uuid;
use vw_api_external_session::{ExternalSessionErrorCode, SessionMeta, SessionProvider};
use vw_api_transport::ProjectScope;

const SNAPSHOT_TTL: Duration = Duration::from_secs(300);
const MAX_SESSIONS: usize = 50_000;
const MAX_CURSORS: usize = 512;
pub const MAX_PAGE_SIZE: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogQuery {
    pub provider: Option<SessionProvider>,
    pub target_host: Option<String>,
    pub instance_id: Option<String>,
    pub project_dir: Option<String>,
    pub search: String,
    pub page_size: usize,
}

#[derive(Debug, Clone)]
pub struct CatalogPage {
    pub sessions: Vec<SessionMeta>,
    pub total: usize,
    pub next_cursor: Option<String>,
}

struct Position {
    query: CatalogQuery,
    offset: usize,
}

struct CatalogEntry {
    meta: SessionMeta,
    search_text: String,
}

pub struct Catalog {
    scope: ProjectScope,
    sessions: Vec<CatalogEntry>,
    created: Instant,
    cursors: HashMap<String, Position>,
}

impl Catalog {
    pub fn from_batches(
        scope: ProjectScope,
        batches: impl IntoIterator<Item = Result<Vec<SessionMeta>, String>>,
    ) -> Result<Self, ExternalSessionErrorCode> {
        let mut unique = HashMap::new();
        for batch in batches {
            for session in batch.map_err(|_| ExternalSessionErrorCode::StorageUnavailable)? {
                if session.identity.scope != scope {
                    return Err(ExternalSessionErrorCode::Forbidden);
                }
                super::identity::validate_identity(&session.identity)?;
                if let Some(existing) = unique.get(&session.identity) {
                    if existing != &session {
                        return Err(ExternalSessionErrorCode::Conflict);
                    }
                    continue;
                }
                if unique.len() >= MAX_SESSIONS {
                    return Err(ExternalSessionErrorCode::StorageUnavailable);
                }
                unique.insert(session.identity.clone(), session);
            }
        }
        let mut keyed = Vec::with_capacity(unique.len());
        for session in unique.into_values() {
            let identity = serde_json::to_string(&session.identity)
                .map_err(|_| ExternalSessionErrorCode::StorageUnavailable)?;
            keyed.push((session, identity));
        }
        keyed.sort_by(|(a, a_key), (b, b_key)| {
            activity(b).cmp(&activity(a)).then_with(|| a_key.cmp(b_key))
        });
        let sessions = keyed
            .into_iter()
            .map(|(meta, _)| {
                let search_text = build_search_text(&meta);
                CatalogEntry { meta, search_text }
            })
            .collect();
        Ok(Self { scope, sessions, created: Instant::now(), cursors: HashMap::new() })
    }

    pub fn page(
        &mut self,
        authorized_scope: &ProjectScope,
        query: &CatalogQuery,
        cursor: Option<&str>,
    ) -> Result<CatalogPage, ExternalSessionErrorCode> {
        if authorized_scope != &self.scope {
            return Err(ExternalSessionErrorCode::Forbidden);
        }
        if self.created.elapsed() >= SNAPSHOT_TTL {
            self.cursors.clear();
            return Err(ExternalSessionErrorCode::CursorExpired);
        }
        if query.page_size == 0 || query.page_size > MAX_PAGE_SIZE || query.search.len() > 4096 {
            return Err(ExternalSessionErrorCode::InvalidInput);
        }
        let offset = match cursor {
            Some(token) => {
                let position =
                    self.cursors.get(token).ok_or(ExternalSessionErrorCode::CursorExpired)?;
                if &position.query != query {
                    return Err(ExternalSessionErrorCode::CursorExpired);
                }
                position.offset
            }
            None => 0,
        };
        let words = search_words(&query.search);
        let mut total = 0usize;
        let target_end = offset.saturating_add(query.page_size);
        let mut sessions = Vec::with_capacity(query.page_size);
        for entry in &self.sessions {
            if !matches_entry(entry, query, &words) {
                continue;
            }
            if total >= offset && total < target_end {
                sessions.push(entry.meta.clone());
            }
            total += 1;
        }
        if offset > total {
            return Err(ExternalSessionErrorCode::CursorExpired);
        }
        let end = target_end.min(total);
        let next_cursor = if end < total {
            if let Some((token, _)) = self
                .cursors
                .iter()
                .find(|(_, position)| position.offset == end && &position.query == query)
            {
                Some(token.clone())
            } else {
                if self.cursors.len() >= MAX_CURSORS {
                    return Err(ExternalSessionErrorCode::CursorExpired);
                }
                let token = Uuid::new_v4().to_string();
                self.cursors.insert(token.clone(), Position { query: query.clone(), offset: end });
                Some(token)
            }
        } else {
            None
        };
        Ok(CatalogPage { sessions, total, next_cursor })
    }
}

fn activity(session: &SessionMeta) -> i64 {
    session.last_active_at.or(session.created_at).unwrap_or(0)
}

fn build_search_text(session: &SessionMeta) -> String {
    let fields = [
        Some(session.identity.session_id.0.as_str()),
        session.title.as_deref(),
        session.summary.as_deref(),
        session.project_dir.as_deref(),
        session.source_path.as_deref(),
    ];
    let capacity: usize = fields.iter().flatten().map(|field| field.len() + 1).sum();
    let mut out = String::with_capacity(capacity);
    for field in fields.into_iter().flatten() {
        if !out.is_empty() {
            out.push('\0');
        }
        if field.is_ascii() {
            for byte in field.bytes() {
                out.push(byte.to_ascii_lowercase() as char);
            }
        } else {
            for ch in field.chars() {
                for lower in ch.to_lowercase() {
                    out.push(lower);
                }
            }
        }
    }
    out
}

fn search_words(query: &str) -> Vec<String> {
    let mut words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| if word.is_ascii() { word.to_ascii_lowercase() } else { word.to_lowercase() })
        .collect();
    if words.len() > 1 {
        words.sort_unstable();
        words.dedup();
    }
    words
}

fn matches_entry(entry: &CatalogEntry, query: &CatalogQuery, words: &[String]) -> bool {
    let session = &entry.meta;
    query.provider.is_none_or(|provider| session.identity.provider == provider)
        && query.target_host.as_ref().is_none_or(|host| &session.identity.target_host == host)
        && query
            .instance_id
            .as_ref()
            .is_none_or(|instance| &session.identity.instance_id == instance)
        && query.project_dir.as_ref().is_none_or(|dir| session.project_dir.as_ref() == Some(dir))
        && matches_words(&entry.search_text, words)
}

fn matches_words(search_text: &str, words: &[String]) -> bool {
    words.is_empty() || words.iter().all(|word| search_text.contains(word.as_str()))
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod catalog_tests;
