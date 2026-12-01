//! Translate the ordinary chat relay wire format to GitLab Duo checkpoints.

use super::*;
use axum::{body::Body, response::Response};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config,
    tungstenite::{Error, Message, client::IntoClientRequest, protocol::WebSocketConfig},
};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
const TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) async fn relay(
    binding: &model_transport::ConnectionRelayIdentity,
    model: &model_types::Model,
    path: &str,
    body: &[u8],
    cancel: CancellationToken,
) -> Result<Option<Response>, StatusCode> {
    let tenant = binding.relay.tenant.clone();
    let directory = crate::project::instance::directory();
    let connection = binding.connection_id.clone();
    let account = on_storage_thread(move || {
        let registry = open_registry(&tenant, &directory)?;
        let (summary, _) = registry.resolve_connection(&registry.owner(), &connection)?;
        if summary.method_id != METHOD_ID {
            return Ok(None);
        }
        Account::from_registry(registry, &connection).map(Some)
    })
    .await
    .map_err(|error| error.status)?;
    let Some(account) = account else {
        return Ok(None);
    };
    if path != "/v1/chat/completions" {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let input: Value = serde_json::from_slice(body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let (goal, context) = prompt(&input)?;
    if binding.relay.provider != PROVIDER
        || model.provider_id != PROVIDER
        || model.id != binding.relay.model
        || model.api.url != account.endpoint()
        || account.revision != binding.revision
    {
        return Err(StatusCode::CONFLICT);
    }
    let (socket, id) = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
        result = start(&account, &model.api.id, &goal, context) => result?,
    };
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    let output = Output { socket, cancel, deadline, emitted: HashMap::new() };
    if input["stream"] != true {
        let mut output = output;
        let mut text = String::new();
        loop {
            let (delta, done) = output.next().await?;
            text.push_str(&delta);
            if text.len() > 8 * 1024 * 1024 {
                return Err(StatusCode::BAD_GATEWAY);
            }
            if done {
                return Ok(Some(axum::response::IntoResponse::into_response(axum::Json(json!({
                    "id": id, "object": "chat.completion", "created": now_ms() / 1000,
                    "model": model.id, "choices": [{
                        "index": 0, "message": {"role": "assistant", "content": text},
                        "finish_reason": "stop"
                    }]
                })))));
            }
        }
    }
    let model_id = model.id.clone();
    let stream = futures_util::stream::unfold(Some((output, id, model_id)), |state| async move {
        let (mut output, id, model) = state?;
        match output.next().await {
            Ok((text, done)) => {
                let mut events = String::new();
                if !text.is_empty() {
                    events.push_str(&event(
                        &id,
                        &model,
                        json!({"role":"assistant","content":text}),
                        Value::Null,
                    ));
                }
                if done {
                    events.push_str(&event(&id, &model, json!({}), json!("stop")));
                    events.push_str("data: [DONE]\n\n");
                }
                Some((Ok(events), (!done).then_some((output, id, model))))
            }
            Err(status) => Some((Err(std::io::Error::other(status.to_string())), None)),
        }
    });
    Response::builder()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .body(Body::from_stream(stream))
        .map(Some)
        .map_err(|_| StatusCode::BAD_GATEWAY)
}

fn event(id: &str, model: &str, delta: Value, finish: Value) -> String {
    let body = json!({
        "id": id, "object": "chat.completion.chunk", "created": now_ms() / 1000, "model": model,
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]
    });
    format!("data: {body}\n\n")
}

