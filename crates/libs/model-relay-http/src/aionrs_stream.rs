use axum::body::{Body, Bytes};
use futures_util::StreamExt;
use model_protocol::responses_chat_stream;
#[cfg(test)]
use model_protocol::sse_framing::Lines;
use std::io;

const MAX_SSE_LINE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum InlineFastPhase {
    #[default]
    Detecting,
    ReasoningOrTrailingSep,
    PlainText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FastPathDecision {
    SlowPath,
    Passthrough,
    PassthroughAndSettle,
}

#[derive(Default)]
pub(super) struct AionrsStreamNormalizer {
    pending: Vec<u8>,
    started: bool,
    state: responses_chat_stream::State,
    phase: InlineFastPhase,
}

impl AionrsStreamNormalizer {
    fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<String, io::Error> {
        let mut output = String::with_capacity(bytes.len());
        for fragment in bytes.split_inclusive(|byte| *byte == b'\n') {
            if fragment.len() > MAX_SSE_LINE_BYTES.saturating_sub(self.pending.len()) {
                return Err(io::Error::other("invalid aionrs upstream SSE framing"));
            }
            if self.pending.is_empty() && fragment.last() == Some(&b'\n') {
                self.process_raw_line(fragment, &mut output)?;
            } else {
                self.pending.extend_from_slice(fragment);
                if fragment.last() != Some(&b'\n') {
                    continue;
                }
                let raw = std::mem::take(&mut self.pending);
                let result = self.process_raw_line(&raw, &mut output);
                self.pending = raw;
                self.pending.clear();
                result?;
            }
        }
        Ok(output)
    }

    fn process_raw_line(&mut self, raw: &[u8], output: &mut String) -> Result<(), io::Error> {
        let line = std::str::from_utf8(raw)
            .map_err(|_| io::Error::other("invalid aionrs upstream SSE framing"))?;
        let line = line.strip_suffix('\n').unwrap_or(line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = if !self.started { line.strip_prefix('\u{feff}').unwrap_or(line) } else { line };
        if line.contains('\r') {
            return Err(io::Error::other("invalid aionrs upstream SSE framing"));
        }
        self.started = true;

        if let Some(payload) = line.strip_prefix("data:").map(str::trim)
            && !payload.is_empty()
            && payload != "[DONE]"
        {
            match classify_fast_path(payload, self.phase) {
                FastPathDecision::Passthrough => {
                    output.push_str("data: ");
                    output.push_str(payload);
                    output.push('\n');
                    return Ok(());
                }
                FastPathDecision::PassthroughAndSettle => {
                    let _ = self.state.inline_think.push("a");
                    self.phase = InlineFastPhase::PlainText;
                    output.push_str("data: ");
                    output.push_str(payload);
                    output.push('\n');
                    return Ok(());
                }
                FastPathDecision::SlowPath => {}
            }

            let mut chunk: serde_json::Value = serde_json::from_str(payload)?;
            if chunk.get("choices").is_some() {
                model_protocol::inline_think::normalize(&mut self.state.inline_think, &mut chunk)
                    .map_err(|_| io::Error::other("invalid aionrs Chat stream delta"))?;
                let (has_plain, has_reasoning) = chunk
                    .get("choices")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|choices| choices.first())
                    .and_then(|choice| choice.get("delta"))
                    .and_then(serde_json::Value::as_object)
                    .map(|delta| {
                        let plain = delta
                            .get("content")
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(|s| !s.is_empty());
                        let reasoning = delta
                            .get("reasoning_content")
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(|s| !s.is_empty());
                        (plain, reasoning)
                    })
                    .unwrap_or((false, false));

                if has_plain && !self.state.inline_think.has_pending_content() {
                    self.phase = InlineFastPhase::PlainText;
                } else if has_reasoning
                    || self.state.inline_think.has_pending_content()
                    || payload.contains("<think")
                {
                    self.phase = InlineFastPhase::ReasoningOrTrailingSep;
                }
            }
            output.push_str("data: ");
            output.push_str(&chunk.to_string());
        } else {
            output.push_str(line);
        }
        output.push('\n');
        Ok(())
    }
}

pub(super) fn separate_inline_reasoning(body: Body) -> Body {
    Body::from_stream(futures_util::stream::unfold(
        (body.into_data_stream(), AionrsStreamNormalizer::default(), false),
        |(mut stream, mut normalizer, stopped)| async move {
            if stopped {
                return None;
            }
            loop {
                let next = stream.next().await;
                let eof = next.is_none();
                let result = match next {
                    Some(Ok(chunk)) => normalizer.push(&chunk),
                    Some(Err(_)) => Err(io::Error::other("aionrs upstream SSE read failed")),
                    None if normalizer.is_empty() => return None,
                    None => normalizer.push(b"\n"),
                };
                match result {
                    Ok(chunk) if chunk.is_empty() && !eof => continue,
                    Ok(chunk) => {
                        return Some((Ok(Bytes::from(chunk)), (stream, normalizer, eof)));
                    }
                    Err(error) => return Some((Err(error), (stream, normalizer, true))),
                }
            }
        },
    ))
}

fn classify_fast_path(payload: &str, phase: InlineFastPhase) -> FastPathDecision {
    if phase == InlineFastPhase::ReasoningOrTrailingSep {
        return FastPathDecision::SlowPath;
    }
    if payload.contains("<think")
        || payload.contains("</think")
        || payload.contains("\\u003c")
        || payload.contains("\\u003C")
        || payload.contains("reasoning")
        || payload.contains("tool_calls")
    {
        return FastPathDecision::SlowPath;
    }

    let Some(scan) = scan_plain_chat_chunk(payload) else {
        return FastPathDecision::SlowPath;
    };

    if !scan.has_choices {
        return FastPathDecision::Passthrough;
    }
    if phase == InlineFastPhase::PlainText {
        return FastPathDecision::Passthrough;
    }
    if scan.confirms_plain_text {
        FastPathDecision::PassthroughAndSettle
    } else {
        FastPathDecision::SlowPath
    }
}

struct PlainChunkScan {
    has_choices: bool,
    confirms_plain_text: bool,
}

/// Zero-allocation strict JSON scanner for standard OpenAI Chat SSE chunks.
/// Returns `None` on any syntax error or non-trivial structure so the caller falls back
/// to full `serde_json::Value` normalization.
fn scan_plain_chat_chunk(payload: &str) -> Option<PlainChunkScan> {
    let mut cursor = JsonScanner::new(payload.as_bytes());
    cursor.skip_ws();
    if !cursor.eat(b'{') {
        return None;
    }
    let mut has_choices = false;
    let mut confirms_plain_text = false;
    cursor.skip_ws();
    if !cursor.eat(b'}') {
        loop {
            cursor.skip_ws();
            let key = cursor.read_plain_string()?;
            cursor.skip_ws();
            if !cursor.eat(b':') {
                return None;
            }
            cursor.skip_ws();
            if key == "choices" {
                has_choices = true;
                confirms_plain_text = cursor.scan_choices()?;
            } else {
                cursor.skip_value()?;
            }
            cursor.skip_ws();
            if cursor.eat(b',') {
                continue;
            }
            if cursor.eat(b'}') {
                break;
            }
            return None;
        }
    }
    cursor.skip_ws();
    if !cursor.is_eof() {
        return None;
    }
    Some(PlainChunkScan { has_choices, confirms_plain_text })
}

struct JsonScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonScanner<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Reads a JSON string and returns its raw unescaped interior only if it contains no escapes.
    fn read_plain_string(&mut self) -> Option<&'a str> {
        let raw = self.read_raw_string()?;
        (!raw.as_bytes().contains(&b'\\')).then_some(raw)
    }

    /// Reads and validates a JSON string, returning the raw slice between quotes.
    fn read_raw_string(&mut self) -> Option<&'a str> {
        if !self.eat(b'"') {
            return None;
        }
        let start = self.pos;
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    let end = self.pos;
                    self.pos += 1;
                    return std::str::from_utf8(&self.bytes[start..end]).ok();
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = self.peek()?;
                    match esc {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => self.pos += 1,
                        b'u' => {
                            self.pos += 1;
                            if self.pos + 4 > self.bytes.len()
                                || !self.bytes[self.pos..self.pos + 4]
                                    .iter()
                                    .all(u8::is_ascii_hexdigit)
                            {
                                return None;
                            }
                            self.pos += 4;
                        }
                        _ => return None,
                    }
                }
                0x00..=0x1F => return None,
                _ => self.pos += 1,
            }
        }
        None
    }

    fn skip_value(&mut self) -> Option<()> {
        self.skip_ws();
        match self.peek()? {
            b'"' => {
                self.read_raw_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                self.skip_ws();
                if self.eat(b'}') {
                    return Some(());
                }
                loop {
                    self.skip_ws();
                    self.read_raw_string()?;
                    self.skip_ws();
                    if !self.eat(b':') {
                        return None;
                    }
                    self.skip_value()?;
                    self.skip_ws();
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b'}').then_some(());
                }
            }
            b'[' => {
                self.pos += 1;
                self.skip_ws();
                if self.eat(b']') {
                    return Some(());
                }
                loop {
                    self.skip_value()?;
                    self.skip_ws();
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b']').then_some(());
                }
            }
            b't' => self.eat_literal(b"true").then_some(()),
            b'f' => self.eat_literal(b"false").then_some(()),
            b'n' => self.eat_literal(b"null").then_some(()),
            b'-' | b'0'..=b'9' => self.skip_number(),
            _ => None,
        }
    }

    fn eat_literal(&mut self, lit: &[u8]) -> bool {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    fn skip_number(&mut self) -> Option<()> {
        let start = self.pos;
        let _ = self.eat(b'-');
        match self.peek()? {
            b'0' => self.pos += 1,
            b'1'..=b'9' => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return None,
        }
        if self.eat(b'.') {
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        (self.pos > start).then_some(())
    }

    /// Scans `choices` array: allows empty or single choice with `index == 0` and string/absent `content`.
    /// Returns `Ok(confirms_plain_text)` via `Option<bool>`.
    fn scan_choices(&mut self) -> Option<bool> {
        if !self.eat(b'[') {
            return None;
        }
        self.skip_ws();
        if self.eat(b']') {
            return Some(false);
        }
        if !self.eat(b'{') {
            return None;
        }
        let mut saw_zero_index = false;
        let mut saw_delta = false;
        let mut confirms_plain_text = false;
        self.skip_ws();
        if !self.eat(b'}') {
            loop {
                self.skip_ws();
                let key = self.read_plain_string()?;
                self.skip_ws();
                if !self.eat(b':') {
                    return None;
                }
                self.skip_ws();
                match key {
                    "index" => {
                        let start = self.pos;
                        self.skip_number()?;
                        if &self.bytes[start..self.pos] != b"0" {
                            return None;
                        }
                        saw_zero_index = true;
                    }
                    "delta" => {
                        confirms_plain_text = self.scan_delta()?;
                        saw_delta = true;
                    }
                    _ => {
                        self.skip_value()?;
                    }
                }
                self.skip_ws();
                if self.eat(b',') {
                    continue;
                }
                if self.eat(b'}') {
                    break;
                }
                return None;
            }
        }
        self.skip_ws();
        // Reject > 1 choices so slow path produces the exact error.
        if !self.eat(b']') || !saw_zero_index || !saw_delta {
            return None;
        }
        Some(confirms_plain_text)
    }

    fn scan_delta(&mut self) -> Option<bool> {
        if !self.eat(b'{') {
            return None;
        }
        let mut confirms_plain_text = false;
        self.skip_ws();
        if self.eat(b'}') {
            return Some(false);
        }
        loop {
            self.skip_ws();
            let key = self.read_plain_string()?;
            self.skip_ws();
            if !self.eat(b':') {
                return None;
            }
            self.skip_ws();
            if key == "content" {
                // Only string content is eligible for zero-DOM passthrough; `null` gets rewritten to `""`.
                if self.peek() != Some(b'"') {
                    return None;
                }
                let raw = self.read_raw_string()?;
                let trimmed = raw.trim_start();
                if let Some(first) = trimmed.as_bytes().first().copied()
                    && first != b'<'
                    && first != b'\\'
                {
                    confirms_plain_text = true;
                }
            } else {
                self.skip_value()?;
            }
            self.skip_ws();
            if self.eat(b',') {
                continue;
            }
            if self.eat(b'}') {
                break;
            }
            return None;
        }
        Some(confirms_plain_text)
    }
}

#[cfg(test)]
fn normalize(
    lines: &mut Lines,
    state: &mut responses_chat_stream::State,
    bytes: &[u8],
) -> Result<String, io::Error> {
    let mut output = String::new();
    let lines = lines
        .push(bytes, MAX_SSE_LINE_BYTES)
        .map_err(|_| io::Error::other("invalid aionrs upstream SSE framing"))?;
    for line in lines {
        if let Some(payload) = line.strip_prefix("data:").map(str::trim)
            && !payload.is_empty()
            && payload != "[DONE]"
        {
            let mut chunk: serde_json::Value = serde_json::from_str(payload)?;
            if chunk.get("choices").is_some() {
                model_protocol::inline_think::normalize(&mut state.inline_think, &mut chunk)
                    .map_err(|_| io::Error::other("invalid aionrs Chat stream delta"))?;
            }
            output.push_str("data: ");
            output.push_str(&chunk.to_string());
        } else {
            output.push_str(&line);
        }
        output.push('\n');
    }
    Ok(output)
}

#[cfg(test)]
#[path = "aionrs_stream_tests.rs"]
mod tests;
