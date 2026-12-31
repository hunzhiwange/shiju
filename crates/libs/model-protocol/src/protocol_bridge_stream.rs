use super::protocol_bridge::{responses_item, responses_text, responses_visible_items};
use super::responses_history::InlineChatHistory;
use axum::{
    body::Bytes,
    http::{StatusCode, header},
};
use futures_util::StreamExt;
use model_protocols::ModelProtocol as P;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tokio_util::sync::CancellationToken;
const LIMIT: usize = 4 * 1024 * 1024;
const BAD: StatusCode = StatusCode::BAD_GATEWAY;

struct ResponsesTool {
    id: String,
    call_id: String,
    name: String,
    arguments: String,
    arguments_done: bool,
    item_done: bool,
}

impl ResponsesTool {
    fn matches_item(&self, item: &Value) -> bool {
        item["id"].as_str() == Some(self.id.as_str())
            && item["call_id"].as_str() == Some(self.call_id.as_str())
            && item["name"].as_str() == Some(self.name.as_str())
    }

    fn confirm_arguments(&mut self, arguments: &Value) -> Result<(), StatusCode> {
        let arguments = arguments.as_str().ok_or(BAD)?;
        if self.arguments_done || !self.arguments.is_empty() {
            if self.arguments != arguments {
                return Err(BAD);
            }
        } else {
            self.arguments.push_str(arguments);
        }
        self.arguments_done = true;
        Ok(())
    }
}

type CommitReplay = Box<dyn FnOnce(&Value) -> Result<(), StatusCode> + Send>;

enum Replay {
    Responses(InlineChatHistory),
    Auggie(CommitReplay),
    Gemini(super::gemini_shadow::Context),
}

pub struct Decoder {
    target: P,
    id: String,
    created: i64,
    model: String,
    observer: super::stream_observer::StreamObserver,
    pending: super::sse_framing::Lines,
    data: String,
    event: String,
    size: usize,
    native: Value,
    tool_json: BTreeMap<u64, String>,
    responses_tools: BTreeMap<u64, ResponsesTool>,
    responses_id: Option<String>,
    reasoning_items: BTreeMap<u64, (String, Option<Value>)>,
    inline_chat_history: Option<InlineChatHistory>,
    commit_auggie: Option<CommitReplay>,
    gemini_shadow: Option<super::gemini_shadow::Context>,
    text: String,
    started: bool,
}
impl Decoder {
    pub fn new(target: P, model: String) -> Self {
        Self {
            target,
            id: format!("chatcmpl-{}", uuid::Uuid::new_v4().simple()),
            created: runtime_time::unix_seconds(),
            model,
            observer: super::stream_observer::StreamObserver::new(target),
            pending: super::sse_framing::Lines::default(),
            data: String::new(),
            event: String::new(),
            size: 0,
            native: Value::Null,
            tool_json: BTreeMap::new(),
            responses_tools: BTreeMap::new(),
            responses_id: None,
            reasoning_items: BTreeMap::new(),
            inline_chat_history: None,
            commit_auggie: None,
            gemini_shadow: None,
            text: String::new(),
            started: false,
        }
    }
    pub fn push(&mut self, bytes: &[u8]) -> Result<String, StatusCode> {
        self.size = self.size.checked_add(bytes.len()).filter(|n| *n <= LIMIT).ok_or(BAD)?;
        let mut out = String::new();
        for line in self.pending.push(bytes, LIMIT).map_err(|_| BAD)? {
            if line.is_empty() {
                if !self.data.is_empty() {
                    let data = std::mem::take(&mut self.data);
                    let event = std::mem::take(&mut self.event);
                    let payload = data.trim_end_matches('\n');
                    if payload == "[DONE]" {
                        self.observer.observe_done(Some(&event)).map_err(|_| BAD)?;
                        return Err(BAD);
                    }
                    let v: Value = serde_json::from_str(payload).map_err(|_| BAD)?;
                    self.observer.observe_parsed_event(Some(&event), &v).map_err(|_| BAD)?;
                    out.push_str(&self.frame(v)?);
                }
                self.event.clear();
            } else {
                if let Some(data) = super::stream_observer::sse_field(&line, "data") {
                    self.data.push_str(data);
                    self.data.push('\n');
                }
                if let Some(event) = super::stream_observer::sse_field(&line, "event") {
                    self.event.clear();
                    self.event.push_str(event);
                }
            }
        }
        self.observer
            .check_trailing(
                !self.pending.is_empty() || !self.data.is_empty() || !self.event.is_empty(),
            )
            .map_err(|_| BAD)?;
        Ok(out)
    }
    fn chunk(&mut self, delta: Value, reason: Value, usage: Value) -> String {
        let mut out = String::new();
        if !self.started {
            self.started = true;
            out.push_str(&format!("data: {}\n\n",json!({"id":self.id,"object":"chat.completion.chunk","created":self.created,"model":self.model,"choices":[{"index":0,"delta":{"role":"assistant"},"finish_reason":null}]})));
        }
        out.push_str(&format!("data: {}\n\n",json!({"id":self.id,"object":"chat.completion.chunk","created":self.created,"model":self.model,"choices":[{"index":0,"delta":delta,"finish_reason":reason}],"usage":usage})));
        out
    }