fn prompt(input: &Value) -> Result<(String, Vec<Value>), StatusCode> {
    if input
        .get("tools")
        .is_some_and(|value| !value.is_null() && !value.as_array().is_some_and(Vec::is_empty))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let messages = input["messages"].as_array().ok_or(StatusCode::BAD_REQUEST)?;
    let mut context = Vec::with_capacity(messages.len());
    let last_user = messages
        .iter()
        .rposition(|message| message["role"] == "user")
        .ok_or(StatusCode::BAD_REQUEST)?;
    let mut goal = String::new();
    for (i, message) in messages.iter().enumerate() {
        let role = message["role"].as_str().unwrap_or_default();
        if !matches!(role, "system" | "developer" | "user" | "assistant") {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        let content = match &message["content"] {
            Value::String(text) => text.clone(),
            Value::Array(parts) => parts
                .iter()
                .map(|part| {
                    if part["type"] == "text" {
                        part["text"].as_str().ok_or(StatusCode::BAD_REQUEST)
                    } else {
                        Err(StatusCode::UNPROCESSABLE_ENTITY)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?
                .join("\n"),
            _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        };
        if i == last_user {
            goal = content;
        } else {
            let category = if matches!(role, "system" | "developer") {
                "system_prompt"
            } else {
                "conversation"
            };
            context.push(json!({"category": category, "content": content,
                "metadata": json!({"role": role}).to_string()}));
        }
    }
    if goal.trim().is_empty() || goal.chars().count() > 10_000 {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok((goal, context))
}

async fn start(
    account: &Account,
    model: &str,
    goal: &str,
    context: Vec<Value>,
) -> Result<(Socket, String), StatusCode> {
    let project = account.project().await.map_err(|error| error.status)?;
    let models = account.models_for(&project).await.map_err(|error| error.status)?;
    let reference = models.get(model).ok_or(StatusCode::FORBIDDEN)?;
    #[derive(Deserialize)]
    struct Workflow {
        id: u64,
    }
    let workflow: Workflow = account
        .request(
            HttpMethod::POST,
            account.issuer.url("api/v4/ai/duo_workflows/workflows"),
            Some(&json!({
                "goal": goal,
                "project_id": project.id.to_string(),
                "workflow_definition": "chat",
                "agent_privileges": [],
                "pre_approved_agent_privileges": [],
                "environment": "ide",
                "allow_agent_to_request_user": false
            })),
        )
        .await
        .map_err(|error| error.status)?;
    if workflow.id == 0 {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mut url = account.issuer.url(WORKFLOW_PATH);
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme).map_err(|_| StatusCode::BAD_GATEWAY)?;
    url.query_pairs_mut().append_pair("workflow_definition", "chat");
    if !reference.starts_with("__default__") {
        url.query_pairs_mut().append_pair("user_selected_model_identifier", reference);
    }
    let auth = account.token(None).await.map_err(|error| error.status)?;
    let mut socket = match websocket(account, &project, &url, &auth).await {
        Err(StatusCode::UNAUTHORIZED) => {
            let replacement = account.token(Some(auth)).await.map_err(|error| error.status)?;
            websocket(account, &project, &url, &replacement).await?
        }
        result => result?,
    };
    let id = workflow.id.to_string();
    socket
        .send(Message::text(
            json!({"startRequest": {
                "workflowID": id,
                "workflowDefinition": "chat",
                "goal": goal,
                "workflowMetadata": "{}",
                "additional_context": context,
                "clientCapabilities": [],
                "mcpTools": [],
                "preapproved_tools": []
            }})
            .to_string(),
        ))
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    Ok((socket, format!("chatcmpl-gitlab-{id}")))
}

async fn websocket(
    account: &Account,
    project: &Project,
    url: &Url,
    token: &str,
) -> Result<Socket, StatusCode> {
    let mut request = url.as_str().into_client_request().map_err(|_| StatusCode::BAD_GATEWAY)?;
    for (name, value) in [
        ("authorization", format!("Bearer {token}")),
        ("origin", account.issuer.instance.origin().ascii_serialization()),
        ("x-gitlab-project-id", project.id.to_string()),
        ("x-gitlab-namespace-id", project.namespace.id.to_string()),
        ("user-agent", "ShiJu".into()),
    ] {
        let mut value: axum::http::HeaderValue =
            value.parse().map_err(|_| StatusCode::BAD_GATEWAY)?;
        value.set_sensitive(name == "authorization");
        request.headers_mut().insert(name, value);
    }
    let config = WebSocketConfig::default().max_message_size(Some(4 * 1024 * 1024));
    match tokio::time::timeout(
        upstream::CONNECT_TIMEOUT,
        connect_async_with_config(request, Some(config), false),
    )
    .await
    {
        Ok(Ok((socket, _))) => Ok(socket),
        Ok(Err(Error::Http(response))) => Err(match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
                response.status()
            }
            _ => StatusCode::BAD_GATEWAY,
        }),
        _ => Err(StatusCode::BAD_GATEWAY),
    }
}

struct Output {
    socket: Socket,
    cancel: CancellationToken,
    deadline: tokio::time::Instant,
    emitted: HashMap<String, usize>,
}

impl Output {
    async fn next(&mut self) -> Result<(String, bool), StatusCode> {
        let mut heartbeat = tokio::time::interval(Duration::from_secs(45));
        heartbeat.tick().await;
        loop {
            let data = tokio::select! {
                biased;
                () = self.cancel.cancelled() => return Err(StatusCode::REQUEST_TIMEOUT),
                () = tokio::time::sleep_until(self.deadline) => return Err(StatusCode::GATEWAY_TIMEOUT),
                _ = heartbeat.tick() => {
                    self.socket.send(Message::text(json!({"heartbeat":{"timestamp":now_ms()}}).to_string()))
                        .await.map_err(|_| StatusCode::BAD_GATEWAY)?;
                    continue;
                }
                message = self.socket.next() => match message {
                    Some(Ok(Message::Text(data))) => data.as_bytes().to_vec(),
                    Some(Ok(Message::Binary(data))) => data.to_vec(),
                    Some(Ok(Message::Ping(_))) => {
                        self.socket.flush().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
                        continue;
                    }
                    Some(Ok(Message::Pong(_))) => continue,
                    _ => return Err(StatusCode::BAD_GATEWAY),
                }
            };
            let value: Value =
                serde_json::from_slice(&data).map_err(|_| StatusCode::BAD_GATEWAY)?;
            if let Some(checkpoint) = value.get("newCheckpoint") {
                let status = checkpoint["status"].as_str().unwrap_or_default();
                if matches!(
                    status,
                    "FAILED"
                        | "STOPPED"
                        | "CANCELLED"
                        | "PLAN_APPROVAL_REQUIRED"
                        | "TOOL_CALL_APPROVAL_REQUIRED"
                        | "INPUT_REQUIRED"
                ) {
                    return Err(StatusCode::BAD_GATEWAY);
                }
                let text = self.delta(checkpoint)?;
                let done = matches!(status, "FINISHED" | "COMPLETED");
                if done || !text.is_empty() {
                    return Ok((text, done));
                }
            } else if let Some(id) = value["requestID"].as_str() {
                // A model connection cannot authorize commands, file access or network tools.
                self.socket.send(Message::text(json!({"actionResponse": {
                    "requestID": id,
                    "plainTextResponse": {"response": "", "error": "Tool unavailable in this conversation"}
                }}).to_string())).await.map_err(|_| StatusCode::BAD_GATEWAY)?;
            }
        }
    }

    fn delta(&mut self, checkpoint: &Value) -> Result<String, StatusCode> {
        let Some(payload) = checkpoint["checkpoint"].as_str().filter(|value| !value.is_empty())
        else {
            return Ok(checkpoint["content"].as_str().unwrap_or_default().to_owned());
        };
        let payload: Value = serde_json::from_str(payload).map_err(|_| StatusCode::BAD_GATEWAY)?;
        let mut result = String::new();
        if let Some(log) = payload["channel_values"]["ui_chat_log"].as_array() {
            for (i, message) in log.iter().enumerate() {
                if message["message_type"] != "agent" {
                    continue;
                }
                let key = message["message_id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("index-{i}"));
                let visited = self.emitted.entry(key).or_default();
                if let Some(text) = message["content"].as_str()
                    && text.len() > *visited
                {
                    result.push_str(text.get(*visited..).ok_or(StatusCode::BAD_GATEWAY)?);
                    *visited = text.len();
                }
            }
        }
        Ok(result)
    }
}
