//! Chat wire boundary. Role eligibility and dispatch remain gateway decisions.
use crate::{GatewayChatStreamEvent, GatewayChatStreamRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use vw_api_session::{CollaborationDelta, CollaborationIntent, CollaborationSelection};

const OPTION: &str = "collaboration";
pub const COLLABORATION_EVENT: &str = "chat.collaboration";
// Keep the visible body within the Workbench message budget and the complete
// JSON event within the streaming turn budget. Attachments are separate.
pub const MAX_COLLABORATION_BODY_BYTES: usize = 64 * 1024;
pub const MAX_COLLABORATION_REFERENCES: usize = 64;
pub const MAX_COLLABORATION_REFERENCE_BYTES: usize = 1024;
pub const MAX_COLLABORATION_EVENT_BYTES: usize = 256 * 1024;
const INVALID: &str = "invalid collaboration intent";
const INVALID_EVENT: &str = "invalid chat.collaboration event";

fn validate_intent(intent: &CollaborationIntent) -> Result<(), &'static str> {
    let oversized = match &intent.selection {
        Some(CollaborationSelection::Keys(keys)) => {
            keys.len() > MAX_COLLABORATION_REFERENCES
                || keys.iter().any(|key| key.len() > MAX_COLLABORATION_REFERENCE_BYTES)
        }
        Some(CollaborationSelection::Mentions(mentions)) => {
            mentions.len() > MAX_COLLABORATION_REFERENCES
                || mentions.iter().any(|m| {
                    m.key.len() > MAX_COLLABORATION_REFERENCE_BYTES
                        || m.label.len() > MAX_COLLABORATION_REFERENCE_BYTES
                })
        }
        None => false,
    };
    if oversized || intent.body.len() > MAX_COLLABORATION_BODY_BYTES {
        return Err("collaboration input exceeds limit");
    }
    intent.validate().map_err(|_| INVALID)
}

/// Parse options alone. Use the request accessor before dispatch to bind the body.
pub fn read_collaboration(options: &Value) -> Result<Option<CollaborationIntent>, &'static str> {
    let Some(raw) = options.as_object().ok_or("expected chat options object")?.get(OPTION) else {
        return Ok(None);
    };
    // Bound allocations before deserializing owned strings and vectors.
    if raw["body"].as_str().is_some_and(|s| s.len() > MAX_COLLABORATION_BODY_BYTES)
        || ["keys", "mentions"].iter().any(|field| {
            raw["selection"][*field].as_array().is_some_and(|entries| {
                entries.len() > MAX_COLLABORATION_REFERENCES
                    || entries.iter().any(|entry| {
                        [entry, &entry["key"], &entry["label"]].iter().any(|v| {
                            v.as_str().is_some_and(|s| s.len() > MAX_COLLABORATION_REFERENCE_BYTES)
                        })
                    })
            })
        })
    {
        return Err("collaboration input exceeds limit");
    }
    let intent = CollaborationIntent::deserialize(raw).map_err(|_| INVALID)?;
    validate_intent(&intent)?;
    Ok(Some(intent))
}

impl GatewayChatStreamRequest {
    // Only a single unannotated text block is a body. Never concatenate
    // resource text or search history for a matching substring.
    fn check_collaboration_body(&self, body: &str) -> Result<(), &'static str> {
        let message = self.messages.last().ok_or(INVALID)?;
        if message["role"] != "user" {
            return Err(INVALID);
        }
        let text = match &message["content"] {
            Value::String(text) => text.as_str(),
            Value::Array(parts) => {
                let mut visible = None;
                for part in parts {
                    match part["type"].as_str() {
                        Some("text")
                            if visible.is_none()
                                && part.as_object().is_some_and(|m| m.len() == 2) =>
                        {
                            visible = Some(part["text"].as_str().ok_or(INVALID)?);
                        }
                        Some("image" | "resource" | "audio" | "file" | "image_url") => {}
                        _ => return Err(INVALID),
                    }
                }
                visible.ok_or(INVALID)?
            }
            _ => return Err(INVALID),
        };
        if text != body {
            return Err("collaboration body does not match user message");
        }
        Ok(())
    }

    pub fn collaboration(&self) -> Result<Option<CollaborationIntent>, &'static str> {
        let Some(options) = &self.options else { return Ok(None) };
        let intent = read_collaboration(options)?;
        if let Some(intent) = &intent {
            self.check_collaboration_body(&intent.body)?;
        }
        Ok(intent)
    }

    pub fn set_collaboration(&mut self, intent: &CollaborationIntent) -> Result<(), &'static str> {
        validate_intent(intent)?;
        self.check_collaboration_body(&intent.body)?;
        if let Some(options) = &self.options {
            crate::read_knowledge_dataset_ids(options)?;
        }
        let value = serde_json::to_value(intent).map_err(|_| INVALID)?;
        self.options
            .get_or_insert_with(|| serde_json::json!({}))
            .as_object_mut()
            .ok_or("expected chat options object")?
            .insert(OPTION.into(), value);
        Ok(())
    }
}

#[derive(Serialize)]
struct Event<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(flatten)]
    delta: &'a CollaborationDelta,
}

// Stop counting at the budget without allocating an unbounded serialized copy.
struct Budget(usize);
impl std::io::Write for Budget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 =
            self.0.checked_sub(bytes.len()).ok_or_else(|| std::io::Error::other(INVALID_EVENT))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn check_event_size(value: &impl Serialize) -> Result<(), &'static str> {
    serde_json::to_writer(Budget(MAX_COLLABORATION_EVENT_BYTES), value)
        .map_err(|_| "collaboration event exceeds limit")
}

fn validate_delta(delta: &CollaborationDelta) -> Result<(), &'static str> {
    let run = &delta.run;
    if run.seq == 0
        || [&run.run_id, &run.parent_session_id, &run.parent_message_id, &run.request_id]
            .iter()
            .any(|id| id.trim().is_empty())
    {
        return Err(INVALID_EVENT);
    }
    Ok(())
}

pub fn encode_collaboration_event(delta: &CollaborationDelta) -> Result<Value, &'static str> {
    validate_delta(delta)?;
    let event = Event { kind: COLLABORATION_EVENT, delta };
    check_event_size(&event)?;
    serde_json::to_value(event).map_err(|_| INVALID_EVENT)
}

pub fn decode_collaboration_event(
    payload: &Value,
) -> Result<Option<CollaborationDelta>, &'static str> {
    if payload["type"] != COLLABORATION_EVENT {
        return Ok(None);
    }
    check_event_size(payload)?;
    let delta = CollaborationDelta::deserialize(payload).map_err(|_| INVALID_EVENT)?;
    validate_delta(&delta)?;
    // The flattened session DTO ignores extra fields. Reject noncanonical
    // envelopes here so unrecognized server data cannot pass through.
    if serde_json::to_value(Event { kind: COLLABORATION_EVENT, delta: &delta })
        .map_err(|_| INVALID_EVENT)?
        != *payload
    {
        return Err(INVALID_EVENT);
    }
    Ok(Some(delta))
}

impl GatewayChatStreamEvent {
    pub fn is_collaboration(&self) -> bool {
        matches!(self, Self::Other(value) if value["type"] == COLLABORATION_EVENT)
    }
    pub fn collaboration(&self) -> Result<Option<CollaborationDelta>, &'static str> {
        match self {
            Self::Other(payload) => decode_collaboration_event(payload),
            _ => Ok(None),
        }
    }
}