    fn replays_reasoning(&self) -> bool {
        self.inline_chat_history.is_some() || self.commit_auggie.is_some()
    }

    fn responses_output_item(&mut self, event: &Value, done: bool) -> Result<(), StatusCode> {
        let item = &event["item"];
        if self.replays_reasoning() && item["type"] == "reasoning" {
            let index = event["output_index"].as_u64().ok_or(BAD)?;
            let id =
                item["id"].as_str().filter(|id| !id.is_empty() && id.len() <= 1024).ok_or(BAD)?;
            if done {
                let (started_id, completed) = self.reasoning_items.get_mut(&index).ok_or(BAD)?;
                if started_id != id || completed.is_some() {
                    return Err(BAD);
                }
                Self::validate_reasoning(item)?;
                *completed = Some(item.clone());
            } else if self.reasoning_items.insert(index, (id.to_owned(), None)).is_some() {
                return Err(BAD);
            }
            return Ok(());
        }
        responses_item(item).map_err(|_| BAD)?;
        if item["type"] != "function_call" {
            return Ok(());
        }
        let index = event["output_index"].as_u64().ok_or(BAD)?;
        if done {
            let tool = self
                .responses_tools
                .get_mut(&index)
                .filter(|tool| !tool.item_done && tool.matches_item(item))
                .ok_or(BAD)?;
            if !item["status"].is_null() && item["status"] != "completed" {
                return Err(BAD);
            }
            tool.confirm_arguments(&item["arguments"])?;
            tool.item_done = true;
        } else {
            let field = |key: &str| {
                item[key].as_str().filter(|value| !value.is_empty()).map(str::to_owned).ok_or(BAD)
            };
            let tool = ResponsesTool {
                id: field("id")?,
                call_id: field("call_id")?,
                name: field("name")?,
                arguments: item["arguments"].as_str().ok_or(BAD)?.to_owned(),
                arguments_done: false,
                item_done: false,
            };
            if self.responses_tools.insert(index, tool).is_some() {
                return Err(BAD);
            }
        }
        Ok(())
    }

    fn validate_reasoning(item: &Value) -> Result<(), StatusCode> {
        if super::responses::is_inline_encrypted_reasoning(item) || responses_item(item).is_ok() {
            Ok(())
        } else {
            Err(BAD)
        }
    }

    fn visible_response(&self) -> Result<Value, StatusCode> {
        let mut response = self.native.clone();
        let output = response["output"].as_array_mut().ok_or(BAD)?;
        let mut reasoning_count = 0;
        for (index, item) in output.iter().enumerate() {
            if item["type"] == "reasoning" {
                Self::validate_reasoning(item)?;
                let (_, completed) = self.reasoning_items.get(&(index as u64)).ok_or(BAD)?;
                let completed = completed.as_ref().ok_or(BAD)?;
                if completed["id"] != item["id"]
                    || completed["encrypted_content"] != item["encrypted_content"]
                {
                    return Err(BAD);
                }
                reasoning_count += 1;
            }
        }
        if reasoning_count != self.reasoning_items.len() {
            return Err(BAD);
        }
        output.retain(|item| item["type"] != "reasoning");
        Ok(response)
    }

