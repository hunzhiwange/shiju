//! Request-owned MiMo RPC stream, separate from ACP stdio.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, future::Future, io, path::Path, pin::Pin, sync::{Arc, Mutex}};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

const METHOD: &str = "_shiju/mimo/model";
const TOOL_METHOD: &str = "_shiju/mimo/tool";
const LIMIT: usize = 4 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<T> {
    jsonrpc: String,
    id: u64,
    method: String,
    params: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MimoToolCall {
    pub session_id: String,
    pub prompt_id: Value,
    pub request_identity: String,
    pub service: String,
    pub tool: String,
    pub call_id: String,
    pub arguments: serde_json::Map<String, Value>,
}

pub type MimoToolDispatch = Arc<dyn Fn(MimoToolCall) -> Pin<Box<dyn Future<Output = Result<Value, ()>> + Send>> + Send + Sync>;

#[derive(Clone)]
pub struct MimoToolChannel {
    pub catalog: Arc<BTreeSet<String>>,
    pub definitions: Arc<Vec<Value>>,
    pub dispatch: MimoToolDispatch,
}


fn tool_identifier(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.contains("__")
        && !value.starts_with('_') && !value.ends_with('_')
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn tool_call_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 256 && value.bytes().all(|byte| byte.is_ascii_graphic())
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum ModelRequest {
    Configure,
    Open { request: serde_json::Map<String, Value> },
    Read { stream: u64 },
    Close { stream: u64 },
}

impl ModelRequest {
    fn payload(self) -> io::Result<Value> {
        match self {
            Self::Configure => unreachable!("configuration is handled before model dispatch"),
            Self::Open { request } => {
                if request.keys().any(|key| matches!(
                    key.to_ascii_lowercase().as_str(), "url" | "base_url" | "baseurl" | "endpoint" | "workspace" | "path"
                )) {
                    return Err(io::Error::other("model target is fixed by the host"));
                }
                Ok(json!({"op": "open", "request": request}))
            }
            Self::Read { stream } => Ok(json!({"op": "read", "stream": stream})),
            Self::Close { stream } => Ok(json!({"op": "close", "stream": stream})),
        }
    }
}

async fn frame(reader: &mut (impl tokio::io::AsyncBufRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if line.is_empty() { Ok(None) } else { Err(io::Error::other("truncated model frame")) };
        }
        let length = available.iter().position(|byte| *byte == b'\n').map_or(available.len(), |i| i + 1);
        if line.len() + length > LIMIT {
            return Err(io::Error::other("model frame exceeds limit"));
        }
        let complete = available[length - 1] == b'\n';
        line.extend_from_slice(&available[..length]);
        reader.consume(length);
        if complete {
            return Ok(Some(line));
        }
    }
}

/// Route MiMo model RPCs and optionally one approved tool call at a time.
/// The transfer owns all in-flight work and stops on lease revocation.
async fn serve_mimo_session_pipe<P, F, R, T, U>(
    pipe: P,
    mut model: F,
    configuration: Value,
    tools: Option<T>,
    revoked: impl Future<Output = ()>,
) -> io::Result<()>
where
    P: AsyncRead + AsyncWrite + Unpin,
    T: Fn(MimoToolCall) -> U,
    U: Future<Output = Result<Value, ()>>,
    F: FnMut(Value) -> R,
    R: Future<Output = Result<Value, ()>>,
{
    let (input, mut output) = tokio::io::split(pipe);
    let mut reader = BufReader::new(input);
    let transfer = async {
        let mut last_id = None;
        let mut configured = false;
        while let Some(bytes) = frame(&mut reader).await? {
            let request: Request<serde::de::IgnoredAny> = serde_json::from_slice(&bytes)
                .map_err(|_| io::Error::other("invalid MiMo session request"))?;
            if request.jsonrpc != "2.0" || last_id.is_some_and(|id| request.id <= id) {
                return Err(io::Error::other("invalid MiMo session operation"));
            }
            last_id = Some(request.id);
            let result = match request.method.as_str() {
                METHOD => {
                    let operation = serde_json::from_slice::<Request<ModelRequest>>(&bytes)?.params;
                    if matches!(operation, ModelRequest::Configure) {
                        if configured { return Err(io::Error::other("MiMo already configured")); }
                        configured = true;
                        Ok(configuration.clone())
                    } else {
                        if !configured { return Err(io::Error::other("MiMo configuration required")); }
                        model(operation.payload()?).await
                    }
                }
                TOOL_METHOD if configured => {
                    let dispatch = tools.as_ref().ok_or_else(|| io::Error::other("MiMo tool channel is disabled"))?;
                    let call = serde_json::from_slice::<Request<MimoToolCall>>(&bytes)
                        .map_err(|_| io::Error::other("invalid MiMo tool frame"))?.params;
                    if !tool_identifier(&call.service) || !tool_identifier(&call.tool)
                        || !tool_call_id(&call.call_id)
                        || call.session_id.is_empty() || !tool_call_id(&call.request_identity)
                        || !(call.prompt_id.is_string() || call.prompt_id.is_i64())
                    {
                        return Err(io::Error::other("invalid MiMo tool identity"));
                    }
                    dispatch(call).await
                }
                _ => return Err(io::Error::other("invalid MiMo session operation")),
            };
            let response = match result {
                Ok(result) => json!({"jsonrpc": "2.0", "id": request.id, "result": result}),
                Err(()) => json!({"jsonrpc": "2.0", "id": request.id,
                    "error": {"code": -32000, "message": "MiMo private request rejected"}}),
            };
            let mut response = serde_json::to_vec(&response)?;
            response.push(b'\n');
            if response.len() > LIMIT {
                return Err(io::Error::other("model response exceeds limit"));
            }
            output.write_all(&response).await?;
            output.flush().await?;
        }
        Ok(())
    };
    tokio::select! {
        biased;
        _ = revoked => Ok(()),
        outcome = transfer => outcome,
    }
}

/// Run the fixed MiMo ACP session transport with a model callback bound by
/// its caller to one request and its revocation. A session cancel ends the
/// entire lease, including an upstream model stream awaiting its next chunk.
pub async fn run_mimo_session_with_started<HI, HO, F, R>(
    executable: &Path,
    host_input: HI,
    mut host_output: HO,
    mut model: F,
    configuration: Value,
    tools: Option<MimoToolChannel>,
    revoked: impl Future<Output = ()>,
    started: impl FnOnce(u32),
) -> io::Result<()>
where
    HI: AsyncRead + Unpin,
    HO: AsyncWrite + Unpin,
    F: FnMut(Value) -> R,
    R: Future<Output = Result<Value, ()>>,
{
    let mut child = super::spawn_isolated_stdio_with_session_pipe(executable, &["acp".into(), "--pure".into()])?;
    started(child.process_id());
    let result = async {
        let workspace = child.workspace.as_ref().and_then(|path| path.to_str())
            .ok_or_else(|| io::Error::other("session scratch directory is unavailable"))?.to_owned();
        let mut stdin = child.take_stdin().ok_or_else(|| io::Error::other("missing ACP stdin"))?;
        let stdout = child.take_stdout().ok_or_else(|| io::Error::other("missing ACP stdout"))?;
        let mut stderr = child.take_stderr().ok_or_else(|| io::Error::other("missing ACP stderr"))?;
        let pipe = child.take_session_pipe().ok_or_else(|| io::Error::other("missing model pipe"))?;
        let prompt = Mutex::new(None::<(Value, String)>);
        let initialization = Mutex::new(None::<Value>);
        let catalog = tools.as_ref().map(|tools| tools.catalog.clone());
        let permission = Mutex::new(None::<Value>);
        let request_identity = configuration["requestIdentity"].as_str().map(str::to_owned);
        let input = async {
            let mut input = BufReader::new(host_input);
            while let Some(bytes) = frame(&mut input).await? {
                let mut request: Value = serde_json::from_slice(&bytes)?;
                match request["method"].as_str() {
                    Some("session/cancel") => {
                        let active = prompt.lock().unwrap();
                        if active.as_ref().is_none_or(|(_, session)| {
                            request["params"]["sessionId"].as_str() == Some(session.as_str())
                        }) {
                            return Ok(());
                        }
                        return Err(io::Error::other("cancellation does not match ACP session"));
                    }
                    Some("session/prompt") => {
                        let session = request["params"]["sessionId"].as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or_else(|| io::Error::other("missing ACP session"))?;
                        let id = request["id"].clone();
                        let mut active = prompt.lock().unwrap();
                        if active.is_some() || !(id.is_string() || id.is_i64()) {
                            return Err(io::Error::other("session pipe permits one identified prompt"));
                        }
                        *active = Some((id, session.to_owned()));
                    }
                    Some("initialize") => {
                        *initialization.lock().unwrap() = Some(request["id"].clone());
                        request.get_mut("params").and_then(Value::as_object_mut)
                            .ok_or_else(|| io::Error::other("invalid ACP initialize"))?
                            .insert("clientCapabilities".into(), json!({}));
                    }
                    Some("session/new") => {
                        restrict_session_setup(&mut request, &workspace)?;
                    }
                    None if catalog.is_some() => {
                        let expected = permission.lock().unwrap().take();
                        if expected.as_ref() != request.get("id")
                            || expected.is_none()
                            || (request.get("result").is_some() == request.get("error").is_some())
                        {
                            return Err(io::Error::other("unmatched ACP permission response"));
                        }
                    }
                    _ => return Err(io::Error::other("unsupported host ACP operation")),
                }
                let mut bytes = serde_json::to_vec(&request)?;
                bytes.push(b'\n');
                if bytes.len() > LIMIT {
                    return Err(io::Error::other("scoped ACP request exceeds limit"));
                }
                stdin.write_all(&bytes).await?;
                stdin.flush().await?;
            }
            Ok(())
        };
        let output = async {
            let mut stdout = BufReader::new(stdout);
            while let Some(bytes) = frame(&mut stdout).await? {
                let mut message: Value = serde_json::from_slice(&bytes)?;
                if message.get("method").is_some()
                    && (message["method"].as_str() != Some("session/update") || message.get("id").is_some())
                {
                    let active = prompt.lock().unwrap();
                    let session = active.as_ref().map(|(_, session)| session.as_str());
                    let mut pending = permission.lock().unwrap();
                    if pending.is_some() || !catalog.as_ref().is_some_and(|catalog| {
                        allow_tool_permission(&message, session, catalog)
                    }) {
                        return Err(io::Error::other("unsupported child ACP operation"));
                    }
                    *pending = message.get("id").cloned();
                }
                if initialization.lock().unwrap().as_ref() == message.get("id")
                    && let Some(result) = message.get_mut("result").and_then(Value::as_object_mut)
                {
                    // A fresh scratch launch has no supplier history to restore.
                    result.insert("agentCapabilities".into(), json!({
                        "loadSession": false, "mcpCapabilities": {}, "promptCapabilities": {}
                    }));
                }
                let mut bytes = serde_json::to_vec(&message)?;
                bytes.push(b'\n');
                if bytes.len() > LIMIT { return Err(io::Error::other("ACP response exceeds limit")); }
                host_output.write_all(&bytes).await?;
                host_output.flush().await?;
                if message.get("method").is_none()
                    && (message.get("result").is_some() || message.get("error").is_some())
                    && prompt.lock().unwrap().as_ref().is_some_and(|(id, _)| *id == message["id"])
                {
                    return Ok(());
                }
            }
            Ok(())
        };
        let dispatch = tools.map(|tools| {
            let prompt = &prompt;
            move |call| {
                let permitted = tool_matches_prompt(&call, prompt.lock().unwrap().as_ref(), request_identity.as_deref());
                let dispatch = tools.dispatch.clone();
                async move {
                    if !permitted { return Err(()); }
                    dispatch(call).await
                }
            }
        });
        let model_pipe = serve_mimo_session_pipe(pipe, |payload| {
            let permitted = prompt.lock().unwrap().is_some();
            let request = permitted.then(|| model(payload));
            async move {
                match request {
                    Some(request) => request.await,
                    None => Err(()),
                }
            }
        }, configuration, dispatch, revoked);
        let drain = async {
            tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await?;
            std::future::pending::<io::Result<()>>().await
        };
        tokio::select! {
            biased;
            result = input => result,
            result = output => result,
            result = model_pipe => result,
            result = drain => result,
        }
    }.await;
    let shutdown = child.cancel().await;
    result.and(shutdown)
}

fn tool_matches_prompt(call: &MimoToolCall, prompt: Option<&(Value, String)>, identity: Option<&str>) -> bool {
    identity == Some(call.request_identity.as_str()) && prompt.is_some_and(|(id, session)| {
        *id == call.prompt_id && session == &call.session_id
    })
}

fn allow_tool_permission(message: &Value, session: Option<&str>, catalog: &BTreeSet<String>) -> bool {
    let params = &message["params"];
    let tool = &params["toolCall"];
    let name = tool["title"].as_str();
    message["jsonrpc"] == "2.0"
        && message["method"] == "session/request_permission"
        && message.get("id").is_some_and(|id| id.is_string() || id.is_i64())
        && session.is_some()
        && params["sessionId"].as_str() == session
        && tool["kind"] == "other"
        && name.is_some_and(|name| catalog.contains(name))
        && tool["toolCallId"].as_str().is_some_and(tool_call_id)
        && tool["rawInput"].is_object()
        && params["options"].as_array().is_some_and(|options| {
            options.len() == 2
                && options.iter().filter(|option| option["kind"] == "allow_once").count() == 1
                && options.iter().filter(|option| option["kind"] == "reject_once").count() == 1
        })
}

fn restrict_session_setup(request: &mut Value, workspace: &str) -> io::Result<()> {
    let params = request.get_mut("params").and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other("invalid ACP session setup"))?;
    if params.get("mcpServers").is_some_and(|servers| servers.as_array().is_none_or(|servers| !servers.is_empty())) {
        return Err(io::Error::other("Windows MiMo model session does not expose MCP"));
    }
    params.insert("cwd".into(), json!(workspace));
    Ok(())
}

#[cfg(test)]
#[path = "mimo_session_pipe_tests.rs"]
mod tests;
