//! Private Stakpak ACP extension dispatch over the existing offline LPAC stdio.
use serde_json::{Value, json};
use std::{future::Future, io, sync::Arc};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

const METHOD: &str = "_shiju/stakpak/model";
const LIMIT: usize = 4 * 1024 * 1024;

async fn frame(
    reader: &mut (impl tokio::io::AsyncBufRead + Unpin),
    line: &mut Vec<u8>,
) -> io::Result<Option<Vec<u8>>> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if line.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::other("truncated ACP frame"))
            };
        }
        let length = available.iter().position(|b| *b == b'\n').map_or(available.len(), |i| i + 1);
        if line.len() + length > LIMIT {
            return Err(io::Error::other("ACP frame exceeds limit"));
        }
        let complete = available[length - 1] == b'\n';
        line.extend_from_slice(&available[..length]);
        reader.consume(length);
        if complete {
            return Ok(Some(std::mem::take(line)));
        }
    }
}

/// Multiplex one child-owned model request alongside ordinary ACP traffic.
/// `model` must own the bound StakpakStdioRelay; map its status to a fixed error.
/// The caller owns the LPAC process and must cancel it when this future returns.
/// Cancelling the future drops in-flight model work, including response guards.
pub async fn dispatch<HI, HO, CI, CO, F, R>(
    host_input: HI,
    mut host_output: HO,
    child_input: CI,
    child_output: CO,
    model: F,
) -> io::Result<()>
where
    HI: AsyncRead + Unpin,
    HO: AsyncWrite + Unpin,
    CI: AsyncWrite + Unpin,
    CO: AsyncRead + Unpin,
    F: Fn(Value) -> R + Send + Sync,
    R: Future<Output = Result<Value, ()>> + Send,
{
    let model = Arc::new(model);
    let (writes, mut receiver) = mpsc::channel::<Vec<u8>>(8);
    let writer = async move {
        let mut child_input = child_input;
        while let Some(bytes) = receiver.recv().await {
            child_input.write_all(&bytes).await?;
            child_input.flush().await?;
        }
        Ok::<_, io::Error>(())
    };
    let outcome = {
        let route = async {
            let mut host = BufReader::new(host_input);
            let mut child = BufReader::new(child_output);
            let mut host_buffer = Vec::new();
            let mut child_buffer = Vec::new();
            // A boxed future stays local to the launch: no detached request survives
            // a cancelled prompt or a closed stdio pipe.
            let mut work: Option<
                std::pin::Pin<Box<dyn Future<Output = Result<Value, ()>> + Send + '_>>,
            > = None;
            let mut identifier = Value::Null;
            loop {
                tokio::select! {
                    biased;
                    input = frame(&mut host, &mut host_buffer) => {
                        let Some(input) = input? else { return Ok(()) };
                        let parsed: Value = serde_json::from_slice(&input).map_err(|_| io::Error::other("invalid host ACP frame"))?;
                        if parsed.get("method").and_then(Value::as_str) == Some("session/cancel") {
                            work.take();
                            if !identifier.is_null() {
                                writes.send(serde_json::to_vec(&json!({"jsonrpc":"2.0", "id":identifier,
                                    "error":{"code":-32000,"message":"Stakpak model request cancelled"}}))
                                    .map(|mut v| { v.push(b'\n'); v }).unwrap()).await
                                    .map_err(|_| io::Error::other("ACP pipe closed"))?;
                                identifier = Value::Null;
                            }
                            model(json!({"op":"cancel"})).await.map_err(|_| io::Error::other("model cancellation failed"))?;
                        }
                        // This method belongs exclusively to the child->host lane.
                        if parsed.get("method").and_then(Value::as_str) == Some(METHOD) {
                            return Err(io::Error::other("model extension in wrong direction"));
                        }
                        writes.send(input).await.map_err(|_| io::Error::other("ACP pipe closed"))?;
                    }
                    input = frame(&mut child, &mut child_buffer) => {
                        let Some(input) = input? else { return Ok(()) };
                        let parsed: Value = serde_json::from_slice(&input).map_err(|_| io::Error::other("invalid child ACP frame"))?;
                        if parsed.get("method").and_then(Value::as_str) != Some(METHOD) {
                            host_output.write_all(&input).await?;
                            host_output.flush().await?;
                            continue;
                        }
                        let id = parsed.get("id").filter(|v| v.is_string() || v.is_u64()).cloned()
                            .ok_or_else(|| io::Error::other("model extension requires an RPC id"))?;
                        if work.is_some() {
                            return Err(io::Error::other("concurrent model extension requests"));
                        }
                        if parsed.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
                            return Err(io::Error::other("invalid model extension envelope"));
                        }
                        identifier = id;
                        let model = model.clone();
                        let params = parsed.get("params").cloned().ok_or_else(|| io::Error::other("missing model params"))?;
                        work = Some(Box::pin(async move { model(params).await }));
                    }
                    result = async {
                        match &mut work {
                            Some(work) => work.await,
                            None => std::future::pending().await,
                        }
                    } => {
                        work.take();
                        let response = match result {
                            Ok(value) => json!({"jsonrpc":"2.0","id":identifier,"result":value}),
                            Err(()) => json!({"jsonrpc":"2.0","id":identifier,
                                "error":{"code":-32000,"message":"Stakpak model request rejected"}}),
                        };
                        identifier = Value::Null;
                        let mut bytes = serde_json::to_vec(&response).map_err(|_| io::Error::other("model response encoding failed"))?;
                        bytes.push(b'\n');
                        if bytes.len() > LIMIT { return Err(io::Error::other("model response exceeds limit")); }
                        writes.send(bytes).await.map_err(|_| io::Error::other("ACP pipe closed"))?;
                    }
                }
            }
        };
        tokio::pin!(writer, route);
        tokio::select! { result = &mut writer => result, result = &mut route => result }
    };
    // Also closes an idle stream when either ACP side disconnects.
    let _ = model(json!({"op":"cancel"})).await;
    outcome
}

/// Starts only the supplied reviewed candidate, with scratch cwd, no caller
/// environment/workspace/network grants and the existing kill-on-close Job.
#[cfg(windows)]
pub async fn run<F, R, HI, HO>(
    executable: &std::path::Path,
    host_input: HI,
    host_output: HO,
    model: F,
) -> io::Result<()>
where
    HI: AsyncRead + Unpin,
    HO: AsyncWrite + Unpin,
    F: Fn(Value) -> R + Send + Sync,
    R: Future<Output = Result<Value, ()>> + Send,
{
    let mut child =
        crate::isolated_stdio::spawn_isolated_stdio_with_scratch(executable, &["acp".into()])?;
    let input = child.take_stdin().ok_or_else(|| io::Error::other("missing ACP stdin"))?;
    let output = child.take_stdout().ok_or_else(|| io::Error::other("missing ACP stdout"))?;
    let error = child.take_stderr().ok_or_else(|| io::Error::other("missing ACP stderr"))?;
    // Drain and discard native stderr; it may contain sensitive model content.
    let drain = async {
        tokio::io::copy(&mut BufReader::new(error), &mut tokio::io::sink()).await?;
        std::future::pending::<io::Result<()>>().await
    };
    let result = {
        let dispatch = dispatch(host_input, host_output, input, output, model);
        tokio::pin!(drain, dispatch);
        tokio::select! {
            result = &mut dispatch => result,
            result = &mut drain => result,
        }
    };
    let cleanup = child.cancel().await;
    result.and(cleanup)
}

#[cfg(test)]
#[path = "stakpak_windows_tests.rs"]
mod tests;