    fn responses_arguments(&mut self, event: &Value, done: bool) -> Result<(), StatusCode> {
        let index = event["output_index"].as_u64().ok_or(BAD)?;
        let tool = self
            .responses_tools
            .get_mut(&index)
            .filter(|tool| {
                !tool.arguments_done && event["item_id"].as_str() == Some(tool.id.as_str())
            })
            .ok_or(BAD)?;
        if done {
            if event.get("name").is_some_and(|name| name.as_str() != Some(tool.name.as_str())) {
                return Err(BAD);
            }
            tool.confirm_arguments(&event["arguments"])?;
        } else {
            tool.arguments.push_str(event["delta"].as_str().ok_or(BAD)?);
        }
        Ok(())
    }

    fn verify_responses_tools(&self) -> Result<(), StatusCode> {
        let mut item_ids = BTreeSet::new();
        for (index, item) in self.native["output"].as_array().ok_or(BAD)?.iter().enumerate() {
            if item["type"] == "function_call" {
                let tool = self.responses_tools.get(&(index as u64)).ok_or(BAD)?;
                if !tool.item_done
                    || !tool.matches_item(item)
                    || item["arguments"].as_str() != Some(tool.arguments.as_str())
                    || !item_ids.insert(tool.id.as_str())
                {
                    return Err(BAD);
                }
            }
        }
        if item_ids.len() != self.responses_tools.len() {
            return Err(BAD);
        }
        Ok(())
    }

