//! Resident Responses SSE differences. Framing and final result validation stay shared.
use super::messages_responses_result::replayable_reasoning_block;
use axum::{
    body::{Body, Bytes},
    http::StatusCode,
    response::Response,
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

const INVALID: StatusCode = StatusCode::BAD_GATEWAY;
const LIMIT: usize = 4 * 1024 * 1024;

fn event(value: Value) -> String {
    format!("event: {}\ndata: {value}\n\n", value["type"].as_str().unwrap_or("error"))
}

fn stream_failure(stage: &'static str, reason: &'static str) -> StatusCode {
    tracing::warn!(stage, reason, "Responses-to-Messages stream failed");
    INVALID
}

fn read_chunk(next: Option<Result<Bytes, axum::Error>>) -> Result<Bytes, StatusCode> {
    match next {
        Some(Ok(bytes)) => Ok(bytes),
        Some(Err(_)) => Err(stream_failure("upstream_stream", "read_error")),
        None => Err(stream_failure("upstream_stream", "eof_before_terminal")),
    }
}

fn event_kind(ty: &str) -> &'static str {
    // Classify only known protocol constants. Arbitrary upstream strings can echo payloads.
    match ty {
        "response.metadata" => "response.metadata",
        "codex.rate_limits" => "codex.rate_limits",
        "responsesapi.websocket_timing" => "responsesapi.websocket_timing",
        "response.queued" => "response.queued",
        "response.created" | "response.in_progress" => "response_start",
        "response.completed" | "response.incomplete" => "response_terminal",
        "response.output_item.added" => "output_item_added",
        "response.output_item.done" => "output_item_done",
        "response.function_call_arguments.delta" | "response.function_call_arguments.done" => {
            "function_call_arguments"
        }
        "response.output_text.delta" | "response.output_text.done" | "response.output_text.annotation.added" => {
            "output_text"
        }
        "response.content_part.added" | "response.content_part.done" => "content_part",
        "response.refusal.delta" | "response.refusal.done" => "refusal",
        "response.web_search_call.in_progress"
        | "response.web_search_call.searching"
        | "response.web_search_call.completed" => "web_search",
        ty if ty.starts_with("response.reasoning_summary_") => "reasoning_summary",
        _ => "other",
    }
}

struct Block {
    index: usize,
    kind: &'static str,
    text: String,
    closed: bool,
}

pub struct Decoder {
    model: String,
    terminal: bool,
    search: super::hosted_search::Search,
    hosted: BTreeMap<u64, Vec<Value>>,
    id: Option<String>,
    final_message: Option<Value>,
    pub done: bool,
    lines: super::sse_framing::Lines,
    data: String,
    size: usize,
    items: BTreeMap<u64, Value>,
    blocks: BTreeMap<(u64, u64), Block>,
}

impl Decoder {
    pub fn new(model: String) -> Self {
        Self {
            model,
            terminal: false,
            search: Default::default(),
            hosted: BTreeMap::new(),
            id: None,
            final_message: None,
            done: false,
            lines: Default::default(),
            data: String::new(),
            size: 0,
            items: BTreeMap::new(),
            blocks: BTreeMap::new(),
        }
    }

    fn start(&mut self, response: &Value) -> Result<String, StatusCode> {
        let id = response["id"].as_str().filter(|id| !id.is_empty()).ok_or(INVALID)?;
        if let Some(previous) = &self.id {
            return if previous == id { Ok(String::new()) } else { Err(INVALID) };
        }
        self.id = Some(id.into());
        Ok(event(json!({"type":"message_start","message":{"id":id,"type":"message",
            "role":"assistant","model":self.model,"content":[],"stop_reason":null,
            "stop_sequence":null,"usage":{"input_tokens":0,"output_tokens":0}}})))
    }

