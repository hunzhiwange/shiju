pub use question_types::*;

use agent_bus as bus;
use agent_log as log;
use ordered_id as id;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;
use std::sync::Mutex;
use tokio::sync::oneshot;

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    let mut tags = Map::new();
    tags.insert("service".to_string(), Value::String("question".to_string()));
    log::create(Some(tags))
});

pub mod event {
    use agent_bus as bus;

    pub const ASKED: bus::Definition = bus::Definition { r#type: "question.asked" };
    pub const REPLIED: bus::Definition = bus::Definition { r#type: "question.replied" };
    pub const REJECTED: bus::Definition = bus::Definition { r#type: "question.rejected" };
}

#[derive(Debug)]
pub enum Error {
    Id(id::Error),
    Rejected(RejectedError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Id(e) => write!(f, "{}", e),
            Error::Rejected(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<id::Error> for Error {
    fn from(value: id::Error) -> Self {
        Error::Id(value)
    }
}

struct Pending {
    tenant: vw_api_transport::TenantScope,
    sensitive: bool,
    info: Request,
    tx: oneshot::Sender<Result<Vec<Answer>, RejectedError>>,
}

#[derive(Default)]
struct State {
    pending: HashMap<String, Pending>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

struct PendingGuard(String);
impl Drop for PendingGuard {
    fn drop(&mut self) {
        let pending = STATE.lock().unwrap_or_else(|e| e.into_inner()).pending.remove(&self.0);
        if let Some(pending) = pending {
            let _ = bus::publish(
                event::REJECTED,
                serde_json::json!({
                    "sessionID": pending.info.session_id,
                    "requestID": pending.info.id,
                }),
                None,
            );
        }
    }
}

pub async fn ask(input: AskInput, tenant: vw_api_transport::TenantScope) -> Result<Vec<Answer>, Error> {
    ask_inner(input, false, None, tenant).await
}

pub async fn ask_sensitive(
    input: AskInput,
    form: question_types::McpForm,
    tenant: vw_api_transport::TenantScope,
) -> Result<Vec<Answer>, Error> {
    ask_inner(input, true, Some(form), tenant).await
}

async fn ask_inner(
    input: AskInput,
    sensitive: bool,
    mcp_form: Option<question_types::McpForm>,
    tenant: vw_api_transport::TenantScope,
) -> Result<Vec<Answer>, Error> {
    let id = id::ascending(id::Prefix::Question, None)?;
    LOGGER.info(
        "asking",
        Some(extra([
            ("id", Value::String(id.clone())),
            ("questions", Value::Number((input.questions.len() as i64).into())),
        ])),
    );

    let (tx, rx) = oneshot::channel::<Result<Vec<Answer>, RejectedError>>();
    let req = Request {
        mcp_form,
        id: id.clone(),
        session_id: input.session_id,
        questions: input.questions,
        tool: input.tool,
    };

    {
        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        lock.pending.insert(
            id.clone(),
            Pending {
                sensitive,
                tenant,
                info: req.clone(),
                tx,
            },
        );
    }

    let _pending_guard = PendingGuard(id);
    let _ = bus::publish(event::ASKED, &req, None);

    match rx.await {
        Ok(Ok(answers)) => Ok(answers),
        Ok(Err(e)) => Err(Error::Rejected(e)),
        Err(_) => Err(Error::Rejected(RejectedError)),
    }
}

pub fn reply(input: ReplyInput, tenant: vw_api_transport::TenantScope) {
    let pending = {
        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if lock
            .pending
            .get(&input.request_id)
            .is_some_and(|p| p.tenant == tenant)
        {
            lock.pending.remove(&input.request_id)
        } else {
            None
        }
    };

    let Some(existing) = pending else {
        LOGGER.warn(
            "reply for unknown request",
            Some(extra([("requestID", Value::String(input.request_id))])),
        );
        return;
    };

    LOGGER.info(
        "replied",
        Some(extra([
            ("requestID", Value::String(existing.info.id.clone())),
            ("answer_count", Value::from(input.answers.len())),
        ])),
    );

    let _ = bus::publish(
        event::REPLIED,
        serde_json::json!({
            "sessionID": existing.info.session_id,
            "requestID": existing.info.id,
            "answers": if existing.sensitive { Value::Null } else { serde_json::to_value(&input.answers).unwrap_or(Value::Null) },
        }),
        None,
    );

    let _ = existing.tx.send(Ok(input.answers));
}

pub fn reject(request_id: impl Into<String>, tenant: vw_api_transport::TenantScope) {
    let request_id = request_id.into();
    let pending = {
        let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if lock
            .pending
            .get(&request_id)
            .is_some_and(|p| p.tenant == tenant)
        {
            lock.pending.remove(&request_id)
        } else {
            None
        }
    };

    let Some(existing) = pending else {
        LOGGER.warn(
            "reject for unknown request",
            Some(extra([("requestID", Value::String(request_id))])),
        );
        return;
    };

    LOGGER.info("rejected", Some(extra([("requestID", Value::String(existing.info.id.clone()))])));

    let _ = bus::publish(
        event::REJECTED,
        serde_json::json!({
            "sessionID": existing.info.session_id,
            "requestID": existing.info.id,
        }),
        None,
    );

    let _ = existing.tx.send(Err(RejectedError));
}

pub fn list(tenant: vw_api_transport::TenantScope) -> Vec<Request> {
    let lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
    lock.pending
        .values()
        .filter(|p| p.tenant == tenant)
        .map(|p| p.info.clone())
        .collect()
}

fn extra<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
