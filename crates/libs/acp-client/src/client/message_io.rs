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
        let mut tap = MessageTap::new(
            direction,
            self.on_acp_message.clone(),
            self.on_acp_output_message.clone(),
        );
        tap.config_order = Some(self.actor_state.lock().config_order.clone());
        tap
    }
}

const MAX_RETAINED_TAP_BUFFER_CAPACITY: usize = 64 * 1024;
const SHRUNK_TAP_BUFFER_CAPACITY: usize = 16 * 1024;

fn strip_jsonrpc_version(mut value: Value) -> Option<Value> {
    let Value::Object(map) = &mut value else {
        return None;
    };
    match map.remove("jsonrpc") {
        Some(Value::String(version)) if version == "2.0" => Some(value),
        _ => None,
    }
}

impl MessageTap {
    pub(super) fn new(
        direction: AcpMessageDirection,
        on_message: Option<AcpMessageCallback>,
        on_output_message: Option<AcpMessageCallback>,
    ) -> Self {
        Self { config_order: None, direction, on_message, on_output_message, buffer: Vec::new() }
    }

    pub(super) fn consume(&mut self, bytes: &[u8]) {
        if self.on_message.is_none()
            && self.on_output_message.is_none()
            && !self.config_order.as_ref().is_some_and(|order| order.lock().active)
        {
            self.buffer.clear();
            return;
        }
        self.buffer.extend_from_slice(bytes);
        let mut read_pos = 0;
        while let Some(rel_newline) = self.buffer[read_pos..].iter().position(|byte| *byte == b'\n')
        {
            let line_end = read_pos + rel_newline;
            let mut line = &self.buffer[read_pos..line_end];
            while matches!(line.last(), Some(b'\r')) {
                line = &line[..line.len() - 1];
            }
            if !line.is_empty() {
                self.dispatch_line(line);
            }
            read_pos = line_end + 1;
        }
        if read_pos == self.buffer.len() {
            self.buffer.clear();
            if self.buffer.capacity() > MAX_RETAINED_TAP_BUFFER_CAPACITY {
                self.buffer.shrink_to(SHRUNK_TAP_BUFFER_CAPACITY);
            }
        } else if read_pos > 0 {
            let remaining = self.buffer.len() - read_pos;
            self.buffer.copy_within(read_pos.., 0);
            self.buffer.truncate(remaining);
        }
    }

    fn dispatch_line(&self, line: &[u8]) {
        let Ok(value) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if !is_acp_json_rpc_message(&value) {
            return;
        }
        if let Some(order) = &self.config_order {
            order.lock().observe(self.direction, &value);
        }
        if let Some(stage) = diagnostic_stage(&value) {
            tracing::debug!(
                target: "vw_acp::protocol_boundary",
                direction = ?self.direction,
                stage,
                "ACP protocol boundary"
            );
        }
        match (&self.on_output_message, &self.on_message) {
            (Some(output_callback), Some(raw_callback)) => {
                if let Some(payload) = strip_jsonrpc_version(value) {
                    output_callback(self.direction, AcpJsonRpcMessage::wrap(payload.clone()));
                    raw_callback(self.direction, AcpJsonRpcMessage::wrap(payload));
                }
            }
            (Some(output_callback), None) => {
                if let Some(payload) = strip_jsonrpc_version(value) {
                    output_callback(self.direction, AcpJsonRpcMessage::wrap(payload));
                }
            }
            (None, Some(raw_callback)) => {
                if let Some(payload) = strip_jsonrpc_version(value) {
                    raw_callback(self.direction, AcpJsonRpcMessage::wrap(payload));
                }
            }
            (None, None) => {}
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

// The SDK wakes response futures and schedules notifications independently.
// Track only the active request ID and the number of older callbacks still queued.
impl ConfigOrder {
    fn observe(&mut self, direction: AcpMessageDirection, frame: &Value) {
        if !self.active || self.replied {
            return;
        }
        match direction {
            AcpMessageDirection::Outbound if frame["method"] == "session/set_config_option" => {
                self.request = frame.get("id").cloned();
            }
            AcpMessageDirection::Inbound
                if frame.get("method").is_none()
                    && self.request.is_some()
                    && frame.get("id") == self.request.as_ref() =>
            {
                self.replied = true;
            }
            AcpMessageDirection::Inbound
                if frame["method"] == "session/update"
                    && frame.get("id").is_none()
                    && frame["params"]["sessionId"] == self.session
                    && frame["params"]["update"]["sessionUpdate"] == "config_option_update"
                    && serde_json::from_value::<acp::SessionNotification>(
                        frame["params"].clone(),
                    )
                    .is_ok() =>
            {
                self.queued_before_reply += 1;
            }
            _ => {}
        }
    }

    pub(super) fn accept_update(&mut self, session: &str) -> bool {
        if self.session != session {
            return true;
        }
        if self.queued_before_reply != 0 {
            self.queued_before_reply -= 1;
            return false;
        }
        if self.active {
            self.newer_update = true;
        }
        true
    }
}