    fn frame(&mut self, v: Value) -> Result<String, StatusCode> {
        let mut text = String::new();
        match self.target {
            P::Messages => match v["type"].as_str() {
                Some("message_start") => {
                    self.native = v["message"].clone();
                    self.native["content"] = json!([]);
                }
                Some("content_block_start") => {
                    let index = v["index"].as_u64().ok_or(BAD)?;
                    let block = &v["content_block"];
                    let parts = self.native["content"].as_array_mut().ok_or(BAD)?;
                    if index as usize != parts.len()
                        || !matches!(block["type"].as_str(), Some("text" | "tool_use"))
                    {
                        return Err(BAD);
                    }
                    if block["type"] == "text" {
                        text.push_str(block["text"].as_str().ok_or(BAD)?);
                    }
                    parts.push(block.clone());
                }
                Some("content_block_delta") => {
                    let index = v["index"].as_u64().ok_or(BAD)?;
                    let part = self.native["content"]
                        .as_array_mut()
                        .and_then(|a| a.get_mut(index as usize))
                        .ok_or(BAD)?;
                    match v["delta"]["type"].as_str() {
                        Some("text_delta") if part["type"] == "text" => {
                            let t = v["delta"]["text"].as_str().ok_or(BAD)?;
                            let Value::String(part_text) = &mut part["text"] else {
                                return Err(BAD);
                            };
                            text.push_str(t);
                            part_text.push_str(t);
                        }
                        Some("input_json_delta") if part["type"] == "tool_use" => self
                            .tool_json
                            .entry(index)
                            .or_default()
                            .push_str(v["delta"]["partial_json"].as_str().ok_or(BAD)?),
                        _ => return Err(BAD),
                    }
                }
                Some("content_block_stop") => {
                    let index = v["index"].as_u64().ok_or(BAD)?;
                    if let Some(args) = self.tool_json.remove(&index) {
                        self.native["content"][index as usize]["input"] =
                            serde_json::from_str::<Value>(&args).map_err(|_| BAD)?;
                    }
                }
                Some("message_delta") => {
                    self.native["stop_reason"] = v["delta"]["stop_reason"].clone();
                    for (key, n) in v["usage"].as_object().ok_or(BAD)? {
                        self.native["usage"][key] = n.clone();
                    }
                }
                Some("message_stop" | "ping") => {}
                _ => return Err(BAD),
            },
            P::Responses => match v["type"].as_str() {
                Some("response.output_text.delta") => {
                    text.push_str(v["delta"].as_str().ok_or(BAD)?)
                }
                Some("response.completed" | "response.incomplete") => {
                    if self.commit_auggie.is_some()
                        && (self.responses_id.is_none()
                            || v["response"]["id"].as_str() != self.responses_id.as_deref())
                    {
                        return Err(BAD);
                    }
                    self.native = v["response"].clone()
                }
                Some("response.output_item.added") => self.responses_output_item(&v, false)?,
                Some("response.output_item.done") => self.responses_output_item(&v, true)?,
                Some("response.function_call_arguments.delta") => {
                    self.responses_arguments(&v, false)?
                }
                Some("response.function_call_arguments.done") => {
                    self.responses_arguments(&v, true)?
                }
                Some("response.content_part.added" | "response.content_part.done") => {
                    responses_text(&v["part"]).map_err(|_| BAD)?;
                }
                Some("response.created") => {
                    self.responses_id = v["response"]["id"].as_str().map(str::to_owned);
                }
                Some("response.metadata") => {
                    if let Some(id) = v.get("response_id")
                        && id.as_str().is_none_or(|id| Some(id) != self.responses_id.as_deref())
                    {
                        return Err(BAD);
                    }
                }
                Some(
                    "response.reasoning_summary_part.added"
                    | "response.reasoning_summary_part.done"
                    | "response.reasoning_summary_text.delta"
                    | "response.reasoning_summary_text.done"
                    | "response.reasoning_text.delta"
                    | "response.reasoning_text.done",
                ) if self.replays_reasoning() => {
                    let index = v["output_index"].as_u64().ok_or(BAD)?;
                    let (id, completed) = self.reasoning_items.get(&index).ok_or(BAD)?;
                    if completed.is_some() || v["item_id"].as_str() != Some(id.as_str()) {
                        return Err(BAD);
                    }
                }
                Some("response.in_progress") => {}
                Some("response.output_text.done") => {}
                _ => return Err(BAD),
            },
            P::Gemini => {
                if self.native.is_null() {
                    self.native = json!({"candidates":[{"index":0,"content":{"role":"model","parts":[]}}],"modelVersion":v["modelVersion"]});
                }
                for field in ["responseId", "modelVersion"] {
                    if let Some(value) = v.get(field) {
                        self.native[field] = value.clone();
                    }
                }
                if let Some(usage) = v.get("usageMetadata") {
                    if self.gemini_shadow.is_some() {
                        self.native
                            .as_object_mut()
                            .ok_or(BAD)?
                            .entry("usageMetadata")
                            .or_insert_with(|| json!({}))
                            .as_object_mut()
                            .ok_or(BAD)?
                            .extend(usage.as_object().ok_or(BAD)?.clone());
                    } else {
                        self.native["usageMetadata"] = usage.clone();
                    }
                }
                if let Some(candidates) = v.get("candidates") {
                    let candidates = candidates.as_array().filter(|a| a.len() <= 1).ok_or(BAD)?;
                    for c in candidates {
                        if let Some(parts) = c["content"].get("parts") {
                            for part in parts.as_array().ok_or(BAD)? {
                                let thought = part
                                    .get("thought")
                                    .map(|value| value.as_bool().ok_or(BAD))
                                    .transpose()?
                                    .unwrap_or(false);
                                if self.gemini_shadow.is_none()
                                    && (thought
                                        || part
                                            .get("thoughtSignature")
                                            .is_some_and(|v| !v.is_null()))
                                {
                                    return Err(BAD);
                                }
                                if !thought && let Some(t) = part.get("text") {
                                    text.push_str(t.as_str().ok_or(BAD)?);
                                }
                                self.native["candidates"][0]["content"]["parts"]
                                    .as_array_mut()
                                    .ok_or(BAD)?
                                    .push(part.clone());
                            }
                        }
                        if let Some(reason) = c.get("finishReason") {
                            self.native["candidates"][0]["finishReason"] = reason.clone();
                        }
                    }
                }
            }
            P::Chat => return Err(BAD),
        }
        if text.is_empty() {
            return Ok(String::new());
        }
        self.text.push_str(&text);
        Ok(self.chunk(json!({"content":text}), Value::Null, Value::Null))
    }
    fn finish_chat(&mut self) -> Result<Value, StatusCode> {
        self.observer.finish().map_err(|_| BAD)?;
        if !self.pending.is_empty()
            || !self.data.is_empty()
            || !self.event.is_empty()
            || !self.tool_json.is_empty()
        {
            return Err(BAD);
        }
        if self.target == P::Responses {
            self.verify_responses_tools()?;
        }
        let visible;
        let native = if self.replays_reasoning() {
            visible = self.visible_response()?;
            &visible
        } else {
            &self.native
        };
        let chat = match &self.gemini_shadow {
            Some(shadow) => gemini_chat_result(native, &self.model, shadow)?,
            None => super::protocol_bridge::response(self.target, native)?,
        };
        let message = &chat["choices"][0]["message"];
        if message["content"].as_str() != Some(self.text.as_str()) {
            return Err(BAD);
        }
        if let Some(history) = self.inline_chat_history.take() {
            history.remember(&self.native, &responses_visible_items(message)?)?;
        }
        if let Some(commit) = self.commit_auggie.take()
            && self.native["status"] == "completed"
        {
            commit(&self.native["output"])?;
        }
        Ok(chat)
    }

