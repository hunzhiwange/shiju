//! One model-only RPC stream, separate from ACP stdio and bound by its owner.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{future::Future, io, path::Path, sync::Mutex};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

const METHOD: &str = "_shiju/omp/model";
const LIMIT: usize = 4 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    jsonrpc: String,
    id: u64,
    method: String,
    params: ModelRequest,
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

/// Route only OMP model RPCs. The caller binds `model` to the existing
/// gateway model policy and supplies the lease's cancellation/revocation future.
/// This function owns its in-flight request and never spawns detached work.
pub async fn serve_omp_session_pipe<P, F, R>(
    pipe: P,
    mut model: F,
    configuration: Value,
    revoked: impl Future<Output = ()>,
) -> io::Result<()>
where
    P: AsyncRead + AsyncWrite + Unpin,
    F: FnMut(Value) -> R,
    R: Future<Output = Result<Value, ()>>,
{
    let (input, mut output) = tokio::io::split(pipe);
    let mut reader = BufReader::new(input);
    let transfer = async {
        let mut last_id = None;
        let mut configured = false;
        while let Some(bytes) = frame(&mut reader).await? {
            let request: Request = serde_json::from_slice(&bytes)
                .map_err(|_| io::Error::other("invalid OMP session request"))?;
            if request.jsonrpc != "2.0" || request.method != METHOD
                || last_id.is_some_and(|id| request.id <= id)
            {
                return Err(io::Error::other("invalid OMP session operation"));
            }
            last_id = Some(request.id);
            let result = if matches!(&request.params, ModelRequest::Configure) {
                if configured { return Err(io::Error::other("OMP already configured")); }
                configured = true;
                Ok(configuration.clone())
            } else {
                if !configured { return Err(io::Error::other("OMP configuration required")); }
                model(request.params.payload()?).await
            };
            let response = match result {
                Ok(result) => json!({"jsonrpc": "2.0", "id": request.id, "result": result}),
                Err(()) => json!({"jsonrpc": "2.0", "id": request.id,
                    "error": {"code": -32000, "message": "OMP model request rejected"}}),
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

/// Run the fixed OMP ACP session transport with a model callback bound by
/// its caller to one request and its revocation. A session cancel ends the
/// entire lease, including an upstream model stream awaiting its next chunk.
pub async fn run_omp_session_with_started<HI, HO, F, R>(
    executable: &Path,
    host_input: HI,
    mut host_output: HO,
    mut model: F,
    configuration: Value,
    revoked: impl Future<Output = ()>,
    started: impl FnOnce(u32),
) -> io::Result<()>
where
    HI: AsyncRead + Unpin,
    HO: AsyncWrite + Unpin,
    F: FnMut(Value) -> R,
    R: Future<Output = Result<Value, ()>>,
{
    let selected = configuration.get("model").and_then(Value::as_str)
        .filter(|model| !model.is_empty())
        .ok_or_else(|| io::Error::other("missing OMP selected model"))?;
    let selected = format!("shiju-session/{selected}");
    let mut child = super::spawn_isolated_stdio_with_session_pipe(executable, &["acp".into()])?;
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
                    Some("session/set_model") => {
                        restrict_model_selection(&request, &selected, prompt.lock().unwrap().is_some())?;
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
                    return Err(io::Error::other("unsupported child ACP operation"));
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
        let model_pipe = serve_omp_session_pipe(pipe, |payload| {
            let permitted = prompt.lock().unwrap().is_some();
            let request = permitted.then(|| model(payload));
            async move {
                match request {
                    Some(request) => request.await,
                    None => Err(()),
                }
            }
        }, configuration, revoked);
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

fn restrict_model_selection(request: &Value, selected: &str, active: bool) -> io::Result<()> {
    if active || request["params"]["modelId"].as_str() != Some(selected) {
        return Err(io::Error::other("OMP model selection is fixed by the host"));
    }
    Ok(())
}

fn restrict_session_setup(request: &mut Value, workspace: &str) -> io::Result<()> {
    let params = request.get_mut("params").and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other("invalid ACP session setup"))?;
    if params.get("mcpServers").is_some_and(|servers| servers.as_array().is_none_or(|servers| !servers.is_empty())) {
        return Err(io::Error::other("Windows OMP model session does not expose MCP"));
    }
    params.insert("cwd".into(), json!(workspace));
    Ok(())
}

#[cfg(test)]
#[path = "omp_session_pipe_tests.rs"]
mod tests;