    fn block(
        &mut self,
        key: (u64, u64),
        kind: &'static str,
        out: &mut String,
    ) -> Result<(), StatusCode> {
        if let Some(block) = self.blocks.get(&key) {
            return if block.kind == kind { Ok(()) } else { Err(INVALID) };
        }
        if self.blocks.len() >= 1024 {
            return Err(INVALID);
        }
        let index = self.blocks.len();
        let content = match kind {
            "text" => json!({"type":"text","text":""}),
            "thinking" => json!({"type":"thinking","thinking":"","signature":""}),
            "tool_use" => {
                let item = self.items.get(&key.0).ok_or(INVALID)?;
                let id = item["call_id"].as_str().filter(|s| !s.is_empty()).ok_or(INVALID)?;
                let name = item["name"].as_str().filter(|s| !s.is_empty()).ok_or(INVALID)?;
                json!({"type":"tool_use","id":id,"name":name,"input":{}})
            }
            _ => return Err(INVALID),
        };
        out.push_str(&event(
            json!({"type":"content_block_start","index":index,"content_block":content}),
        ));
        self.blocks.insert(key, Block { index, kind, text: String::new(), closed: false });
        Ok(())
    }

    fn text(
        &mut self,
        key: (u64, u64),
        kind: &'static str,
        text: &str,
        snapshot: bool,
        out: &mut String,
    ) -> Result<(), StatusCode> {
        self.block(key, kind, out)?;
        let block = self.blocks.get_mut(&key).ok_or(INVALID)?;
        let suffix = if snapshot { text.strip_prefix(&block.text).ok_or(INVALID)? } else { text };
        if suffix.is_empty() {
            return Ok(());
        }
        if block.closed {
            return Err(INVALID);
        }
        if kind == "text" {
            block.text.push_str(suffix);
            return Ok(());
        }
        let delta = match kind {
            "thinking" => json!({"type":"thinking_delta","thinking":suffix}),
            "tool_use" => json!({"type":"input_json_delta","partial_json":suffix}),
            _ => return Err(INVALID),
        };
        block.text.push_str(suffix);
        out.push_str(&event(
            json!({"type":"content_block_delta","index":block.index,"delta":delta}),
        ));
        Ok(())
    }

    fn close(&mut self, key: (u64, u64), out: &mut String) -> Result<(), StatusCode> {
        let block = self.blocks.get_mut(&key).ok_or(INVALID)?;
        if block.kind == "text" {
            return Ok(());
        }
        if !block.closed {
            if block.kind == "tool_use" {
                let input: Value = serde_json::from_str(&block.text).map_err(|_| INVALID)?;
                if !input.is_object() {
                    return Err(INVALID);
                }
            }
            out.push_str(&event(json!({"type":"content_block_stop","index":block.index})));
            block.closed = true;
        }
        Ok(())
    }

