use super::{Case, IntoResponse, Json, Method, ModelProtocol, Response, Value, inspect, json};
use axum::http::request::Parts;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
pub(super) struct TitleRequests(AtomicUsize);

impl TitleRequests {
    pub(super) fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    pub(super) fn respond(&self, case: &Case, request: &Parts, body: &Value) -> Option<Response> {
        let messages = body["messages"].as_array()?;
        let [system, user] = messages.as_slice() else {
            return None;
        };
        let content = &system["content"];
        let prompt = content.as_str().or_else(|| content.pointer("/0/text")?.as_str())?;
        if case.upstream_protocol != ModelProtocol::Chat
            || request.method != Method::POST
            || system["role"] != "system"
            || user["role"] != "user"
            || !prompt.starts_with("You name coding-agent sessions so the user can find one")
            || !(body["tools"].is_null() || body["tools"].as_array().is_some_and(Vec::is_empty))
            || body["model"] != case.model.as_str()
        {
            return None;
        }
        let receipt = inspect(case, &request.uri, &request.headers, body, None);
        if !receipt.endpoint || !receipt.authenticated {
            return None;
        }
        self.0.fetch_add(1, Ordering::Relaxed);
        let marker = "Vibe fixture session";
        let usage = json!({"prompt_tokens":1,"completion_tokens":1,"total_tokens":2});
        if body["stream"] == true {
            let start = json!({"id":"vibe-title","object":"chat.completion.chunk","created":1,
                "model":case.model,"choices":[{"index":0,"delta":{"role":"assistant","content":marker},"finish_reason":null}]});
            let end = json!({"id":"vibe-title","object":"chat.completion.chunk","created":1,
                "model":case.model,"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":usage});
            let events = format!("data: {start}\n\ndata: {end}\n\ndata: [DONE]\n\n");
            Some(([("content-type", "text/event-stream")], events).into_response())
        } else {
            Some(Json(json!({"id":"vibe-title","object":"chat.completion","created":1,
                "model":case.model,"choices":[{"index":0,"message":{"role":"assistant","content":marker},"finish_reason":"stop"}],"usage":usage})).into_response())
        }
    }
}

#[cfg(test)]
#[path = "vibe_macos_tests.rs"]
mod tests;
