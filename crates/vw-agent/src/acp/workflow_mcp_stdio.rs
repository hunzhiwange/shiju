//! Stdio transport for the scheduler's private loopback MCP service.
use std::net::{Ipv4Addr, SocketAddrV4};

use acp_client::{WORKFLOW_MCP_TOKEN_ENV, WORKFLOW_MCP_URL_ENV};
use anyhow::{Context, Result, anyhow, ensure};
use reqwest::{StatusCode, header};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

const FRAME_LIMIT: usize = 16 * 1024;

pub async fn run_workflow_mcp_stdio(
    input: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
) -> Result<()> {
    let endpoint = std::env::var(WORKFLOW_MCP_URL_ENV).context("Missing workflow MCP endpoint")?;
    let address = endpoint
        .strip_prefix("http://")
        .and_then(|endpoint| endpoint.strip_suffix("/mcp"))
        .and_then(|address| address.parse::<SocketAddrV4>().ok())
        .filter(|address| *address.ip() == Ipv4Addr::LOCALHOST && address.port() != 0)
        .ok_or_else(|| anyhow!("Invalid workflow MCP endpoint"))?;
    let endpoint = format!("http://{address}/mcp");
    let token = std::env::var(WORKFLOW_MCP_TOKEN_ENV).context("Missing workflow MCP credential")?;
    ensure!(
        token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "Invalid workflow MCP credential"
    );
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut input = BufReader::new(input);
    let mut frame = Vec::new();
    loop {
        let read =
            (&mut input).take((FRAME_LIMIT + 1) as u64).read_until(b'\n', &mut frame).await?;
        if read == 0 {
            return Ok(());
        }
        ensure!(frame.len() <= FRAME_LIMIT, "Workflow MCP frame is too large");
        let response = client
            .post(&endpoint)
            .bearer_auth(&token)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream")
            .body(std::mem::take(&mut frame))
            .send()
            .await
            .map_err(|_| anyhow!("Workflow MCP connection ended"))?;
        if response.status() != StatusCode::ACCEPTED {
            ensure!(response.status().is_success(), "Workflow MCP request was rejected");
            let body = response
                .bytes()
                .await
                .map_err(|_| anyhow!("Workflow MCP response was interrupted"))?;
            output.write_all(&body).await?;
            output.write_all(b"\n").await?;
            output.flush().await?;
        }
    }
}
