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
        self.respond_to_prefix(
            case,
            request,
            body,
            "You name coding-agent sessions so the user can find one",
            "Vibe fixture session",
        )
    }

    pub(super) fn respond_to_prefix(
        &self,
        case: &Case,
        request: &Parts,
        body: &Value,
        prefix: &str,
        marker: &str,
    ) -> Option<Response> {
        let responses = case.upstream_protocol == ModelProtocol::Responses;
        let (messages, system_role) = match case.upstream_protocol {
            ModelProtocol::Chat => (&body["messages"], "system"),
            ModelProtocol::Responses if body["stream"] == true => (&body["input"], "developer"),
            _ => return None,
        };
        let messages = messages.as_array()?;
        let [system, user] = messages.as_slice() else {
            return None;
        };
        let content = &system["content"];
        let prompt = content.as_str().or_else(|| content.pointer("/0/text")?.as_str())?;
        if request.method != Method::POST
            || system["role"] != system_role
            || user["role"] != "user"
            || !prompt.starts_with(prefix)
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
        if responses {
            return Some(responses_title(&case.model, marker));
        }
        let usage = json!({"prompt_tokens":1,"completion_tokens":1,"total_tokens":2});
        if body["stream"] == true {
            let start = json!({"id":"fixture-title","object":"chat.completion.chunk","created":1,
                "model":case.model,"choices":[{"index":0,"delta":{"role":"assistant","content":marker},"finish_reason":null}]});
            let end = json!({"id":"fixture-title","object":"chat.completion.chunk","created":1,
                "model":case.model,"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":usage});
            let events = format!("data: {start}\n\ndata: {end}\n\ndata: [DONE]\n\n");
            Some(([("content-type", "text/event-stream")], events).into_response())
        } else {
            Some(Json(json!({"id":"fixture-title","object":"chat.completion","created":1,
                "model":case.model,"choices":[{"index":0,"message":{"role":"assistant","content":marker},"finish_reason":"stop"}],"usage":usage})).into_response())
        }
    }
}

fn responses_title(model: &str, title: &str) -> Response {
    let id = format!("resp_fixture_title_{}", uuid::Uuid::new_v4().simple());
    let message = json!({"id":"msg_fixture_title","type":"message","role":"assistant",
        "status":"completed","content":[{"type":"output_text","text":title,"annotations":[]}]});
    let frames = [
        json!({"type":"response.created","response":{"id":id,"object":"response","model":model,
            "status":"in_progress","output":[]}}),
        json!({"type":"response.output_item.added","output_index":0,"item":{"id":message["id"],
            "type":"message","role":"assistant","status":"in_progress","content":[]}}),
        json!({"type":"response.output_text.delta","output_index":0,"content_index":0,
            "item_id":message["id"],"delta":title}),
        json!({"type":"response.output_item.done","output_index":0,"item":message}),
        json!({"type":"response.completed","response":{"id":id,"object":"response","model":model,
            "status":"completed","output":[message],"usage":{
                "input_tokens":1,"output_tokens":1,"total_tokens":2,
                "input_tokens_details":{"cached_tokens":0},
                "output_tokens_details":{"reasoning_tokens":0}}}}),
    ];
    let mut events = String::new();
    for (index, mut frame) in frames.into_iter().enumerate() {
        frame["sequence_number"] = index.into();
        events.push_str(&format!("event: {}\ndata: {frame}\n\n", frame["type"].as_str().unwrap()));
    }
    ([("content-type", "text/event-stream")], events).into_response()
}

#[cfg(test)]
#[path = "vibe_macos_tests.rs"]
mod tests;
