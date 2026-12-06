//! Test-only production Gateway, ACP and provider relay acceptance.
use super::{Gateway, UpstreamStreamGuard};
use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use model_protocols::ModelProtocol;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, mpsc};
use tokio_util::task::AbortOnDropHandle;
use vw_api_transport::TenantScope;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "acp_bound_tests/goose_macos.rs"]
mod goose_macos;

#[path = "acp_bound_tests/gemini_macos.rs"]
mod gemini_macos;

#[path = "acp_bound_tests/responses_tool_result.rs"]
mod responses_tool_result;

#[path = "acp_bound_tests/cross_backend.rs"]
mod cross_backend;
pub use cross_backend::run as cross_backend_regression;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "acp_bound_tests/stakpak_macos.rs"]
mod stakpak_macos;

#[path = "acp_bound_tests/opencode_macos.rs"]
mod opencode_macos;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "acp_bound_tests/kilocode_macos.rs"]
mod kilocode_macos;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "acp_bound_tests/vibe_macos.rs"]
mod vibe_macos;

const PROVIDER: &str = "fixture-acp-provider";
const KEY: &str = "fixture-bound-provider-key";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    connection: Connection,
    model: String,
    model_output_limit: Option<u64>,
    model_tool_call: Option<bool>,
    #[serde(default)]
    model_temperature: bool,
    #[serde(default)]
    model_reasoning: bool,
    client_protocol: ModelProtocol,
    upstream_protocol: ModelProtocol,
    expected: Expected,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Connection {
    ApiKey,
    #[serde(rename = "chat_gpt")]
    ChatGpt,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
enum Expected {
    Selected,
    Reply { turns: Vec<Turn>, revoked_error: String },
    Reject { phase: Phase, error: String },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Connection,
    Selection,
    Chat,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    prompt: String,
    requests: Vec<Request>,
    reply: String,
    #[serde(default)]
    cancel: bool,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[serde(default)]
    fields: std::collections::BTreeMap<String, Value>,
    chat_tool_result: Option<ChatToolResult>,
    gemini_tool_exchange: Option<gemini_macos::ToolExchange>,
    responses_tool_result: Option<responses_tool_result::ToolResult>,
    frames: Vec<Value>,
}

impl Request {
    fn streaming(&self) -> bool {
        self.fields.get("/stream") != Some(&Value::Bool(false))
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatToolResult {
    // Some native adapters assign their own IDs when replaying the model's tool call.
    call_id: Option<String>,
    name: String,
    contains: String,
    #[serde(default)]
    text_parts: bool,
}

impl ChatToolResult {
    fn contains_marker(&self, content: &Value) -> bool {
        if !self.text_parts {
            return content.as_str().is_some_and(|text| text.contains(self.contains.as_str()));
        }
        let Some(parts) = content.as_array() else {
            return false;
        };
        let mut found = false;
        for part in parts {
            let Some(text) = part["text"].as_str().filter(|_| part["type"] == "text") else {
                return false;
            };
            found |= text.contains(self.contains.as_str());
        }
        found
    }

    fn matches(&self, body: &Value) -> bool {
        let Some(messages) = body["messages"].as_array() else {
            return false;
        };
        messages.iter().enumerate().any(|(index, result)| {
            let Some(id) = result["tool_call_id"].as_str() else {
                return false;
            };
            result["role"] == "tool"
                && !id.trim().is_empty()
                && self.call_id.as_deref().is_none_or(|expected| id == expected)
                && self.contains_marker(&result["content"])
                && messages[..index].iter().any(|message| {
                    message["role"] == "assistant"
                        && message["tool_calls"].as_array().is_some_and(|calls| {
                            calls.iter().any(|call| {
                                call["id"] == id && call["function"]["name"] == self.name
                            })
                        })
                })
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Receipt {
    endpoint: bool,
    model: bool,
    authenticated: bool,
    fields: bool,
}

const VALID: Receipt = Receipt { endpoint: true, model: true, authenticated: true, fields: true };

impl Case {
    fn provider(&self) -> &'static str {
        match self.connection {
            Connection::ApiKey => PROVIDER,
            Connection::ChatGpt => "openai",
        }
    }

    fn adapter(&self) -> &'static str {
        match self.upstream_protocol {
            ModelProtocol::Chat => "openai-compatible",
            ModelProtocol::Responses => "openai-responses",
            ModelProtocol::Messages => "anthropic",
            ModelProtocol::Gemini => "google",
        }
    }

    fn path(&self) -> String {
        match self.upstream_protocol {
            ModelProtocol::Chat => "/v1/chat/completions".into(),
            ModelProtocol::Responses => "/v1/responses".into(),
            ModelProtocol::Messages => "/v1/messages".into(),
            ModelProtocol::Gemini => format!("/v1beta/models/{}:streamGenerateContent", self.model),
        }
    }
}

pub fn validate_cases(cases: &[Case]) -> Result<(), &'static str> {
    if cases.is_empty() {
        return Err("at least one connection scenario is required");
    }
    for case in cases {
        if case.model.is_empty()
            || !case.model.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        {
            return Err("invalid fixture model ID");
        }
        if case.connection == Connection::ChatGpt
            && case.upstream_protocol != ModelProtocol::Responses
        {
            return Err("ChatGPT account fixture uses the Responses upstream protocol");
        }
        match &case.expected {
            Expected::Reply { turns, revoked_error } => {
                if turns.len() < 2
                    || turns.iter().filter(|turn| !turn.cancel).count() < 2
                    || revoked_error.trim().is_empty()
                {
                    return Err(
                        "a positive scenario requires two completed turns and a revocation assertion",
                    );
                }
                for turn in turns {
                    if turn.prompt.trim().is_empty()
                        || (!turn.cancel && turn.reply.is_empty())
                        || turn.requests.is_empty()
                        || (turn.cancel && turn.requests.len() != 1)
                    {
                        return Err("each turn requires a prompt, expected requests and reply");
                    }
                    for request in &turn.requests {
                        if request.frames.is_empty()
                            || (!request.streaming()
                                && (case.upstream_protocol != ModelProtocol::Chat
                                    || request.frames.len() != 1
                                    || !request.frames[0].is_object()))
                            || request.fields.keys().any(|pointer| !pointer.starts_with('/'))
                            || request.gemini_tool_exchange.as_ref().is_some_and(|exchange| {
                                case.upstream_protocol != ModelProtocol::Gemini
                                    || !exchange.is_valid()
                            })
                            || request.responses_tool_result.as_ref().is_some_and(|tool| {
                                case.upstream_protocol != ModelProtocol::Responses
                                    || !tool.is_valid()
                            })
                            || request.chat_tool_result.as_ref().is_some_and(|tool| {
                                case.upstream_protocol != ModelProtocol::Chat
                                    || tool.call_id.as_ref().is_some_and(|id| id.trim().is_empty())
                                    || tool.name.trim().is_empty()
                                    || tool.contains.trim().is_empty()
                            })
                            || request
                                .frames
                                .iter()
                                .any(|frame| !frame.is_object() && frame.as_str() != Some("[DONE]"))
                        {
                            return Err("invalid upstream request assertions or response frames");
                        }
                    }
                }
            }
            Expected::Reject { error, .. } if error.trim().is_empty() => {
                return Err("a rejection requires the expected error");
            }
            Expected::Selected | Expected::Reject { .. } => {}
        }
    }
    Ok(())
}

pub fn validate_prelaunch_rejections(cases: &[Case]) -> Result<(), &'static str> {
    validate_cases(cases)?;
    if cases
        .iter()
        .all(|case| matches!(&case.expected, Expected::Reject {
            phase: Phase::Connection | Phase::Selection,
            ..
        }))
    {
        Ok(())
    } else {
        Err("a card without an ACP artifact can only assert prelaunch rejection")
    }
}

struct Capture {
    case: Case,
    expected: Vec<(Request, bool)>,
    seen: Mutex<Vec<Receipt>>,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    goose_auxiliary: Option<goose_macos::AuxiliaryRequests>,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    kilocode_title: Option<kilocode_macos::TitleRequests>,
    opencode_title: Option<opencode_macos::TitleRequests>,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    vibe_title: Option<vibe_macos::TitleRequests>,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    codebuddy_title: Option<vibe_macos::TitleRequests>,
    changed: Notify,
    closed: mpsc::UnboundedSender<()>,
}

fn inspect(
    case: &Case,
    uri: &axum::http::Uri,
    headers: &HeaderMap,
    body: &Value,
    expected: Option<&Request>,
) -> Receipt {
    let endpoint = uri.path() == case.path();
    let (auth_header, key) = match (case.connection, case.upstream_protocol) {
        (Connection::ChatGpt, _) => ("authorization", "Bearer fixture-rotated".to_owned()),
        (_, ModelProtocol::Messages) => ("x-api-key", KEY.into()),
        (_, ModelProtocol::Gemini) => ("x-goog-api-key", KEY.into()),
        _ => ("authorization", format!("Bearer {KEY}")),
    };
    let authenticated = headers.get(auth_header).and_then(|value| value.to_str().ok())
        == Some(key.as_str())
        && ["authorization", "x-api-key", "api-key", "x-goog-api-key"]
            .iter()
            .all(|name| *name == auth_header || !headers.contains_key(*name));
    let model = if case.upstream_protocol == ModelProtocol::Gemini {
        endpoint
            && uri.query().is_some_and(|query| {
                url::form_urlencoded::parse(query.as_bytes())
                    .any(|(name, value)| name == "alt" && value == "sse")
            })
    } else {
        body["model"].as_str() == Some(case.model.as_str())
            && body["stream"] == expected.is_none_or(Request::streaming)
    };
    let fields = expected.is_some_and(|request| {
        request.fields.iter().all(|(pointer, value)| body.pointer(pointer) == Some(value))
            && request.chat_tool_result.as_ref().is_none_or(|tool| tool.matches(body))
            && request.gemini_tool_exchange.as_ref().is_none_or(|exchange| exchange.matches(body))
            && request.responses_tool_result.as_ref().is_none_or(|tool| tool.matches(body))
    });
    Receipt { endpoint, model, authenticated, fields }
}

fn assert_receipts(seen: &[Receipt], count: usize) -> Result<(), &'static str> {
    if seen.len() != count {
        return Err(if seen.len() < count {
            "missing upstream model request"
        } else {
            "unexpected upstream model request"
        });
    }
    if seen.iter().any(|record| !record.endpoint || !record.model) {
        return Err("upstream protocol endpoint or model mismatch");
    }
    if seen.iter().any(|record| !record.authenticated) {
        return Err("upstream selected connection authentication mismatch");
    }
    if seen.iter().any(|record| !record.fields) {
        return Err("upstream request did not match expected protocol fields");
    }
    Ok(())
}

async fn inference(
    State(capture): State<Arc<Capture>>,
    request: axum::extract::Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let json = axum::body::to_bytes(body, 4 * 1024 * 1024)
        .await
        .ok()
        .and_then(|body| serde_json::from_slice::<Value>(&body).ok());
    if let (Some(title), Some(body)) = (&capture.opencode_title, &json)
        && let Some(response) = title.respond(&capture.case, &parts, body)
    {
        return response;
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if let (Some(auxiliary), Some(body)) = (&capture.goose_auxiliary, &json)
        && let Some(response) = auxiliary.respond(&capture.case, &parts, body)
    {
        return response;
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if let (Some(title), Some(body)) = (&capture.kilocode_title, &json)
        && let Some(response) = title.respond(&capture.case, &parts, body)
    {
        return response;
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if let (Some(title), Some(body)) = (&capture.vibe_title, &json)
        && let Some(response) = title.respond(&capture.case, &parts, body)
    {
        return response;
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if let (Some(title), Some(body)) = (&capture.codebuddy_title, &json)
        && let Some(response) = title.respond_to_prefix(
            &capture.case, &parts, body,
            "Generate a concise, sentence-case title", "CodeBuddy fixture session",
        )
    {
        return response;
    }
    let request = {
        let mut seen = capture.seen.lock().unwrap();
        let expected = capture.expected.get(seen.len());
        let mut record = json.as_ref().map_or(
            Receipt { endpoint: false, model: false, authenticated: false, fields: false },
            |body| {
                inspect(
                    &capture.case,
                    &parts.uri,
                    &parts.headers,
                    body,
                    expected.map(|(request, _)| request),
                )
            },
        );
        record.endpoint &= parts.method == Method::POST;
        seen.push(record);
        capture.changed.notify_one();
        if record != VALID {
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            if capture.codebuddy_title.is_some() {
                let request = json.as_ref().unwrap_or(&Value::Null);
                let history = request["input"].as_array().or_else(|| request["messages"].as_array());
                let encrypted = history.is_some_and(|items| items.iter().any(|item| item.get("encrypted_content").is_some()));
                println!(
                    "acp-bound-stage CodeBuddy request {} endpoint={} model={} authenticated={} fields={} tools={} encrypted_history={encrypted}",
                    seen.len(), record.endpoint, record.model, record.authenticated, record.fields,
                    request["tools"].as_array().map_or(0, Vec::len),
                );
            }
            return StatusCode::BAD_REQUEST.into_response();
        }
        expected.unwrap()
    };
    let (request, cancel) = request;
    if !request.streaming() {
        if *cancel {
            let guard = UpstreamStreamGuard(capture.closed.clone());
            let body = Body::from_stream(futures_util::stream::poll_fn(move |_| {
                let _until_response_closes = &guard;
                std::task::Poll::<Option<Result<axum::body::Bytes, std::convert::Infallible>>>::Pending
            }));
            return ([("content-type", "application/json")], body).into_response();
        }
        return Json(request.frames[0].clone()).into_response();
    }
    let mut sse = String::new();
    for frame in &request.frames {
        if matches!(
            capture.case.upstream_protocol,
            ModelProtocol::Responses | ModelProtocol::Messages
        ) && let Some(kind) = frame["type"].as_str()
        {
            sse.push_str(&format!("event: {kind}\n"));
        }
        let data = frame.as_str().map(str::to_owned).unwrap_or_else(|| frame.to_string());
        sse.push_str(&format!("data: {data}\n\n"));
    }
    let headers = [("content-type", "text/event-stream")];
    if *cancel {
        use futures_util::StreamExt;
        let guard = UpstreamStreamGuard(capture.closed.clone());
        let pending = futures_util::stream::poll_fn(move |_| {
            let _until_stream_closes = &guard;
            std::task::Poll::Pending
        });
        let body = Body::from_stream(
            futures_util::stream::once(async move { Ok::<_, std::convert::Infallible>(sse) })
                .chain(pending),
        );
        return (headers, body).into_response();
    }
    (headers, sse).into_response()
}

fn refusal_status(status: StatusCode) -> bool {
    status.is_client_error() || status == StatusCode::NOT_IMPLEMENTED
}

fn gateway_error(body: &Value, expected: &str) -> bool {
    body.get("error").is_some_and(|error| {
        error
            .as_str()
            .map_or_else(|| error.to_string().contains(expected), |error| error.contains(expected))
    })
}

async fn chat_result(
    response: reqwest::Response,
    expected_error: Option<&str>,
    reply: &str,
    cancelled: bool,
) -> Result<(), &'static str> {
    let status = response.status();
    let body = response.text().await.map_err(|_| "ACP chat stream did not finish")?;
    if !status.is_success() {
        return if refusal_status(status)
            && expected_error.is_some_and(|error| {
                serde_json::from_str::<Value>(&body).is_ok_and(|body| gateway_error(&body, error))
            }) {
            Ok(())
        } else {
            Err("connection admission returned an unexpected HTTP status or error")
        };
    }
    let events = body
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|line| serde_json::from_str::<Value>(line.trim()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "malformed gateway chat event")?;
    if let Some(error) = expected_error {
        let error_matched =
            events.iter().any(|event| event["type"] == "chat.error" && gateway_error(event, error));
        let replied = events.iter().any(|event| {
            event["type"] == "chat.delta"
                && event["delta"].as_str().is_some_and(|delta| !delta.is_empty())
        });
        return (error_matched && !replied)
            .then_some(())
            .ok_or("ACP process or connection refusal did not match");
    }
    let text: String = events
        .iter()
        .filter(|event| event["type"] == "chat.delta")
        .filter_map(|event| event["delta"].as_str())
        .collect();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| matches!(event["type"].as_str(), Some("chat.done" | "chat.error")))
        .collect();
    let completed = match terminals.as_slice() {
        [event] if event["type"] == "chat.done" => {
            (event["finish_reason"] == "cancelled") == cancelled
        }
        // Gateway prompt termination reports a user cancellation as a terminal error.
        [event] if cancelled => event["error"] == "cancelled",
        _ => false,
    };
    if !completed || (!cancelled && !text.contains(reply)) {
        return Err("ACP process did not return the expected reply and completion state");
    }
    Ok(())
}

fn chat(
    gateway: &Gateway,
    key: &str,
    session: &str,
    model: &str,
    prompt: &str,
    request_id: &str,
) -> reqwest::RequestBuilder {
    gateway.send(Method::POST, "/chat/stream").header("x-vw-stream-request-id", request_id).json(
        &json!({
            "session_id":session, "agent":format!("acp-{key}"), "model":model,
            "acp_model_source":"session_model", "messages":[{"role":"user","content":prompt}]
        }),
    )
}

async fn session(gateway: &Gateway) -> Result<String, &'static str> {
    let (status, body) = gateway.request(Method::POST, "/session", json!({})).await;
    if !status.is_success() {
        return Err("gateway could not create a fixture session");
    }
    body["id"].as_str().map(str::to_owned).ok_or("gateway omitted the session ID")
}

async fn bound_protocol(case: &Case, key: &str, id: &str) -> Result<(), &'static str> {
    let provider = case.provider();
    let model = case.model.clone();
    let id = id.to_owned();
    let directory = std::env::current_dir().unwrap();
    let bound = crate::session::ui_store::with_tenant_scope(
        TenantScope::default(),
        agent_project::instance::provide(directory, None, move || {
            Box::pin(async move {
                crate::provider::provider::get_model_for_connection(provider, &model, &id).await
            })
        }),
    )
    .await
    .map_err(|_| "fixture project context unavailable")?
    .map_err(|_| "selected provider model lacks the connection binding")?;
    let protocol = llm_runtime::prompt::validate_acp_model_connection(&bound, Some(key))
        .map_err(|_| "reviewed native protocol not admitted for the bound connection")?;
    if protocol != Some(case.client_protocol) {
        return Err("fixture client protocol disagrees with the enforced relay protocol");
    }
    Ok(())
}

pub async fn run(case: &Case, key: &str) -> Result<(), &'static str> {
    println!("acp-bound-stage connection");
    let (closed, mut close_events) = mpsc::unbounded_channel();
    let expected = match &case.expected {
        Expected::Reply { turns, .. } => turns
            .iter()
            .flat_map(|turn| turn.requests.iter().cloned().map(|request| (request, turn.cancel)))
            .collect(),
        Expected::Selected | Expected::Reject { .. } => Vec::new(),
    };
    let capture = Arc::new(Capture {
        opencode_title: (key == "opencode"
            && case.upstream_protocol == ModelProtocol::Responses
            && matches!(&case.expected, Expected::Reply { .. }))
        .then(opencode_macos::TitleRequests::default),
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        goose_auxiliary: (key == "goose" && matches!(&case.expected, Expected::Reply { .. }))
            .then(goose_macos::AuxiliaryRequests::default),
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        kilocode_title: (key == "kilocode" && matches!(&case.expected, Expected::Reply { .. }))
            .then(kilocode_macos::TitleRequests::default),
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        vibe_title: (key == "vibe" && matches!(&case.expected, Expected::Reply { .. }))
            .then(vibe_macos::TitleRequests::default),
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        codebuddy_title: (key == "codebuddy" && matches!(&case.expected, Expected::Reply { .. }))
            .then(vibe_macos::TitleRequests::default),
        case: case.clone(),
        expected,
        seen: Mutex::new(Vec::new()),
        changed: Notify::new(),
        closed,
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route(
            "/v1/models",
            get(|State(capture): State<Arc<Capture>>| async move {
                Json(json!({"data":[{"id":capture.case.model}]}))
            })
            .post(inference),
        )
        .fallback(inference)
        .with_state(capture.clone());
    let _server = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    }));
    let tenant = TenantScope::default();
    let provider = case.provider();
    let prefix = if case.upstream_protocol == ModelProtocol::Gemini { "v1beta" } else { "v1" };
    let profile_key = format!("acp-{key}");
    let mut profile = agent_config::catalog::merged_agent_catalog(&Default::default())
        .remove(&profile_key)
        .ok_or("built-in ACP profile is unavailable")?;
    profile.enabled = true;
    profile.defaults.full_access = false;
    let mut model_config = json!({
        "name":"ACP fixture","tool_call":case.model_tool_call.unwrap_or(true),"status":"active"
    });
    if case.model_temperature {
        model_config["temperature"] = true.into();
    }
    if case.model_reasoning {
        model_config["reasoning"] = true.into();
    }
    if key == "gemini" && case.upstream_protocol == ModelProtocol::Gemini {
        model_config["modalities"] = json!({"input":["text","image"],"output":["text"]});
    }
    if let Some(output) = case.model_output_limit {
        model_config["limit"] = json!({"output":output});
    }
    crate::config::update_global_for_tenant(&tenant, json!({
        "agents":{(profile_key):profile},
        "providers":{(provider):{"api":format!("http://{address}/{prefix}"),"adapter":case.adapter(),
            "models":{(&case.model):model_config}}}
    })).await.map_err(|_| "gateway provider fixture configuration failed")?;

    let (gateway, connection, oauth) = match case.connection {
        Connection::ApiKey => {
            let gateway = Gateway::start(tenant).await;
            let (status, reply) = gateway
                .request(
                    Method::POST,
                    "/provider/connections",
                    json!({
                        "provider_id":provider, "method_id":"api-key", "input":{"key":KEY}
                    }),
                )
                .await;
            if let Expected::Reject { phase: Phase::Connection, error } = &case.expected {
                assert_receipts(&capture.seen.lock().unwrap(), 0)?;
                if refusal_status(status) && gateway_error(&reply, error) {
                    println!(
                        "acp-bound-result phase=connection rejected=true inference_requests=0"
                    );
                    return Ok(());
                }
                return Err("provider connection rejection did not match the fixture");
            }
            if !status.is_success() {
                return Err("gateway refused the fixture API key connection");
            }
            let Ok(super::super::ProviderConnectResult::Connected { connection }) =
                serde_json::from_value(reply)
            else {
                return Err("gateway did not create the fixture provider connection");
            };
            (gateway, connection, None::<(AbortOnDropHandle<()>, super::super::chatgpt::Local)>)
        }
        Connection::ChatGpt => {
            #[cfg(unix)]
            {
                let (gateway, connection, oauth, scope) =
                    super::super::chatgpt_tests::local::acp_subscription(&case.model, address)
                        .await;
                (gateway, connection, Some((oauth, scope)))
            }
            #[cfg(not(unix))]
            {
                let gateway = Gateway::start(tenant).await;
                let (status, reply) = gateway
                    .request(
                        Method::POST,
                        "/provider/connections",
                        json!({
                            "provider_id":provider, "method_id":"chatgpt-token-sharing", "input":{}
                        }),
                    )
                    .await;
                if let Expected::Reject { phase: Phase::Connection, error } = &case.expected
                    && refusal_status(status)
                    && gateway_error(&reply, error)
                {
                    assert_receipts(&capture.seen.lock().unwrap(), 0)?;
                    println!(
                        "acp-bound-result phase=connection rejected=true inference_requests=0"
                    );
                    return Ok(());
                }
                return Err("ChatGPT gateway connection unavailable on this platform");
            }
        }
    };
    if gateway.select(&connection.connection_id).await.0 != StatusCode::OK {
        return Err("gateway refused to select the fixture connection");
    }
    let model = format!("{provider}/{}", case.model);
    let session_id = session(&gateway).await?;
    let selection = format!("/session/{session_id}/acp-model-source");
    if !matches!(&case.expected, Expected::Reject { phase: Phase::Chat, .. }) {
        println!("acp-bound-stage selection");
        let (status, body) = gateway
            .request(
                Method::PUT,
                &selection,
                json!({
                    "agent":key,"selection":{"source":"session_model","model":model}
                }),
            )
            .await;
        if let Expected::Reject { phase: Phase::Selection, error } = &case.expected {
            assert_receipts(&capture.seen.lock().unwrap(), 0)?;
            if refusal_status(status) && gateway_error(&body, error) {
                println!("acp-bound-result phase=selection rejected=true inference_requests=0");
                return Ok(());
            }
            return Err("ACP model selection rejection did not match the fixture");
        }
        if !status.is_success() || body["selected_model"]["model"] != model {
            return Err("gateway did not persist the selected bound model");
        }
        if matches!(&case.expected, Expected::Selected)
            && (body["selected_model"]["source"] != "session_model"
                || body["selected_model"]["provider_id"] != provider)
        {
            return Err("persisted model did not match the bound source and provider");
        }
    }
    if !matches!(&case.expected, Expected::Selected) {
        println!("acp-bound-stage chat");
    }
    match &case.expected {
        Expected::Selected => {
            assert_receipts(&capture.seen.lock().unwrap(), 0)?;
            println!("acp-bound-result phase=selection selected=true inference_requests=0");
        }
        Expected::Reject { phase: Phase::Chat, error } => {
            let response = chat(
                &gateway,
                key,
                &session_id,
                &model,
                "fixture admission",
                &uuid::Uuid::new_v4().to_string(),
            )
            .send()
            .await
            .map_err(|_| "gateway chat request failed")?;
            let result = chat_result(response, Some(error), "", false).await;
            assert_receipts(&capture.seen.lock().unwrap(), 0)?;
            result?;
            println!("acp-bound-result phase=chat rejected=true inference_requests=0");
        }
        Expected::Reject { .. } => return Err("expected rejection did not occur"),
        Expected::Reply { turns, revoked_error } => {
            let local = oauth.as_ref().map(|(_, local)| local.clone()).unwrap_or_default();
            super::super::chatgpt::with_local(
                local,
                bound_protocol(case, key, &connection.connection_id),
            )
            .await?;
            let mut count = 0;
            for turn in turns {
                let request_id = uuid::Uuid::new_v4().to_string();
                let send = async {
                    chat(&gateway, key, &session_id, &model, &turn.prompt, &request_id)
                        .send()
                        .await
                        .map_err(|_| "gateway chat request failed")
                };
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                let send = goose_macos::with_tool_approval(send, &gateway, key, &session_id, turn);
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                let send = stakpak_macos::with_tool_approval(send, &gateway, key, &session_id, turn);
                count += turn.requests.len();
                let result = if turn.cancel {
                    let stop = async {
                        tokio::time::timeout(super::TIMEOUT, async {
                            loop {
                                let changed = capture.changed.notified();
                                if capture.seen.lock().unwrap().len() >= count {
                                    break;
                                }
                                changed.await;
                            }
                        })
                        .await
                        .map_err(|_| "missing upstream model request before cancellation")?;
                        let (status, result) = gateway
                            .request(
                                Method::POST,
                                &format!("/chat/stream/{request_id}/stop"),
                                Value::Null,
                            )
                            .await;
                        if status != StatusCode::OK || result["cancelled"] != true {
                            return Err("gateway did not acknowledge the cancellation");
                        }
                        tokio::time::timeout(super::TIMEOUT, close_events.recv())
                            .await
                            .map_err(|_| "upstream stream remained open after cancellation")?
                            .ok_or("upstream cancellation receipt missing")
                    };
                    let (response, stopped) = tokio::join!(send, stop);
                    stopped?;
                    response
                } else {
                    send.await
                };
                let result = chat_result(
                    result?,
                    None,
                    &turn.reply,
                    turn.cancel,
                )
                .await;
                assert_receipts(&capture.seen.lock().unwrap(), count)?;
                result?;
            }
            println!("acp-bound-stage revocation");
            let opencode_titles_before = capture.opencode_title.as_ref().map(|titles| titles.count());
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            let auxiliary_before = capture.goose_auxiliary.as_ref().map(|requests| requests.count());
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            let kilocode_titles_before = capture.kilocode_title.as_ref().map(|titles| titles.count());
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            let vibe_titles_before = capture.vibe_title.as_ref().map(|requests| requests.count());
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            let codebuddy_titles_before = capture.codebuddy_title.as_ref().map(|titles| titles.count());
            let (status, removed) = gateway
                .request(
                    Method::DELETE,
                    &format!("/provider/connections/{}", connection.connection_id),
                    Value::Null,
                )
                .await;
            if status != StatusCode::OK || removed != true {
                return Err("gateway did not revoke the selected fixture connection");
            }
            let response = chat(
                &gateway,
                key,
                &session_id,
                &model,
                "fixture after revoke",
                &uuid::Uuid::new_v4().to_string(),
            )
            .send()
            .await
            .map_err(|_| "gateway chat request after revocation failed")?;
            let result = chat_result(response, Some(revoked_error), "", false).await;
            assert_receipts(&capture.seen.lock().unwrap(), count)?;
            result?;
            if let Some(titles) = &capture.opencode_title {
                let count = titles.count();
                if count == 0 || Some(count) != opencode_titles_before {
                    return Err("OpenCode title request missing or continued after revocation");
                }
                println!("acp-bound-result opencode_title_requests={count}");
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            if let Some(requests) = &capture.goose_auxiliary {
                if Some(requests.count()) != auxiliary_before {
                    return Err("Goose auxiliary inference continued after revocation");
                }
                println!("acp-bound-result goose_auxiliary_requests={}", requests.count());
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            if let Some(titles) = &capture.kilocode_title {
                let count = titles.count();
                if count == 0 || Some(count) != kilocode_titles_before {
                    return Err("Kilocode title request missing or continued after revocation");
                }
                println!("acp-bound-result kilocode_title_requests={count}");
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            if let Some(requests) = &capture.vibe_title {
                let count = requests.count();
                if Some(count) != vibe_titles_before {
                    return Err("Vibe title inference continued after revocation");
                }
                println!("acp-bound-result vibe_title_requests={count}");
            }
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            if let Some(titles) = &capture.codebuddy_title {
                let count = titles.count();
                if Some(count) != codebuddy_titles_before {
                    return Err("CodeBuddy title inference continued after revocation");
                }
                println!("acp-bound-result codebuddy_title_requests={count}");
            }
            println!(
                "acp-bound-result client_protocol={:?} upstream_protocol={:?} authenticated=true inference_requests={count} turns={} cancelled={} revoked=true",
                case.client_protocol,
                case.upstream_protocol,
                turns.len(),
                turns.iter().any(|turn| turn.cancel)
            );
        }
    }
    Ok(())
}

pub fn assert_receipt_contract() {
    let text_parts: ChatToolResult = serde_json::from_value(json!({
        "call_id": "call_probe", "name": "read", "contains": "fixture marker", "text_parts": true,
    })).unwrap();
    let mut history = json!({"messages": [
        {"role": "assistant", "tool_calls": [{"id": "call_probe", "function": {"name": "read"}}]},
        {"role": "tool", "tool_call_id": "call_probe",
         "content": [{"type": "text", "text": "read fixture marker"}]},
    ]});
    assert!(text_parts.matches(&history));
    history["messages"][1]["tool_call_id"] = "call_other".into();
    assert!(!text_parts.matches(&history));
    history["messages"][1]["tool_call_id"] = "call_probe".into();
    history["messages"][0]["tool_calls"][0]["function"]["name"] = "other".into();
    assert!(!text_parts.matches(&history));
    history["messages"][0]["tool_calls"][0]["function"]["name"] = "read".into();
    history["messages"][1]["content"][0]["text"] = "other file".into();
    assert!(!text_parts.matches(&history));
    history["messages"][1]["content"][0] = json!({"type": "image_url", "text": "fixture marker"});
    assert!(!text_parts.matches(&history));
    history["messages"][1]["content"] = "fixture marker".into();
    assert!(!text_parts.matches(&history));

    let case: Case = serde_json::from_value(json!({
        "connection":"api_key", "model":"bound-model", "client_protocol":"responses",
        "upstream_protocol":"responses", "expected":{"outcome":"reject","phase":"chat","error":"fixture rejection"}
    })).unwrap();
    assert!(validate_cases(std::slice::from_ref(&case)).is_ok());
    let request: Request = serde_json::from_value(json!({
        "fields":{"/input/0/call_id":"fixture-call"}, "frames":[{"type":"response.completed"}]
    }))
    .unwrap();
    let mut headers = HeaderMap::new();
    headers.insert("authorization", format!("Bearer {KEY}").parse().unwrap());
    let body = json!({"model":"bound-model","stream":true,"input":[{"call_id":"fixture-call"}]});
    let uri = "/v1/responses".parse().unwrap();
    assert_eq!(inspect(&case, &uri, &headers, &body, Some(&request)), VALID);
    assert_eq!(assert_receipts(&[], 1), Err("missing upstream model request"));
    assert_eq!(assert_receipts(&[VALID], 0), Err("unexpected upstream model request"));
    assert!(assert_receipts(&[VALID], 1).is_ok());
    let wrong_protocol = "/v1/chat/completions".parse().unwrap();
    for (receipt, reason) in [
        (
            inspect(&case, &wrong_protocol, &headers, &body, Some(&request)),
            "upstream protocol endpoint or model mismatch",
        ),
        (
            inspect(&case, &uri, &HeaderMap::new(), &body, Some(&request)),
            "upstream selected connection authentication mismatch",
        ),
        (
            inspect(&case, &uri, &headers, &json!({"model":"other","stream":true}), Some(&request)),
            "upstream protocol endpoint or model mismatch",
        ),
        (
            inspect(
                &case,
                &uri,
                &headers,
                &json!({"model":"bound-model","stream":true,"input":[{"call_id":"wrong"}]}),
                Some(&request),
            ),
            "upstream request did not match expected protocol fields",
        ),
    ] {
        assert_eq!(assert_receipts(&[receipt], 1), Err(reason));
    }
    assert_chat_tool_result_contract();
    responses_tool_result::assert_contract();

    let chat: Case = serde_json::from_value(json!({
        "connection":"api_key", "model":"bound-model", "client_protocol":"chat",
        "upstream_protocol":"chat", "expected":{"outcome":"reject","phase":"selection","error":"fixture rejection"}
    })).unwrap();
    let request: Request = serde_json::from_value(json!({
        "fields":{"/stream":false}, "frames":[{"object":"chat.completion"}]
    })).unwrap();
    let uri = "/v1/chat/completions".parse().unwrap();
    let body = json!({"model":"bound-model","stream":false});
    assert_eq!(inspect(&chat, &uri, &headers, &body, Some(&request)), VALID);
    assert!(!inspect(
        &chat, &uri, &headers, &json!({"model":"bound-model","stream":true}), Some(&request)
    ).model);
}

fn assert_chat_tool_result_contract() {
    let request: Request = serde_json::from_value(json!({
        "chat_tool_result": {"call_id":"fixture-call","name":"read","contains":"file marker"},
        "frames": ["[DONE]"]
    }))
    .unwrap();
    let case: Case = serde_json::from_value(json!({
        "connection":"api_key", "model":"bound-model", "client_protocol":"chat",
        "upstream_protocol":"chat", "expected":{"outcome":"reject","phase":"chat","error":"fixture rejection"}
    })).unwrap();
    let mut headers = HeaderMap::new();
    headers.insert("authorization", format!("Bearer {KEY}").parse().unwrap());
    let uri = "/v1/chat/completions".parse().unwrap();
    let body = json!({"model":"bound-model","stream":true,"messages":[
        {"role":"system","content":"extra context"},
        {"role":"user","content":"Read the fixture file."},
        {"role":"assistant","tool_calls":[{"id":"fixture-call","function":{"name":"read"}}]},
        {"role":"tool","tool_call_id":"fixture-call","content":"1: file marker"}
    ]});
    assert_eq!(inspect(&case, &uri, &headers, &body, Some(&request)), VALID);
    let native_ids: Request = serde_json::from_value(json!({
        "chat_tool_result": {"name":"read","contains":"file marker"},
        "frames": ["[DONE]"]
    }))
    .unwrap();
    let mut rewritten = body.clone();
    rewritten["messages"][2]["tool_calls"][0]["id"] = "droid-native".into();
    rewritten["messages"][3]["tool_call_id"] = "droid-native".into();
    assert!(!inspect(&case, &uri, &headers, &rewritten, Some(&request)).fields);
    assert_eq!(inspect(&case, &uri, &headers, &rewritten, Some(&native_ids)), VALID);
    rewritten["messages"].as_array_mut().unwrap().swap(2, 3);
    assert!(!inspect(&case, &uri, &headers, &rewritten, Some(&native_ids)).fields);
    for (pointer, replacement) in [
        ("/messages/2/tool_calls/0/function/name", "write"),
        ("/messages/3/tool_call_id", "other-call"),
        ("/messages/3/content", "permission denied"),
    ] {
        let mut wrong = body.clone();
        *wrong.pointer_mut(pointer).unwrap() = replacement.into();
        assert!(!inspect(&case, &uri, &headers, &wrong, Some(&request)).fields);
        assert!(!inspect(&case, &uri, &headers, &wrong, Some(&native_ids)).fields);
    }
}
