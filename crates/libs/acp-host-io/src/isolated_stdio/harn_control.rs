//! Read-only candidate ACP control bridge outside the native sandbox.
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io,
    path::{Component, Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Control {
    sessions: BTreeSet<String>,
    setup: BTreeSet<String>,
    prompt: Option<(String, String)>,
    reads: BTreeSet<String>,
    cancelled: bool,
}

pub(super) enum Route {
    Host(Value),
    Native(Value),
    Discard,
}
fn id(frame: &Value) -> String {
    frame["id"].to_string()
}
fn fail(frame: &Value, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":frame["id"],"error":{"code":-32602,"message":message}})
}

impl Control {
    pub(super) fn host(&mut self, mut frame: Value) -> Route {
        let method = frame["method"].as_str().unwrap_or("");
        let sid = frame["params"]["sessionId"].as_str().unwrap_or("").to_owned();
        match method {
            "session/new" => {
                if !self.setup.is_empty()
                    || self.prompt.is_some()
                    || frame["params"].get("environmentPolicy").is_some()
                    || frame["params"]["mcpServers"].as_array().is_some_and(|m| !m.is_empty())
                {
                    return Route::Host(fail(
                        &frame,
                        "Harn candidate refuses concurrent setup, environment overrides and MCP",
                    ));
                }
                self.setup.insert(id(&frame));
                frame["params"]["cwd"] = json!("/tmp/work");
                frame["params"]["environmentPolicy"] = json!({"kind":"granted","grants":[{
                    "name":"session_model_relay","source":{"secret_env":{"var":"SHIJU_HARN_RELAY_TOKEN"}},
                    "expose_as_env":"SHIJU_HARN_RELAY_TOKEN","expose_to":"in_process"
                }]});
            }
            "session/load" | "session/resume" | "session/fork" => {
                return Route::Host(fail(
                    &frame,
                    "Harn candidate restore awaits session isolation review",
                ));
            }
            "session/prompt" => {
                if self.prompt.is_some() || !self.setup.is_empty() || !self.sessions.contains(&sid)
                {
                    return Route::Host(fail(
                        &frame,
                        "Harn candidate prompt has no idle owned session",
                    ));
                }
                self.prompt = Some((id(&frame), sid));
                self.cancelled = false;
            }
            "session/cancel" | "session/close" | "session/stop" => {
                if self.prompt.as_ref().is_some_and(|(_, active)| active == &sid) {
                    self.cancelled = true;
                    self.reads.clear();
                }
                if method != "session/cancel" {
                    self.sessions.remove(&sid);
                }
            }
            "$/cancel_request" => {
                if self.prompt.as_ref().is_some_and(|(request, _)| {
                    *request == frame["params"]["requestId"].to_string()
                }) {
                    self.cancelled = true;
                    self.reads.clear();
                }
            }
            "" if self.reads.remove(&id(&frame)) => {
                if frame.get("result").is_some() {
                    frame["result"] = frame["result"]["content"].clone();
                }
            }
            _ => {}
        }
        Route::Native(frame)
    }

    pub(super) fn native(&mut self, mut frame: Value, workspace: &Path) -> Route {
        let method = frame["method"].as_str().unwrap_or("");
        if method.is_empty() {
            if let Some(capabilities) = frame
                .get_mut("result")
                .and_then(|result| result.get_mut("agentCapabilities"))
                .and_then(Value::as_object_mut)
            {
                capabilities.insert("loadSession".into(), json!(false));
                capabilities.insert("mcpCapabilities".into(), json!({}));
                if let Some(sessions) =
                    capabilities.get_mut("sessionCapabilities").and_then(Value::as_object_mut)
                {
                    sessions.remove("fork");
                    sessions.remove("resume");
                }
            }
            if self.setup.remove(&id(&frame)) {
                if let Some(sid) = frame["result"]["sessionId"].as_str() {
                    self.sessions.insert(sid.into());
                }
            }
            if self.prompt.as_ref().is_some_and(|(request, _)| *request == id(&frame)) {
                self.prompt = None;
                self.reads.clear();
            }
            return Route::Host(frame);
        }
        if method != "builtin_call" {
            if method == "session/update"
                && frame["params"]["sessionId"]
                    .as_str()
                    .is_some_and(|sid| self.sessions.contains(sid))
            {
                return Route::Host(frame);
            }
            // Never let a native extension bypass the read-only builtin gate
            // by directly requesting host filesystem, terminal or permission RPCs.
            return if frame.get("id").is_some() {
                Route::Native(fail(&frame, "Harn candidate refuses this native host method"))
            } else {
                Route::Discard
            };
        }
        let params = &frame["params"];
        let sid = params["sessionId"].as_str().unwrap_or("");
        if self.cancelled || !self.prompt.as_ref().is_some_and(|(_, active)| active == sid) {
            return Route::Native(fail(&frame, "Harn host call has no active owned prompt"));
        }
        if params["name"] == "shiju_mcp_catalog" {
            return Route::Native(json!({"jsonrpc":"2.0","id":frame["id"],"result":[]}));
        }
        // This independently runnable branch is deliberately read-only. Writes
        // need the original tool ID, explicit host permission and writeback.
        if params["name"] != "read_file" || params["args"].as_array().is_none_or(|a| a.len() != 1) {
            return Route::Native(fail(&frame, "Harn candidate supports only scoped host reads"));
        }
        let path = params["args"][0]["path"].as_str().and_then(|path| scoped_read(workspace, path));
        let Some(path) = path else {
            return Route::Native(fail(&frame, "Harn read escaped its workspace"));
        };
        if self.reads.len() >= 16 || !self.reads.insert(id(&frame)) {
            return Route::Native(fail(&frame, "Duplicate Harn read request"));
        }
        Route::Host(json!({"jsonrpc":"2.0","id":frame["id"],"method":"fs/read_text_file",
            "params":{"sessionId":sid,"path":path}}))
    }
}

fn scoped_read(workspace: &Path, path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let path = Path::new(path);
    let relative = if path.is_absolute() { path.strip_prefix("/tmp/work").ok()? } else { path };
    if relative.components().any(|part| !matches!(part, Component::Normal(_))) {
        return None;
    }
    Some(workspace.join(relative))
}

pub(super) async fn bridge(
    host: tokio::io::DuplexStream,
    native_out: tokio::process::ChildStdout,
    mut native_in: tokio::process::ChildStdin,
    workspace: PathBuf,
) -> io::Result<()> {
    use tokio::io::{AsyncWriteExt, BufReader};
    let (host_in, mut host_out) = tokio::io::split(host);
    let mut host_in = BufReader::new(host_in);
    let mut native_out = BufReader::new(native_out);
    let mut control = Control::default();
    let mut host_line = Vec::new();
    let mut native_line = Vec::new();
    loop {
        let route = tokio::select! {
            frame = read_frame(&mut host_in, &mut host_line) => match frame? {
                Some(frame) => control.host(frame), None => break,
            },
            frame = read_frame(&mut native_out, &mut native_line) => match frame? {
                Some(frame) => control.native(frame, &workspace), None => break,
            },
        };
        let (frame, to_host) = match route {
            Route::Host(frame) => (frame, true),
            Route::Native(frame) => (frame, false),
            Route::Discard => continue,
        };
        let mut bytes = serde_json::to_vec(&frame).map_err(io::Error::other)?;
        bytes.push(b'\n');
        if to_host {
            host_out.write_all(&bytes).await?;
            host_out.flush().await?;
        } else {
            native_in.write_all(&bytes).await?;
            native_in.flush().await?;
        }
    }
    Ok(())
}

async fn read_frame(
    reader: &mut (impl tokio::io::AsyncBufRead + Unpin),
    line: &mut Vec<u8>,
) -> io::Result<Option<Value>> {
    use tokio::io::AsyncBufReadExt;
    loop {
        let bytes = reader.fill_buf().await?;
        if bytes.is_empty() {
            return if line.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Incomplete Harn frame"))
            };
        }
        let count = bytes.iter().position(|b| *b == b'\n').map_or(bytes.len(), |end| end + 1);
        if line.len() + count > 1024 * 1024 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Oversized Harn frame"));
        }
        let done = bytes[count - 1] == b'\n';
        line.extend_from_slice(&bytes[..count]);
        reader.consume(count);
        if done {
            let frame: Value = serde_json::from_slice(line)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid Harn frame"))?;
            line.clear();
            if !frame.is_object() || frame.get("params").is_some_and(|params| !params.is_object()) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid Harn frame shape"));
            }
            return Ok(Some(frame));
        }
    }
}

#[cfg(test)]
#[path = "harn_control_tests.rs"]
mod tests;
