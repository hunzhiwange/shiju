use super::*;

#[cfg(test)]
#[path = "message_io_diagnostic_tests.rs"]
mod diagnostic_tests;

fn diagnostic_stage(value: &Value) -> Option<&'static str> {
    match value.get("method").and_then(Value::as_str) {
        Some("initialize") => Some("initialize_request"),
        Some("session/new") => Some("session_new_request"),
        Some("session/prompt") => Some("session_prompt_request"),
        Some(_) => None,
        None if value.get("error").is_some() => Some("error_response"),
        None => {
            let result = &value["result"];
            if result.get("protocolVersion").is_some() {
                Some("initialize_response")
            } else if result.get("sessionId").is_some() {
                Some("session_response")
            } else if result.get("stopReason").is_some() {
                Some("session_prompt_response")
            } else {
                None
            }
        }
    }
}

impl AcpClient {
    pub(super) fn make_message_tap(&self, direction: AcpMessageDirection) -> MessageTap {
        MessageTap::new(direction, self.on_acp_message.clone(), self.on_acp_output_message.clone())
    }
}

impl MessageTap {
    pub(super) fn new(
        direction: AcpMessageDirection,
        on_message: Option<AcpMessageCallback>,
        on_output_message: Option<AcpMessageCallback>,
    ) -> Self {
        Self { direction, on_message, on_output_message, buffer: Vec::new() }
    }

    fn consume(&mut self, bytes: &[u8]) {
        if self.on_message.is_none() && self.on_output_message.is_none() {
            return;
        }
        self.buffer.extend_from_slice(bytes);
        while let Some(newline_idx) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let mut line = self.buffer.drain(..=newline_idx).collect::<Vec<_>>();
            while matches!(line.last(), Some(b'\n' | b'\r')) {
                let _ = line.pop();
            }
            if line.is_empty() {
                continue;
            }
            self.dispatch_line(&line);
        }
    }

    fn dispatch_line(&self, line: &[u8]) {
        let Ok(value) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if !is_acp_json_rpc_message(&value) {
            return;
        }
        if let Some(stage) = diagnostic_stage(&value) {
            tracing::debug!(
                target: "vw_acp::protocol_boundary",
                direction = ?self.direction,
                stage,
                "ACP protocol boundary"
            );
        }
        if let Some(callback) = &self.on_output_message
            && let Ok(message) = serde_json::from_value::<AcpJsonRpcMessage>(value.clone())
        {
            callback(self.direction, message);
        }
        if let Some(callback) = &self.on_message
            && let Ok(message) = serde_json::from_value::<AcpJsonRpcMessage>(value)
        {
            callback(self.direction, message);
        }
    }
}

impl<R> TappedReader<R> {
    pub(super) fn new(inner: R, tap: MessageTap) -> Self {
        Self { inner, tap }
    }
}

impl<W> TappedWriter<W> {
    pub(super) fn new(inner: W, tap: MessageTap) -> Self {
        Self { inner, tap }
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for TappedReader<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let filled_before = buf.filled().len();
        match Pin::new(&mut self.inner).poll_read(cx, buf) {
            Poll::Ready(Ok(())) => {
                let filled_after = buf.filled().len();
                if filled_after > filled_before {
                    self.tap.consume(&buf.filled()[filled_before..filled_after]);
                }
                Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}

impl<W: AsyncWrite + Unpin> AsyncWrite for TappedWriter<W> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match Pin::new(&mut self.inner).poll_write(cx, buf) {
            Poll::Ready(Ok(written)) => {
                if written > 0 {
                    self.tap.consume(&buf[..written]);
                }
                Poll::Ready(Ok(written))
            }
            other => other,
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
