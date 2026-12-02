use super::{
    Case, Gateway, IntoResponse, Json, Method, Response, StatusCode, Turn, Value, inspect, json,
};
use axum::http::request::Parts;
use std::{
    future::Future,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

const TOOL_PROMPT: &str = "Use the shell only to print the fixed fixture marker.";
const TOOL_COMMAND: &str = "printf '%s\\n' GOOSE_BOUND_TOOL_RESULT";

pub(super) async fn with_tool_approval(
    send: impl Future<Output = Result<reqwest::Response, &'static str>>,
    gateway: &Gateway,
    key: &str,
    session_id: &str,
    turn: &Turn,
) -> Result<reqwest::Response, &'static str> {
    if key != "goose" || turn.prompt != TOOL_PROMPT {
        return send.await;
    }

    let approve = async {
        let request_id = tokio::time::timeout(super::super::TIMEOUT, async {
            loop {
                let response = gateway
                    .send(Method::GET, "/permission")
                    .send()
                    .await
                    .map_err(|_| "Goose permission listing failed")?;
                if !response.status().is_success() {
                    return Err("Goose permission listing was rejected");
                }
                let pending = response
                    .json::<Vec<Value>>()
                    .await
                    .map_err(|_| "invalid Goose permission listing")?;
                if let Some(row) = pending.iter().find(|row| row["session_id"] == session_id) {
                    if row["metadata"]["requested_channel"] != "desktop-acp"
                        || row["metadata"]["arguments"] != json!({"command": TOOL_COMMAND})
                    {
                        return Err("unexpected Goose tool approval request");
                    }
                    return row["id"]
                        .as_str()
                        .filter(|id| {
                            !id.is_empty()
                                && id
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                        })
                        .map(str::to_owned)
                        .ok_or("missing or invalid Goose permission ID");
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .map_err(|_| "Goose did not request approval for the fixture command")??;
        let (status, approved) = gateway
            .request(
                Method::POST,
                &format!("/permission/{request_id}/reply"),
                json!({"reply":"once"}),
            )
            .await;
        if status != StatusCode::OK || approved != true {
            return Err("Goose one-time approval was rejected");
        }
        println!("acp-bound-result goose_tool_approved_once=true");
        Ok(())
    };
    let (response, ()) = tokio::try_join!(send, approve)?;
    Ok(response)
}

#[derive(Default)]
pub(super) struct AuxiliaryRequests(AtomicUsize);

impl AuxiliaryRequests {
    pub(super) fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    pub(super) fn respond(&self, case: &Case, request: &Parts, body: &Value) -> Option<Response> {
        let messages = body["messages"].as_array()?;
        let system = messages.first()?;
        let prompt = system["content"].as_str()?;
        if request.method != Method::POST
            || system["role"] != "system"
            || messages.iter().skip(1).any(|message| message["role"] != "user")
            || !(body["tools"].is_null() || body["tools"].as_array().is_some_and(Vec::is_empty))
            || !(prompt.starts_with("Generate a short title (four words or less)")
                || prompt.starts_with("Summarize this tool call in a short lowercase phrase"))
            || body["model"] != case.model.as_str()
        {
            return None;
        }
        let receipt = inspect(case, &request.uri, &request.headers, body, None);
        if !receipt.endpoint || !receipt.authenticated {
            return None;
        }
        self.0.fetch_add(1, Ordering::Relaxed);
        let marker = "printing fixture marker";
        if body["stream"] == true {
            let frames = [
                json!({"id":"goose-auxiliary","object":"chat.completion.chunk","created":1,
                    "model":case.model,"choices":[{"index":0,"delta":{"role":"assistant","content":marker},"finish_reason":null}]}),
                json!({"id":"goose-auxiliary","object":"chat.completion.chunk","created":1,
                    "model":case.model,"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],
                    "usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}),
            ];
            let events = format!("data: {}\n\ndata: {}\n\ndata: [DONE]\n\n", frames[0], frames[1]);
            Some(([("content-type", "text/event-stream")], events).into_response())
        } else {
            Some(Json(json!({"id":"goose-auxiliary","object":"chat.completion","created":1,
                "model":case.model,"choices":[{"index":0,"message":{"role":"assistant","content":marker},"finish_reason":"stop"}],
                "usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}})).into_response())
        }
    }
}

#[cfg(test)]
#[path = "goose_macos_tests.rs"]
mod tests;
