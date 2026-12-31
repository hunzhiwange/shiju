use super::messages::{finish, from_chat, object_keys};
use axum::{
    body::{Body, Bytes},
    http::StatusCode,
    response::Response,
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

const LIMIT: usize = 4 * 1024 * 1024;

fn event(value: Value) -> String {
    format!("event: {}\ndata: {value}\n\n", value["type"].as_str().unwrap_or("error"))
}
#[derive(Default)]
struct Decoder {
    observer: super::stream_observer::StreamObserver,
    pending: super::sse_framing::Lines,
    data: String,
    event: String,
    started: bool,
    done: bool,
    text_open: bool,
    id: String,
    tools: BTreeMap<u64, Value>,
    usage: Value,
    reason: Value,
    model: String,
    size: usize,
    native: bool,
    resident: bool,
    thinking: Option<String>,
    content: String,
    inline_think: crate::inline_think::InlineThinkSplitter,
    reasoning_open: bool,
    block_index: usize,
}
impl Decoder {
    fn flush_inline(&mut self) -> String {
        if !self.resident && self.inline_think.has_pending_content() {
            return String::new();
        }
        let reason = std::mem::replace(&mut self.reason, Value::Null);
        let chunk = json!({"id":self.id,"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]});
        let out = self.frame_value(chunk).unwrap_or_default();
        self.reason = reason;
        out
    }

    fn frame_done(&mut self) -> Result<String, StatusCode> {
        if self.done {
            return Err(StatusCode::BAD_GATEWAY);
        }
        if !self.started || self.reason.is_null() {
            return Err(StatusCode::BAD_GATEWAY);
        }
        let tail = self.flush_inline();
        let calls = self.tools.values().cloned().collect::<Vec<_>>();
        let body = json!({"id":self.id,"choices":[{"message":{"role":"assistant","content":null,"tool_calls":calls},"finish_reason":self.reason}],"usage":self.usage});
        let final_message = if self.resident {
            super::messages_chat_result::from_chat(&body, &self.model)?
        } else {
            from_chat(&body, &self.model)?
        };
        let mut out = tail;
        let mut index = self.block_index;
        if self.text_open || self.reasoning_open {
            out.push_str(&event(json!({"type":"content_block_stop","index":index})));
            index += 1;
        }
        for block in final_message["content"].as_array().ok_or(StatusCode::BAD_GATEWAY)? {
            out.push_str(&event(json!({"type":"content_block_start","index":index,"content_block":{"type":"tool_use","id":block["id"],"name":block["name"],"input":{}}})));
            out.push_str(&event(json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":block["input"].to_string()}})));
            out.push_str(&event(json!({"type":"content_block_stop","index":index})));
            index += 1;
        }
        out.push_str(&event(json!({"type":"message_delta","delta":{"stop_reason":final_message["stop_reason"],"stop_sequence":null},"usage":final_message["usage"]})));
        out.push_str(&event(json!({"type":"message_stop"})));
        self.done = true;
        Ok(out)
    }

    #[cfg(test)]
    fn frame(&mut self, data: &str) -> Result<String, StatusCode> {
        if self.done {
            return Err(StatusCode::BAD_GATEWAY);
        }
        if data == "[DONE]" {
            return self.frame_done();
        }
        let chunk: Value = serde_json::from_str(data).map_err(|_| StatusCode::BAD_GATEWAY)?;
        self.frame_value(chunk)
    }

    fn observe_and_frame(&mut self, data: &str, event_name: &str) -> Result<String, StatusCode> {
        if self.done {
            return Err(StatusCode::BAD_GATEWAY);
        }
        if data == "[DONE]" {
            self.observer.observe_done(Some(event_name)).map_err(|_| StatusCode::BAD_GATEWAY)?;
            return self.frame_done();
        }
        let chunk: Value = serde_json::from_str(data).map_err(|_| StatusCode::BAD_GATEWAY)?;
        self.observer
            .observe_parsed_event(Some(event_name), &chunk)
            .map_err(|_| StatusCode::BAD_GATEWAY)?;
        self.frame_value(chunk)
    }

    fn frame_value(&mut self, mut chunk: Value) -> Result<String, StatusCode> {
        if self.done {
            return Err(StatusCode::BAD_GATEWAY);
        }
        if chunk.get("error").is_some() {
            return Err(StatusCode::BAD_GATEWAY);
        }
        if self.native {
            let mut chunk = chunk;
            if chunk["type"] == "message_start" {
                chunk["message"]["model"] = self.model.clone().into();
                self.started = true;
            }
            if chunk["type"] == "message_stop" {
                self.done = true;
            }
            if chunk["type"] == "error" {
                return Err(StatusCode::BAD_GATEWAY);
            }
            return Ok(event(chunk));
        }
        if self.resident {
            super::inline_think::normalize(&mut self.inline_think, &mut chunk)?;
        }
        let choices = chunk["choices"].as_array().ok_or(StatusCode::BAD_GATEWAY)?;
        if choices.len() > 1 {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let mut out = String::new();
        if !self.started {
            self.id = chunk["id"].as_str().ok_or(StatusCode::BAD_GATEWAY)?.into();
            out.push_str(&event(json!({"type":"message_start","message":{"id":self.id,"type":"message","role":"assistant","model":self.model,"content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":0,"output_tokens":0}}})));
            self.started = true;
        }
        if !chunk["usage"].is_null() {
            self.usage = chunk["usage"].clone();
        }
        for choice in choices {
            if choice["index"] != 0 {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            let delta = &choice["delta"];
            if delta.as_object().is_none_or(|m| {
                m.keys().any(|k| {
                    !["role", "content", "tool_calls", "refusal", "reasoning_content"]
                        .contains(&k.as_str())
                })
            }) || !delta["refusal"].is_null()
            {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            if let Some(thought) = &mut self.thinking {
                if let Some(part) = delta.get("reasoning_content").filter(|v| !v.is_null()) {
                    thought.push_str(part.as_str().ok_or(StatusCode::BAD_GATEWAY)?);
                }
            } else if self.resident {
                if let Some(part) = delta.get("reasoning_content").filter(|v| !v.is_null()) {
                    let part = part.as_str().ok_or(StatusCode::BAD_GATEWAY)?;
                    if !part.is_empty() {
                        if self.text_open {
                            out.push_str(&event(
                                json!({"type":"content_block_stop","index":self.block_index}),
                            ));
                            self.text_open = false;
                            self.block_index += 1;
                        }
                        if !self.reasoning_open {
                            out.push_str(&event(json!({"type":"content_block_start","index":self.block_index,"content_block":{"type":"thinking","thinking":""}})));
                            self.reasoning_open = true;
                        }
                        out.push_str(&event(json!({"type":"content_block_delta","index":self.block_index,"delta":{"type":"thinking_delta","thinking":part}})));
                    }
                }
            } else {
                super::messages::validate_chat_reasoning(delta)?;
            }
            if let Some(text) = delta["content"].as_str() {
                if self.thinking.is_some() {
                    self.content.push_str(text);
                }
                if !text.is_empty() {
                    if self.reasoning_open {
                        out.push_str(&event(
                            json!({"type":"content_block_stop","index":self.block_index}),
                        ));
                        self.reasoning_open = false;
                        self.block_index += 1;
                    }
                    if !self.text_open {
                        out.push_str(&event(json!({"type":"content_block_start","index":self.block_index,"content_block":{"type":"text","text":""}})));
                        self.text_open = true;
                    }
                    out.push_str(&event(json!({"type":"content_block_delta","index":self.block_index,"delta":{"type":"text_delta","text":text}})));
                }
            } else if !delta["content"].is_null() {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            if let Some(calls) = delta.get("tool_calls").filter(|calls| !calls.is_null()) {
                for call in calls.as_array().ok_or(StatusCode::BAD_GATEWAY)? {
                    object_keys(call, &["index", "id", "type", "function"])?;
                    if let Some(function) = call.get("function") {
                        object_keys(function, &["name", "arguments"])?;
                    }
                    let index = call["index"].as_u64().ok_or(StatusCode::BAD_GATEWAY)?;
                    if index > 1024 {
                        return Err(StatusCode::BAD_GATEWAY);
                    }
                    let tool = self.tools.entry(index).or_insert_with(
                        || json!({"id":"","type":"function","function":{"name":"","arguments":""}}),
                    );
                    if call.get("type").is_some_and(|v| v != "function") {
                        return Err(StatusCode::UNPROCESSABLE_ENTITY);
                    }
                    for (source, target) in
                        [("id", "id"), ("name", "name"), ("arguments", "arguments")]
                    {
                        let value = if source == "id" {
                            call.get(source)
                        } else {
                            call["function"].get(source)
                        };
                        if let Some(value) = value {
                            let value = value.as_str().ok_or(StatusCode::BAD_GATEWAY)?;
                            let slot = if target == "id" {
                                &mut tool[target]
                            } else {
                                &mut tool["function"][target]
                            };
                            if let Value::String(existing) = slot {
                                existing.push_str(value);
                            } else {
                                *slot = Value::String(value.to_owned());
                            }
                        }
                    }
                }
            }
            if !choice["finish_reason"].is_null() {
                finish(&choice["finish_reason"])?;
                self.reason = choice["finish_reason"].clone();
            }
        }
        Ok(out)
    }
    fn push(&mut self, bytes: &[u8]) -> Result<String, StatusCode> {
        let resident = self.resident;
        let mut out = String::new();
        for fragment in bytes.split_inclusive(|byte| resident && *byte == b'\n') {
            if self.resident && self.done {
                break;
            }
            self.size = self
                .size
                .checked_add(fragment.len())
                .filter(|n| *n <= LIMIT)
                .ok_or(StatusCode::BAD_GATEWAY)?;
            for line in self.pending.push(fragment, LIMIT).map_err(|_| StatusCode::BAD_GATEWAY)? {
                if self.resident && self.done {
                    break;
                }
                if line.is_empty() {
                    if !self.data.is_empty() {
                        let data = std::mem::take(&mut self.data);
                        let event_name = std::mem::take(&mut self.event);
                        out.push_str(
                            &self.observe_and_frame(data.trim_end_matches('\n'), &event_name)?,
                        );
                    }
                    self.event.clear();
                } else {
                    if let Some(data) = super::stream_observer::sse_field(&line, "data") {
                        self.data.push_str(data);
                        self.data.push('\n');
                    }
                    if let Some(event_name) = super::stream_observer::sse_field(&line, "event") {
                        self.event.clear();
                        self.event.push_str(event_name);
                    }
                }
            }
        }
        if !(self.resident && self.done) {
            self.observer
                .check_trailing(
                    !self.pending.is_empty() || !self.data.is_empty() || !self.event.is_empty(),
                )
                .map_err(|_| StatusCode::BAD_GATEWAY)?;
        }
        Ok(out)
    }
}

pub async fn collect_thinking(
    response: reqwest::Response,
    model: &str,
    cancel: CancellationToken,
) -> Result<Value, StatusCode> {
    if !response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"))
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mut decoder =
        Decoder { model: model.into(), thinking: Some(String::new()), ..Default::default() };
    let mut stream = response.bytes_stream();
    while !decoder.done {
        let next = tokio::select! { biased; () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT), next = stream.next() => next };
        let bytes = next.ok_or(StatusCode::BAD_GATEWAY)?.map_err(|_| StatusCode::BAD_GATEWAY)?;
        decoder.push(&bytes)?;
    }
    if !decoder.pending.is_empty() || !decoder.data.is_empty() || !decoder.event.is_empty() {
        return Err(StatusCode::BAD_GATEWAY);
    }
    decoder.observer.finish().map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok(json!({"id":decoder.id,"choices":[{"message":{
        "role":"assistant","content":decoder.content,"reasoning_content":decoder.thinking,
        "tool_calls":decoder.tools.into_values().collect::<Vec<_>>()},
        "finish_reason":decoder.reason}],"usage":decoder.usage}))
}

pub async fn response(
    response: reqwest::Response,
    model: String,
    streaming: bool,
    native: bool,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    let headers = response.headers().clone();
    let mut adapted = Response::new(Body::from_stream(response.bytes_stream()));
    *adapted.headers_mut() = headers;
    response_body(adapted, model, streaming, native, cancel).await
}

pub async fn response_body(
    response: Response,
    model: String,
    streaming: bool,
    native: bool,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    response_body_policy(response, model, streaming, native, false, cancel).await
}

pub async fn resident_response_body(
    response: Response,
    model: String,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    response_body_policy(response, model, true, false, true, cancel).await
}

async fn response_body_policy(
    response: Response,
    model: String,
    streaming: bool,
    native: bool,
    resident: bool,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    if !streaming {
        let mut stream = response.into_body().into_data_stream();
        let mut bytes = Vec::new();
        loop {
            let next = tokio::select! { biased; () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT), next = stream.next() => next };
            let Some(chunk) = next else {
                break;
            };
            let chunk = chunk.map_err(|_| StatusCode::BAD_GATEWAY)?;
            if bytes.len() + chunk.len() > LIMIT {
                return Err(StatusCode::BAD_GATEWAY);
            }
            bytes.extend_from_slice(&chunk);
        }
        let body: Value = serde_json::from_slice(&bytes).map_err(|_| StatusCode::BAD_GATEWAY)?;
        let converted = if native {
            let mut body = body;
            if body["type"] != "message" {
                return Err(StatusCode::BAD_GATEWAY);
            }
            body["model"] = model.clone().into();
            body
        } else {
            from_chat(&body, &model)?
        };
        return Response::builder()
            .header("content-type", "application/json")
            .body(Body::from(converted.to_string()))
            .map_err(|_| StatusCode::BAD_GATEWAY);
    }
    if !response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"))
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let stream = futures_util::stream::unfold(
        (
            response.into_body().into_data_stream(),
            Decoder {
                model,
                native,
                resident,
                observer: super::stream_observer::StreamObserver::new(if native {
                    super::generation::GenerationProtocol::Messages
                } else {
                    super::generation::GenerationProtocol::Chat
                }),
                ..Default::default()
            },
            cancel,
        ),
        |(mut stream, mut decoder, cancel)| async move {
            if decoder.done {
                return None;
            }
            loop {
                let next = tokio::select! { biased; () = cancel.cancelled() => return None, next = stream.next() => next };
                let result = match next {
                    Some(Ok(bytes)) => decoder.push(&bytes),
                    _ => Err(StatusCode::BAD_GATEWAY),
                };
                match result {
                    Ok(out) if out.is_empty() => continue,
                    Ok(out) => {
                        return Some((
                            Ok::<_, std::io::Error>(Bytes::from(out)),
                            (stream, decoder, cancel),
                        ));
                    }
                    Err(_) => {
                        let tail = decoder.flush_inline();
                        decoder.done = true;
                        let out = tail
                            + &event(
                                json!({"type":"error","error":{"type":"api_error","message":"Unsupported or invalid upstream Messages conversion"}}),
                            );
                        return Some((Ok(Bytes::from(out)), (stream, decoder, cancel)));
                    }
                }
            }
        },
    );
    Response::builder()
        .header("content-type", "text/event-stream")
        .body(Body::from_stream(stream))
        .map_err(|_| StatusCode::BAD_GATEWAY)
}

#[cfg(test)]
#[path = "messages_stream_tests.rs"]
mod tests;
