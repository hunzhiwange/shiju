use agent_log as log;
use agent_project::instance;
use agent_snapshot as snapshot;
use agent_storage as storage;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use vw_api_session::{GatewaySessionChangeDetails, SessionChangeCoverage, SessionChangeScope};

use std::fmt;

use std::sync::LazyLock;

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("session.summary".to_string()));
        m
    }))
});

#[derive(Debug)]
pub enum Error {
    Session(crate::session_lifecycle::Error),
    Snapshot(snapshot::Error),
    Llm(llm_runtime::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Session(e) => write!(f, "{}", e),
            Error::Snapshot(e) => write!(f, "{}", e),
            Error::Llm(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<crate::session_lifecycle::Error> for Error {
    fn from(value: crate::session_lifecycle::Error) -> Self {
        Error::Session(value)
    }
}

impl From<snapshot::Error> for Error {
    fn from(value: snapshot::Error) -> Self {
        Error::Snapshot(value)
    }
}

impl From<llm_runtime::Error> for Error {
    fn from(value: llm_runtime::Error) -> Self {
        Error::Llm(value)
    }
}

impl From<storage::Error> for Error {
    fn from(value: storage::Error) -> Self {
        Error::Session(crate::session_lifecycle::Error::Storage(value))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummarizeInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

pub async fn summarize<H: crate::session_io::SessionIo>(
    input: SummarizeInput,
) -> Result<(), Error> {
    let _history = crate::message::lock_history(&input.session_id).await;
    let mut all = crate::message::messages(&input.session_id, None).await?;
    all.sort_by(|a, b| a.info.id().cmp(b.info.id()));

    refresh_stream_diff_summary::<H>(&input.session_id).await?;
    summarize_message(&input.session_id, &input.message_id, &all).await?;
    Ok(())
}

// Legacy totals cannot represent unknown counts. Only publish a proven net value.
fn totals(details: &GatewaySessionChangeDetails) -> Option<session_info::Summary> {
    if details.coverage != SessionChangeCoverage::Complete {
        return None;
    }
    let mut summary = session_info::Summary {
        additions: 0,
        deletions: 0,
        files: details.files.len() as i64,
        diffs: None,
    };
    for item in &details.files {
        let counts = item.file.counts?;
        summary.additions = summary.additions.checked_add(counts.additions.try_into().ok()?)?;
        summary.deletions = summary.deletions.checked_add(counts.deletions.try_into().ok()?)?;
    }
    Some(summary)
}

pub async fn refresh_stream_diff_summary<H: crate::session_io::SessionIo>(
    session_id: &str,
) -> Result<Option<session_info::Summary>, Error> {
    let changes = changes(DiffInput { session_id: session_id.into(), message_id: None }).await?;
    if changes.record.is_none() {
        return Ok(None);
    }
    let summary = totals(&changes.details());
    H::update(session_id, |draft| draft.summary = summary.clone()).await?;
    Ok(summary)
}

pub async fn refresh_session_diff_summary<H: crate::session_io::SessionIo>(
    session_id: &str,
) -> Result<session_info::Summary, Error> {
    refresh_stream_diff_summary::<H>(session_id).await?.ok_or_else(|| {
        Error::Session(session_info::Error::Runtime(anyhow::anyhow!(
            "session change totals unavailable"
        )))
    })
}

async fn summarize_message(
    session_id: &str,
    message_id: &str,
    messages: &[crate::message::WithParts],
) -> Result<(), Error> {
    let Some(msg_with_parts) = messages.iter().find(|m| m.info.id() == message_id) else {
        return Ok(());
    };
    let crate::message::Info::User(user) = msg_with_parts.info.clone() else { return Ok(()) };
    let mut user = *user;

    // Keep full file contents in private history, never in the model transcript.
    let diffs = compute_diff(std::slice::from_ref(msg_with_parts))?
        .into_iter()
        .map(|mut file| {
            file.before.clear();
            file.after.clear();
            file
        })
        .collect();

    let mut summary = user.summary.clone().unwrap_or(crate::message::FileDiffSummary {
        title: None,
        body: None,
        diffs: Vec::new(),
    });
    summary.diffs = diffs;
    user.summary = Some(summary);

    crate::message::update_message(&crate::message::Info::User(Box::new(user.clone()))).await?;

    let text_part = msg_with_parts.parts.iter().find_map(|p| match p {
        crate::message::Part::Text(t) if t.synthetic != Some(true) => Some(t.text.clone()),
        _ => None,
    });

    if user.summary.as_ref().and_then(|s| s.title.as_ref()).is_none() {
        let Some(text) = text_part else { return Ok(()) };
        let title = crate::title::generate_message_title(session_id, user.clone(), text).await?;

        if let Some(title) = title {
            if let Some(s) = user.summary.as_mut() {
                s.title = Some(title.clone());
            }
            LOGGER.info("title", Some(extra([("title", Value::String(title))])));
            crate::message::update_message(&crate::message::Info::User(Box::new(user))).await?;
        }
    }

    Ok(())
}

pub struct Changes {
    session_id: String,
    scope: SessionChangeScope,
    record: Option<(u64, crate::turn_diff::TurnDiffTracker)>,
}

impl Changes {
    pub fn details(self) -> GatewaySessionChangeDetails {
        let (revision, coverage, files) = match self.record {
            Some((revision, mut tracker)) => (revision, tracker.coverage(), tracker.files()),
            None => (0, SessionChangeCoverage::Unavailable, Vec::new()),
        };
        GatewaySessionChangeDetails {
            session_id: self.session_id,
            scope: self.scope,
            revision,
            coverage,
            files,
        }
    }

    pub fn legacy_files(self) -> Vec<snapshot::FileDiff> {
        self.record.map(|(_, tracker)| tracker.legacy_files()).unwrap_or_default()
    }
}

async fn persisted_user(session: &str, id: &str) -> Result<String, session_info::Error> {
    use crate::message::{Info, get};
    let invalid = || {
        session_info::Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: "message not found in session".into(),
        }))
    };
    let valid = |key: &str| {
        !key.trim().is_empty() && !matches!(key, "." | "..") && !key.contains(['/', '\\', '\0'])
    };
    if !valid(session) || !valid(id) {
        return Err(invalid());
    }
    match get(session, id).await?.info {
        Info::User(user) if user.session_id == session && user.id == id => Ok(user.id),
        Info::Assistant(reply)
            if reply.session_id == session && reply.id == id && valid(&reply.parent_id) =>
        {
            match get(session, &reply.parent_id).await?.info {
                Info::User(user) if user.session_id == session && user.id == reply.parent_id => {
                    Ok(user.id)
                }
                _ => Err(invalid()),
            }
        }
        _ => Err(invalid()),
    }
}

pub async fn changes(input: DiffInput) -> Result<Changes, session_info::Error> {
    let tenant = session_store::ui_store::current_tenant_scope();
    let project = crate::session_lifecycle::project_id()?;
    let directory = instance::directory();
    let session = input.session_id;
    let user = match input.message_id {
        Some(id) => Some(
            match crate::turn_history::active_user(&tenant, &project, &directory, &session, &id) {
                Some(user) => user,
                None => persisted_user(&session, &id).await?,
            },
        ),
        None => None,
    };
    let record = crate::turn_history::read_tracker(
        &tenant,
        &project,
        &directory,
        &session,
        user.as_deref(),
    )?;
    let scope = match user {
        Some(message_id) => SessionChangeScope::Turn { message_id },
        None => SessionChangeScope::Session,
    };
    Ok(Changes { session_id: session, scope, record })
}

pub async fn diff(input: DiffInput) -> Vec<snapshot::FileDiff> {
    changes(input).await.map(Changes::legacy_files).unwrap_or_default()
}

/// A slice is only unambiguous when every message belongs to the same turn.
/// The full-session query must be explicit, never inferred from a subset.
pub fn compute_diff(input: &[crate::message::WithParts]) -> Result<Vec<snapshot::FileDiff>, Error> {
    let mut scope = None;
    for item in input {
        let key = match &item.info {
            crate::message::Info::User(user) => (&user.session_id, &user.id),
            crate::message::Info::Assistant(reply) => (&reply.session_id, &reply.parent_id),
        };
        if scope.replace(key).is_some_and(|previous| previous != key) {
            return Err(Error::Session(session_info::Error::Runtime(anyhow::anyhow!(
                "ambiguous change scope"
            ))));
        }
    }
    let Some((session, user)) = scope else { return Ok(Vec::new()) };
    let Some(project) = instance::project() else { return Ok(Vec::new()) };
    let record = crate::turn_history::read_tracker(
        &session_store::ui_store::current_tenant_scope(),
        &project.id,
        &instance::directory(),
        session,
        Some(user),
    )
    .map_err(session_info::Error::Runtime)?;
    Ok(record.map(|(_, tracker)| tracker.legacy_files()).unwrap_or_default())
}

fn extra<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}
#[cfg(test)]
#[path = "summary_tests.rs"]
mod summary_tests;
