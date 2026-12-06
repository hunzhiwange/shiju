//! Replay Responses state that the managed Auggie Chat wire cannot carry.
use axum::http::StatusCode;
use model_relay_state::ConnectionRelayIdentity;
use ring::digest::{Context, Digest, SHA256};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Arc, LazyLock, Mutex},
};

pub(super) static REPLAY: LazyLock<Arc<Replay>> = LazyLock::new(Default::default);

const MAX_TURNS: usize = 512;
const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Replay(Mutex<VecDeque<RecordedTurn>>);

struct RecordedTurn {
    scope: ConnectionRelayIdentity,
    transcript: Digest,
    output: Vec<Value>,
    bytes: usize,
}

pub(super) struct Turn {
    replay: Arc<Replay>,
    scope: ConnectionRelayIdentity,
    transcript: Context,
    tools: BTreeSet<String>,
}

fn hash_item(transcript: &mut Context, item: &Value) {
    let mut canonical = item.clone();
    if canonical["type"] == "function_call"
        && let Some(arguments) = canonical["arguments"].as_str()
        && let Ok(arguments) = serde_json::from_str::<Value>(arguments)
    {
        // The client can reserialize the same JSON arguments when saving its tool history.
        canonical["arguments"] = arguments;
    }
    canonical.sort_all_objects();
    let json = canonical.to_string();
    transcript.update(&(json.len() as u64).to_be_bytes());
    transcript.update(json.as_bytes());
}

fn is_assistant(item: &Value) -> bool {
    item["role"] == "assistant" || item["type"] == "function_call"
}

impl Replay {
    pub(super) fn prepare(
        self: &Arc<Self>,
        scope: ConnectionRelayIdentity,
        body: &mut Value,
    ) -> Result<Turn, StatusCode> {
        let input = body["input"].as_array_mut().ok_or(StatusCode::BAD_REQUEST)?;
        let entries = self.0.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let mut transcript = Context::new(&SHA256);
        let mut replayed = Vec::with_capacity(input.len());
        let mut remaining = input.as_slice();
        while let Some((item, tail)) = remaining.split_first() {
            if !is_assistant(item) {
                hash_item(&mut transcript, item);
                replayed.push(item.clone());
                remaining = tail;
                continue;
            }
            let call_count = tail.iter().take_while(|item| item["type"] == "function_call").count();
            let (assistant, tail) = remaining.split_at(1 + call_count);
            for item in assistant {
                hash_item(&mut transcript, item);
            }
            let digest = transcript.clone().finish();
            if let Some(entry) = entries
                .iter()
                .rev()
                .find(|entry| entry.scope == scope && entry.transcript.as_ref() == digest.as_ref())
            {
                replayed.extend_from_slice(&entry.output);
            } else if assistant.iter().any(|item| item["type"] == "function_call") {
                // A syntactically valid Chat tool result alone cannot establish
                // that this subscription and transcript issued the call.
                return Err(StatusCode::FORBIDDEN);
            } else {
                replayed.extend_from_slice(assistant);
            }
            remaining = tail;
        }
        *input = replayed;
        body["include"] = json!(["reasoning.encrypted_content"]);
        let tools = body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
            .collect();
        Ok(Turn { replay: self.clone(), scope, transcript, tools })
    }
}

impl Turn {
    /// Called only after the stream and its complete Chat projection were verified.
    pub(super) fn complete(mut self, output: &Value) -> Result<(), StatusCode> {
        let bad = StatusCode::BAD_GATEWAY;
        let mut native = Vec::new();
        let mut text = String::new();
        let mut calls = Vec::new();
        for item in output.as_array().ok_or(bad)? {
            match item["type"].as_str() {
                Some("reasoning") => {
                    if let Some(item) =
                        model_protocol::reasoning_bridge::replayable_openai_reasoning(item)
                    {
                        native.push(item);
                    }
                }
                Some("message") => {
                    let mut message_text = String::new();
                    for part in item["content"].as_array().ok_or(bad)? {
                        message_text.push_str(part["text"].as_str().ok_or(bad)?);
                    }
                    if !message_text.is_empty() {
                        text.push_str(&message_text);
                        native.push(
                            json!({"type":"message","role":"assistant","content":message_text}),
                        );
                    }
                }
                Some("function_call") => {
                    let name = item["name"].as_str().ok_or(bad)?;
                    if !self.tools.contains(name) {
                        return Err(bad);
                    }
                    let call = json!({"type":"function_call","call_id":item["call_id"],
                        "name":item["name"],"arguments":item["arguments"]});
                    calls.push(call.clone());
                    native.push(call);
                }
                _ => return Err(bad),
            }
        }
        if !text.is_empty() {
            hash_item(
                &mut self.transcript,
                &json!({"type":"message","role":"assistant","content":text}),
            );
        } else if calls.is_empty() {
            return Ok(());
        }
        for call in &calls {
            hash_item(&mut self.transcript, call);
        }

        let bytes = native.iter().map(|item| item.to_string().len()).sum::<usize>();
        if bytes > MAX_BYTES {
            return Err(bad);
        }
        let transcript = self.transcript.finish();
        let mut entries = self.replay.0.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        entries.retain(|entry| {
            entry.scope != self.scope || entry.transcript.as_ref() != transcript.as_ref()
        });
        let mut total = entries.iter().map(|entry| entry.bytes).sum::<usize>() + bytes;
        while total > MAX_BYTES || entries.len() >= MAX_TURNS {
            total -= entries.pop_front().expect("replay bounds require an entry").bytes;
        }
        entries.push_back(RecordedTurn { scope: self.scope, transcript, output: native, bytes });
        Ok(())
    }
}

#[cfg(test)]
#[path = "auggie_subscription_tests.rs"]
mod tests;
