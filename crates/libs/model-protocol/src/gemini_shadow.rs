//! Opaque Gemini receipts owned by an authorized route, never by client headers.
use model_relay_state::ReferenceScope;
use axum::http::StatusCode;
use serde_json::Value;
use std::{collections::HashMap, sync::Arc, time::{Duration, Instant}};

const TTL: Duration = Duration::from_secs(1800);
const CAPACITY: usize = 1024;
const MAX_PART: usize = 64 * 1024;

struct Receipt {
    scope: ReferenceScope,
    session: String,
    id: String,
    part: Value,
    created: Instant,
}
#[derive(Default)]
pub struct Store(parking_lot::Mutex<Vec<Receipt>>);
impl Store {
    pub fn clear(&self) { self.0.lock().clear(); }
}

#[derive(Clone)]
pub struct Context {
    pub store: Arc<Store>,
    pub scope: ReferenceScope,
    pub session: String,
    pub cancelled: tokio_util::sync::CancellationToken,
}
impl Context {
    /// Each client-visible random call id is a session receipt, never an authority.
    /// Exact call contents must match as well; names alone cannot select a receipt.
    pub fn replay(&self, body: &mut Value) -> Result<(), StatusCode> {
        self.restore(body, false)
    }

    /// Older Chat turns can be replayed after the in-memory receipts expire.
    /// The current tool turn still requires a receipt for every issued call.
    pub fn replay_chat(&self, body: &mut Value) -> Result<(), StatusCode> {
        self.restore(body, true)
    }

    fn restore(&self, body: &mut Value, allow_historical: bool) -> Result<(), StatusCode> {
        let mut entries = self.store.0.lock();
        if self.cancelled.is_cancelled() {
            return Err(StatusCode::FORBIDDEN);
        }
        entries.retain(|r| r.created.elapsed() < TTL);
        let Some(contents) = body["contents"].as_array_mut() else { return Ok(()) };
        let current_turn = contents
            .iter()
            .rposition(|content| {
                content["role"] == "user"
                    && content["parts"].as_array().is_some_and(|parts| {
                        parts.iter().any(|part| part.get("functionResponse").is_none())
                    })
            })
            .unwrap_or(0);
        let mut restored_ids = HashMap::new();
        for (index, content) in contents.iter_mut().enumerate() {
            let model = content["role"] == "model";
            let Some(parts) = content["parts"].as_array_mut() else { continue };
            for part in parts {
                if let Some(response) = part.get_mut("functionResponse") {
                    if let Some(id) =
                        response["id"].as_str().filter(|id| id.starts_with("shiju_gemini_"))
                    {
                        let (name, original): (String, Option<Value>) =
                            restored_ids.remove(id).ok_or(StatusCode::FORBIDDEN)?;
                        if model || response["name"].as_str() != Some(name.as_str()) {
                            return Err(StatusCode::FORBIDDEN);
                        }
                        let fields = response.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
                        fields.remove("id");
                        if let Some(original) = original {
                            fields.insert("id".into(), original);
                        }
                    }
                    continue;
                }
                let Some(call) = part.get("functionCall") else { continue };
                let Some(id) = call["id"].as_str() else { continue };
                let name = || {
                    call["name"].as_str().map(str::to_owned).ok_or(StatusCode::BAD_REQUEST)
                };
                if let Some(r) = entries
                    .iter()
                    .find(|r| r.scope == self.scope && r.session == self.session && r.id == id)
                {
                    if !model || call["name"] != r.part["functionCall"]["name"]
                        || call["args"] != r.part["functionCall"]["args"] {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    let original = r.part["functionCall"].get("id")
                        .filter(|id| id.is_string()).cloned();
                    restored_ids.insert(id.to_owned(), (name()?, original));
                    *part = r.part.clone();
                } else if id.starts_with("shiju_gemini_") {
                    if !allow_historical || !model || index >= current_turn {
                        return Err(StatusCode::FORBIDDEN);
                    }
                    restored_ids.insert(id.to_owned(), (name()?, None));
                    part["functionCall"]
                        .as_object_mut()
                        .ok_or(StatusCode::BAD_REQUEST)?
                        .remove("id");
                }
            }
        }
        Ok(())
    }

    /// Strip opaque metadata on authorized conversion paths. Native and
    /// legacy relay validation keep their existing strict field policy.
    pub fn capture(&self, body: &mut Value) -> Result<(), StatusCode> {
        let Some(parts) = body.pointer_mut("/candidates/0/content/parts").and_then(Value::as_array_mut) else { return Ok(()) };
        let mut pending = Vec::new();
        for part in parts {
            for key in ["thoughtSignature", "thought_signature"] {
                if part.get(key).is_some_and(|v| !v.is_null() && !v.is_string()) {
                    return Err(StatusCode::BAD_GATEWAY);
                }
            }
            if let Some(call) = part.get_mut("functionCall") {
                let fields = call.as_object_mut().ok_or(StatusCode::BAD_GATEWAY)?;
                if fields.get("id").is_some_and(|id| !id.is_null() && !id.is_string()) {
                    return Err(StatusCode::BAD_GATEWAY);
                }
                if fields.get("id").is_some_and(|id| id.as_str().is_none_or(str::is_empty)) {
                    fields.remove("id");
                }
                if !fields.entry("args").or_insert_with(|| serde_json::json!({})).is_object()
                    || fields.get("name").and_then(Value::as_str).is_none_or(str::is_empty)
                    || part.to_string().len() > MAX_PART
                {
                    return Err(StatusCode::BAD_GATEWAY);
                }
                let id = format!("shiju_gemini_{}", uuid::Uuid::new_v4().simple());
                pending.push(Receipt { scope: self.scope.clone(), id: id.clone(), part: part.clone(), session: self.session.clone(), created: Instant::now() });
                part["functionCall"]["id"] = id.into();
            }
            let object = part.as_object_mut().ok_or(StatusCode::BAD_GATEWAY)?;
            object.remove("thoughtSignature");
            object.remove("thought_signature");
        }
        let mut entries = self.store.0.lock();
        if self.cancelled.is_cancelled() {
            return Err(StatusCode::FORBIDDEN);
        }
        entries.retain(|r| r.created.elapsed() < TTL);
        entries.extend(pending);
        let excess = entries.len().saturating_sub(CAPACITY);
        entries.drain(..excess);
        Ok(())
    }
}
