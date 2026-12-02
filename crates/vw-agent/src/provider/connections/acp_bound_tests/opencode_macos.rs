use std::sync::atomic::{AtomicUsize, Ordering};

use axum::{
    http::{Method, request::Parts},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

use super::{Case, inspect};

fn message_has(item: &Value, role: &str, text: &str) -> bool {
    item["role"] == role
        && (item["content"].as_str() == Some(text)
            || item["content"]
                .as_array()
                .is_some_and(|parts| parts.iter().any(|part| part["text"].as_str() == Some(text))))
}

#[derive(Default)]
pub(super) struct TitleRequests(AtomicUsize);

impl TitleRequests {
    pub(super) fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }

    pub(super) fn respond(&self, case: &Case, request: &Parts, body: &Value) -> Option<Response> {
        let receipt = inspect(case, &request.uri, &request.headers, body, None);
        let is_title = body["input"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|item| message_has(item, "user", "Generate a title for this conversation:\n"))
        });
        if request.method != Method::POST
            || !receipt.endpoint
            || !receipt.model
            || !receipt.authenticated
            || body["store"] != false
            || !is_title
        {
            return None;
        }
        let index = self.0.fetch_add(1, Ordering::SeqCst);
        let id = format!("resp_opencode_title_{index}");
        let item_id = format!("msg_opencode_title_{index}");
        let marker = "OpenCode bound fixture";
        let part = json!({"type":"output_text","text":marker,"annotations":[]});
        let response = json!({
            "id":id,"object":"response","created_at":1,"status":"in_progress",
            "model":case.model,"output":[]
        });
        let message = json!({
            "id":item_id,"type":"message","role":"assistant","status":"completed",
            "content":[part]
        });
        let mut completed = response.clone();
        completed["status"] = "completed".into();
        completed["output"] = json!([message]);
        completed["usage"] = json!({
            "input_tokens":5,"input_tokens_details":{"cached_tokens":0},"output_tokens":2,
            "output_tokens_details":{"reasoning_tokens":0},"total_tokens":7
        });
        let frames = [
            json!({"type":"response.created","response":response}),
            json!({"type":"response.output_item.added","output_index":0,"item":{
                "id":item_id,"type":"message","role":"assistant","status":"in_progress","content":[]
            }}),
            json!({"type":"response.content_part.added","item_id":item_id,"output_index":0,
                "content_index":0,"part":{"type":"output_text","text":"","annotations":[]}}),
            json!({"type":"response.output_text.delta","item_id":item_id,"output_index":0,
                "content_index":0,"delta":marker}),
            json!({"type":"response.output_text.done","item_id":item_id,"output_index":0,
                "content_index":0,"text":marker}),
            json!({"type":"response.content_part.done","item_id":item_id,"output_index":0,
                "content_index":0,"part":part}),
            json!({"type":"response.output_item.done","output_index":0,"item":message}),
            json!({"type":"response.completed","response":completed}),
        ];
        let mut sse = String::new();
        for (sequence, mut frame) in frames.into_iter().enumerate() {
            frame["sequence_number"] = json!(sequence);
            let event = frame["type"].as_str().unwrap();
            sse.push_str(&format!("event: {event}\ndata: {frame}\n\n"));
        }
        Some(([("content-type", "text/event-stream")], sse).into_response())
    }
}

#[cfg(test)]
#[path = "opencode_macos_tests.rs"]
mod tests;
