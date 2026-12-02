//! Bounded stock Corust handshake reader for the offline Windows diagnostic.
use std::io;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};

pub async fn initialize_reply(stdout: impl AsyncRead + Unpin) -> io::Result<serde_json::Value> {
    // Bound the whole handshake, including notifications, rather than each line.
    let mut stdout = BufReader::new(stdout.take(64 * 1024));
    for _ in 0..64 {
        let mut frame = Vec::new();
        stdout.read_until(b'\n', &mut frame).await?;
        if !frame.ends_with(b"\n") {
            return Err(invalid("missing or oversized Corust ACP frame"));
        }
        let reply: serde_json::Value =
            serde_json::from_slice(&frame).map_err(|_| invalid("invalid Corust ACP JSON"))?;
        if reply["jsonrpc"] != "2.0" {
            return Err(invalid("invalid Corust JSON-RPC version"));
        }
        if reply.get("id").is_none()
            && reply["method"].is_string()
            && reply.get("result").is_none()
            && reply.get("error").is_none()
        {
            continue;
        }
        if reply["id"].as_u64() != Some(1)
            || reply.get("method").is_some()
            || reply.get("error").is_some()
            || reply["result"]["protocolVersion"].as_u64() != Some(1)
        {
            return Err(invalid("Corust initialize did not return the requested protocol"));
        }
        return Ok(reply);
    }
    Err(invalid("too many Corust notifications before initialize"))
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
#[path = "corust_windows_protocol_tests.rs"]
mod tests;