    fn item(
        &mut self,
        index: u64,
        item: &Value,
        complete: bool,
        out: &mut String,
    ) -> Result<(), StatusCode> {
        if index > 1024 {
            return Err(INVALID);
        }
        if let Some(previous) = self.items.get(&index) {
            for field in ["id", "type", "call_id", "name"] {
                if previous.get(field).is_some_and(|v| !v.is_null() && item.get(field) != Some(v)) {
                    return Err(INVALID);
                }
            }
            if previous["type"] == "reasoning"
                && self.blocks.contains_key(&(index, 0))
                && replayable_reasoning_block(previous) != replayable_reasoning_block(item)
            {
                return Err(INVALID);
            }
        }
        self.items.insert(index, item.clone());
        match item["type"].as_str() {
            Some("web_search_call") => {
                if complete && self.terminal {
                    let ordinal = self
                        .items
                        .range(..=index)
                        .filter(|(_, item)| item["type"] == "web_search_call")
                        .count() as u64;
                    let blocks = self.search.blocks(item, ordinal)?;
                    if let Some(previous) = self.hosted.get(&index) {
                        if previous != &blocks {
                            return Err(INVALID);
                        }
                    } else {
                        for (part, content) in blocks.iter().enumerate() {
                            let key = (index, part as u64);
                            let block_index = self.blocks.len();
                            if block_index >= 1024 {
                                return Err(INVALID);
                            }
                            out.push_str(&event(json!({"type":"content_block_start","index":block_index,"content_block":content})));
                            out.push_str(&event(
                                json!({"type":"content_block_stop","index":block_index}),
                            ));
                            self.blocks.insert(
                                key,
                                Block {
                                    index: block_index,
                                    kind: "hosted",
                                    text: String::new(),
                                    closed: true,
                                },
                            );
                        }
                        self.hosted.insert(index, blocks);
                    }
                }
            }
            Some("function_call") => {
                if complete && item.get("status").is_some_and(|status| status != "completed") {
                    return Err(INVALID);
                }
                self.block((index, 0), "tool_use", out)?;
                if let Some(args) = item["arguments"].as_str() {
                    self.text((index, 0), "tool_use", args, true, out)?;
                } else if complete {
                    return Err(INVALID);
                }
            }
            Some("reasoning") => {
                let key = (index, 0);
                if complete
                    && !self.blocks.contains_key(&key)
                    && let Some(block) = replayable_reasoning_block(item)
                {
                    self.text(
                        key,
                        "thinking",
                        block["thinking"].as_str().ok_or(INVALID)?,
                        true,
                        out,
                    )?;
                    let block_index = self.blocks.get(&key).ok_or(INVALID)?.index;
                    out.push_str(&event(json!({"type":"content_block_delta","index":block_index,
                        "delta":{"type":"signature_delta","signature":block["signature"]}})));
                }
            }
            Some("message") => {
                if let Some(parts) = item["content"].as_array() {
                    if complete
                        && self
                            .blocks
                            .keys()
                            .any(|key| key.0 == index && key.1 >= parts.len() as u64)
                    {
                        return Err(INVALID);
                    }
                    for (part_index, part) in parts.iter().enumerate() {
                        let text = match part["type"].as_str() {
                            Some("output_text") => &part["text"],
                            Some("refusal") => &part["refusal"],
                            _ => return Err(INVALID),
                        };
                        self.text(
                            (index, part_index as u64),
                            "text",
                            text.as_str().ok_or(INVALID)?,
                            true,
                            out,
                        )?;
                        if complete {
                            let block =
                                self.blocks.get_mut(&(index, part_index as u64)).ok_or(INVALID)?;
                            if !block.closed {
                                let rendered =
                                    super::search_citations::output_text_with_url_citations(part)
                                        .unwrap_or_else(|| block.text.clone());
                                if !rendered.is_empty() {
                                    out.push_str(&event(
                                        json!({"type":"content_block_delta","index":block.index,
                                        "delta":{"type":"text_delta","text":rendered}}),
                                    ));
                                }
                                out.push_str(&event(
                                    json!({"type":"content_block_stop","index":block.index}),
                                ));
                                block.closed = true;
                            }
                        }
                    }
                } else if complete {
                    return Err(INVALID);
                }
            }
            _ => return Err(INVALID),
        }
        if complete {
            let keys: Vec<_> = self.blocks.keys().copied().filter(|key| key.0 == index).collect();
            for key in keys {
                self.close(key, out)?;
            }
        }
        Ok(())
    }

    pub fn frame(&mut self, data: &str) -> Result<String, StatusCode> {
        let value: Value = serde_json::from_str(data)
            .map_err(|_| stream_failure("upstream_stream", "invalid_event_json"))?;
        let ty = value["type"]
            .as_str()
            .ok_or_else(|| stream_failure("upstream_stream", "missing_event_type"))?;
        if self.done {
            return Err(INVALID);
        }
        match ty {
            "error" => return Err(stream_failure("upstream_stream", "error_event")),
            "response.failed" => return Err(stream_failure("upstream_stream", "response_failed")),
            "response.cancelled" => {
                return Err(stream_failure("upstream_stream", "response_cancelled"));
            }
            "response.metadata" if !value["error"].is_null() => {
                return Err(stream_failure("upstream_stream", "response_metadata_error"));
            }
            _ => {}
        }

        self.convert_frame(&value, ty).inspect_err(|_| {
            tracing::warn!(
                stage = "conversion",
                event_kind = event_kind(ty),
                has_output_index = value["output_index"].is_u64(),
                stream_started = self.id.is_some(),
                "Responses-to-Messages stream failed"
            );
        })
    }