    pub fn finish(&mut self) -> Result<String, StatusCode> {
        let chat = self.finish_chat()?;
        let message = &chat["choices"][0]["message"];
        let mut delta = json!({});
        if let Some(calls) = message.get("tool_calls") {
            let mut calls = calls.as_array().ok_or(BAD)?.clone();
            for (index, call) in calls.iter_mut().enumerate() {
                call["index"] = index.into();
            }
            delta["tool_calls"] = calls.into();
        }
        let mut out =
            self.chunk(delta, chat["choices"][0]["finish_reason"].clone(), chat["usage"].clone());
        out.push_str("data: [DONE]\n\n");
        Ok(out)
    }
}

pub async fn response(
    response: reqwest::Response,
    target: P,
    model: String,
    streaming: bool,
    cancel: CancellationToken,
) -> Result<reqwest::Response, StatusCode> {
    response_with_history(response, target, model, streaming, cancel, None).await
}

pub async fn response_with_history(
    response: reqwest::Response,
    target: P,
    model: String,
    streaming: bool,
    cancel: CancellationToken,
    history: Option<InlineChatHistory>,
) -> Result<reqwest::Response, StatusCode> {
    response_with_replay(response, target, model, streaming, cancel, history.map(Replay::Responses))
        .await
}

pub async fn gemini_chat_response(
    response: reqwest::Response,
    model: String,
    streaming: bool,
    cancel: CancellationToken,
    shadow: super::gemini_shadow::Context,
) -> Result<reqwest::Response, StatusCode> {
    response_with_replay(
        response,
        P::Gemini,
        model,
        streaming,
        cancel,
        Some(Replay::Gemini(shadow)),
    )
    .await
}

fn gemini_chat_result(
    native: &Value,
    model: &str,
    shadow: &super::gemini_shadow::Context,
) -> Result<Value, StatusCode> {
    let mut native = native.clone();
    if native.get("modelVersion").is_none_or(Value::is_null) {
        native.as_object_mut().ok_or(BAD)?.insert("modelVersion".into(), model.into());
    }
    if let Some(parts) =
        native.pointer_mut("/candidates/0/content/parts").and_then(Value::as_array_mut)
    {
        parts.retain(|part| part["thought"] != true || part.get("functionCall").is_some());
    }
    if let Some(usage) = native.get_mut("usageMetadata").and_then(Value::as_object_mut) {
        usage.entry("candidatesTokenCount").or_insert_with(|| 0.into());
    }
    shadow.capture(&mut native)?;
    super::protocol_bridge::response(P::Gemini, &native)
}

pub async fn auggie_subscription_response(
    response: reqwest::Response,
    model: String,
    cancel: CancellationToken,
    commit: impl FnOnce(&Value) -> Result<(), StatusCode> + Send + 'static,
) -> Result<reqwest::Response, StatusCode> {
    response_with_replay(
        response,
        P::Responses,
        model,
        true,
        cancel,
        Some(Replay::Auggie(Box::new(commit))),
    )
    .await
}

