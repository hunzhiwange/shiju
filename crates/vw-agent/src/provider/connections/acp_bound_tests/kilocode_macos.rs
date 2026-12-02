use super::{Case, IntoResponse, Method, ModelProtocol, Response, Value, inspect, json};
use axum::http::request::Parts;
use std::sync::atomic::{AtomicUsize, Ordering};

const TITLE_PROMPT: &str = "You are a title generator.";

#[derive(Default)]
pub(super) struct TitleRequests(AtomicUsize);

impl TitleRequests {
    pub(super) fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    pub(super) fn respond(&self, case: &Case, request: &Parts, body: &Value) -> Option<Response> {
        let messages = body["messages"].as_array()?;
        let title_system = messages.iter().any(|message| {
            let content = &message["content"];
            message["role"] == "system"
                && content
                    .as_str()
                    .or_else(|| content.pointer("/0/text")?.as_str())
                    .is_some_and(|text| text.contains(TITLE_PROMPT))
        });
        if case.upstream_protocol != ModelProtocol::Chat
            || request.method != Method::POST
            || body["stream"] != true
            || !title_system
            || !messages.iter().any(|message| message["role"] == "user")
            || !(body["tools"].is_null() || body["tools"].as_array().is_some_and(Vec::is_empty))
        {
            return None;
        }
        let receipt = inspect(case, &request.uri, &request.headers, body, None);
        if !receipt.endpoint || !receipt.model || !receipt.authenticated {
            return None;
        }
        self.0.fetch_add(1, Ordering::Relaxed);
        let start = json!({
            "id":"kilocode-title","object":"chat.completion.chunk","created":1,"model":case.model,
            "choices":[{"index":0,"delta":{"role":"assistant","content":"Kilocode fixture session"},
                "finish_reason":null}]
        });
        let end = json!({
            "id":"kilocode-title","object":"chat.completion.chunk","created":1,"model":case.model,
            "choices":[{"index":0,"delta":{},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}
        });
        let events = format!("data: {start}\n\ndata: {end}\n\ndata: [DONE]\n\n");
        Some(([("content-type", "text/event-stream")], events).into_response())
    }
}

#[cfg(test)]
#[path = "kilocode_macos_tests.rs"]
mod tests;