    fn convert_frame(&mut self, value: &Value, ty: &str) -> Result<String, StatusCode> {
        let mut out = String::new();
        if matches!(ty, "response.created" | "response.in_progress") {
            return self.start(&value["response"]);
        }
        if matches!(ty, "response.completed" | "response.incomplete") {
            let response = &value["response"];
            out.push_str(&self.start(response)?);
            if response["status"] != ty.trim_start_matches("response.") {
                return Err(INVALID);
            }
            let output = response["output"].as_array().ok_or(INVALID)?;
            let final_message =
                super::messages_responses_result::with_search(response, &self.model, &self.search)?;
            if self.items.keys().any(|index| *index as usize >= output.len()) {
                return Err(INVALID);
            }
            self.terminal = true;
            for (index, item) in output.iter().enumerate() {
                let mut item = item.clone();
                if item["type"] == "web_search_call"
                    && let Some(result) = final_message["content"].as_array().and_then(|parts| {
                        parts.iter().find(|part| {
                            part["type"] == "web_search_tool_result"
                                && part["tool_use_id"] == item["id"]
                        })
                    })
                    && result["content"].is_array()
                {
                    if item.get("action").is_none() {
                        item["action"] = json!({});
                    }
                    item["action"]["sources"] = result["content"].clone();
                }
                self.item(index as u64, &item, true, &mut out)?;
            }
            out.push_str(&event(json!({"type":"message_delta","delta":{
                "stop_reason":final_message["stop_reason"],"stop_sequence":null},"usage":final_message["usage"]})));
            out.push_str(&event(json!({"type":"message_stop"})));
            self.final_message = Some(final_message);
            self.done = true;
            return Ok(out);
        }
        if self.id.is_none() {
            return Err(INVALID);
        }
        if matches!(ty, "response.queued") {
            return Ok(out);
        }
        if ty == "response.metadata" {
            if value.get("response_id").is_some_and(|id| id.as_str() != self.id.as_deref()) {
                return Err(INVALID);
            }
            // This event describes the response, so it has no Messages content block.
            return Ok(out);
        }
        let index = value["output_index"].as_u64().ok_or(INVALID)?;
        if matches!(ty, "response.output_item.added" | "response.output_item.done") {
            self.item(index, &value["item"], ty.ends_with(".done"), &mut out)?;
            return Ok(out);
        }
        let item = self.items.get(&index).ok_or(INVALID)?;
        if value.get("item_id").is_some_and(|id| item.get("id") != Some(id)) {
            return Err(INVALID);
        }
        if matches!(
            ty,
            "response.web_search_call.in_progress"
                | "response.web_search_call.searching"
                | "response.web_search_call.completed"
        ) {
            return if item["type"] == "web_search_call" { Ok(out) } else { Err(INVALID) };
        }
        if ty == "response.output_text.annotation.added" {
            if item["type"] != "message"
                || value["content_index"].as_u64().is_none()
                || !value["annotation"].is_object()
            {
                return Err(INVALID);
            }
            // The authoritative output item snapshot contains the final annotations.
            return Ok(out);
        }
        if ty.starts_with("response.reasoning_summary_") {
            // The complete item owns both the summary and its replay signature.
            return if item["type"] == "reasoning" { Ok(out) } else { Err(INVALID) };
        }
        let (kind, part, field, snapshot, close) = match ty {
            "response.output_text.delta" | "response.refusal.delta" => {
                ("text", "content_index", "delta", false, false)
            }
            "response.output_text.done" => ("text", "content_index", "text", true, true),
            "response.refusal.done" => ("text", "content_index", "refusal", true, true),
            "response.function_call_arguments.delta" => ("tool_use", "", "delta", false, false),
            "response.function_call_arguments.done" => ("tool_use", "", "arguments", true, true),
            "response.content_part.added" | "response.content_part.done" => {
                let part_index = value["content_index"].as_u64().ok_or(INVALID)?;
                let part = &value["part"];
                if item["type"] != "message" {
                    return Err(INVALID);
                }
                let text = match part["type"].as_str() {
                    Some("output_text") => &part["text"],
                    Some("refusal") => &part["refusal"],
                    _ => return Err(INVALID),
                };
                self.text(
                    (index, part_index),
                    "text",
                    text.as_str().ok_or(INVALID)?,
                    true,
                    &mut out,
                )?;
                if ty.ends_with(".done") {
                    self.close((index, part_index), &mut out)?;
                }
                return Ok(out);
            }
            _ => return Err(INVALID),
        };
        let expected = if kind == "text" { "message" } else { "function_call" };
        if item["type"] != expected {
            return Err(INVALID);
        }
        let part = if part.is_empty() { 0 } else { value[part].as_u64().ok_or(INVALID)? };
        self.text((index, part), kind, value[field].as_str().ok_or(INVALID)?, snapshot, &mut out)?;
        if close {
            self.close((index, part), &mut out)?;
        }
        Ok(out)
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<String, StatusCode> {
        let mut out = String::new();
        for fragment in bytes.split_inclusive(|b| *b == b'\n') {
            if self.done {
                break;
            }
            let limit_failure = || stream_failure("conversion", "stream_size_limit");
            self.size = self.size.checked_add(fragment.len()).ok_or_else(limit_failure)?;
            if self.size > LIMIT {
                return Err(limit_failure());
            }
            for line in self.lines.push(fragment, LIMIT).map_err(|error| match error {
                super::sse_framing::InvalidStream::LimitExceeded => limit_failure(),
                super::sse_framing::InvalidStream::Malformed => {
                    stream_failure("upstream_stream", "invalid_sse_framing")
                }
            })? {
                if line.is_empty() {
                    if !self.data.is_empty() {
                        let data = std::mem::take(&mut self.data);
                        out.push_str(&self.frame(data.trim_end_matches('\n'))?);
                    }
                } else if let Some(data) = line.strip_prefix("data:") {
                    self.data.push_str(data.strip_prefix(' ').unwrap_or(data));
                    self.data.push('\n');
                }
            }
        }
        Ok(out)
    }
}

pub async fn response_body(
    response: Response,
    model: String,
    cancel: CancellationToken,
) -> Result<Response, StatusCode> {
    with_search(response, model, cancel, Default::default()).await
}

pub async fn with_search(
    response: Response,
    model: String,
    cancel: CancellationToken,
    search: super::hosted_search::Search,
) -> Result<Response, StatusCode> {
    require_event_stream(&response)?;
    let mut decoder = Decoder::new(model);
    decoder.search = search;
    let stream = futures_util::stream::unfold(
        (response.into_body().into_data_stream(), decoder, cancel),
        |(mut stream, mut decoder, cancel)| async move {
            if decoder.done {
                return None;
            }
            loop {
                let next = tokio::select! { biased; () = cancel.cancelled() => return None, next = stream.next() => next };
                let result = read_chunk(next).and_then(|bytes| decoder.push(&bytes));
                match result {
                    Ok(out) if out.is_empty() => continue,
                    Ok(out) => {
                        return Some((
                            Ok::<_, std::io::Error>(Bytes::from(out)),
                            (stream, decoder, cancel),
                        ));
                    }
                    Err(_) => {
                        decoder.done = true;
                        let out = event(json!({"type":"error","error":{"type":"api_error",
                            "message":"Unsupported or invalid upstream Responses conversion"}}));
                        return Some((Ok(Bytes::from(out)), (stream, decoder, cancel)));
                    }
                }
            }
        },
    );
    Response::builder()
        .header("content-type", "text/event-stream")
        .body(Body::from_stream(stream))
        .map_err(|_| INVALID)
}

/// Collect a Responses stream for a Messages client that requested a JSON response.
pub async fn collect(
    response: Response,
    model: String,
    cancel: CancellationToken,
    search: super::hosted_search::Search,
) -> Result<Value, StatusCode> {
    require_event_stream(&response)?;
    let mut decoder = Decoder::new(model);
    decoder.search = search;
    let mut stream = response.into_body().into_data_stream();
    while !decoder.done {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
            next = stream.next() => next,
        };
        let bytes = read_chunk(next)?;
        decoder.push(&bytes)?;
    }
    decoder.final_message.ok_or(INVALID)
}

fn require_event_stream(response: &Response) -> Result<(), StatusCode> {
    response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream"))
        .then_some(())
        .ok_or_else(|| stream_failure("upstream_stream", "unexpected_content_type"))
}