async fn response_with_replay(
    response: reqwest::Response,
    target: P,
    model: String,
    streaming: bool,
    cancel: CancellationToken,
    replay: Option<Replay>,
) -> Result<reqwest::Response, StatusCode> {
    if matches!(&replay, Some(Replay::Responses(_) | Replay::Auggie(_)))
        && (target != P::Responses || !streaming)
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    if !streaming {
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        loop {
            let next = tokio::select! {biased;()=cancel.cancelled()=>return Err(StatusCode::REQUEST_TIMEOUT),next=stream.next()=>next};
            let Some(chunk) = next else { break };
            let chunk = chunk.map_err(|_| BAD)?;
            if bytes.len() + chunk.len() > LIMIT {
                return Err(BAD);
            }
            bytes.extend_from_slice(&chunk);
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        let chat = match replay {
            Some(Replay::Gemini(shadow)) => gemini_chat_result(&value, &model, &shadow)?,
            _ => super::protocol_bridge::response(target, &value)?,
        };
        let result = axum::http::Response::builder()
            .header(header::CONTENT_TYPE, "application/json")
            .body(chat.to_string())
            .map_err(|_| BAD)?;
        return Ok(reqwest::Response::from(result));
    }
    require_event_stream(&response)?;
    let mut decoder = Decoder::new(target, model);
    match replay {
        Some(Replay::Responses(history)) => decoder.inline_chat_history = Some(history),
        Some(Replay::Auggie(commit)) => decoder.commit_auggie = Some(commit),
        Some(Replay::Gemini(shadow)) => decoder.gemini_shadow = Some(shadow),
        None => {}
    }
    let stream = futures_util::stream::unfold(
        (response.bytes_stream(), decoder, cancel, false),
        |(mut stream, mut decoder, cancel, done)| async move {
            if done {
                return None;
            }
            loop {
                let next = tokio::select! {biased;()=cancel.cancelled()=>return Some((Err(std::io::Error::other("relay cancelled")),(stream,decoder,cancel,true))),next=stream.next()=>next};
                let (out, done) = match next {
                    Some(Ok(bytes)) => match decoder.push(&bytes) {
                        Ok(out) if out.is_empty() => continue,
                        Ok(out) => (Ok(Bytes::from(out)), false),
                        Err(_) => (Err(std::io::Error::other("invalid native stream")), true),
                    },
                    Some(Err(_)) => (Err(std::io::Error::other("upstream stream failed")), true),
                    None => match decoder.finish() {
                        Ok(out) => (Ok(Bytes::from(out)), true),
                        Err(_) => (Err(std::io::Error::other("incomplete native stream")), true),
                    },
                };
                return Some((out, (stream, decoder, cancel, done)));
            }
        },
    );
    let result = axum::http::Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .body(reqwest::Body::wrap_stream(stream))
        .map_err(|_| BAD)?;
    Ok(reqwest::Response::from(result))
}
pub async fn responses_json_from_stream(
    response: reqwest::Response,
    model: String,
    cancel: CancellationToken,
    history: Option<InlineChatHistory>,
) -> Result<reqwest::Response, StatusCode> {
    require_event_stream(&response)?;
    let mut decoder = Decoder::new(P::Responses, model.clone());
    decoder.inline_chat_history = history;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
        chunk = stream.next() => chunk,
    } {
        decoder.push(&chunk.map_err(|_| BAD)?)?;
    }
    let mut chat = decoder.finish_chat()?;
    chat["model"] = model.into();
    let response = axum::http::Response::builder()
        .header(header::CONTENT_TYPE, "application/json")
        .body(chat.to_string())
        .map_err(|_| BAD)?;
    Ok(reqwest::Response::from(response))
}

fn require_event_stream(response: &reqwest::Response) -> Result<(), StatusCode> {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("text/event-stream"))
        .then_some(())
        .ok_or(BAD)
}

#[cfg(test)]
#[path = "protocol_bridge_stream_tests.rs"]
mod tests;
