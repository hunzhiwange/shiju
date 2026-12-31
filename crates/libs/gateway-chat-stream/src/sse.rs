use std::borrow::Cow;
use std::fmt;

use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

use crate::types::*;

const MAX_RETAINED_BUFFER_CAPACITY: usize = 256 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct GatewaySseFrame {
    pub id: Option<u64>,
    pub data: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BorrowedSseFrame<'a> {
    pub id: Option<u64>,
    pub data: Cow<'a, str>,
}

/// Cursor-based SSE byte buffer that extracts frames in O(1) without per-frame `Vec::drain`
/// shifting, and compacts any partial remainder only once after a chunk's complete frames are
/// consumed.
#[derive(Debug, Default)]
pub struct SseFrameBuffer {
    buf: Vec<u8>,
    cursor: usize,
    scan_pos: usize,
}

impl SseFrameBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn extend_from_slice(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn next_frame_bytes(&mut self) -> Option<&[u8]> {
        if self.cursor >= self.buf.len() {
            return None;
        }
        let search_start = self.scan_pos.max(self.cursor);
        let Some((rel_idx, sep_len)) = sse_separator(&self.buf[search_start..]) else {
            self.scan_pos = self.buf.len().saturating_sub(3).max(self.cursor);
            return None;
        };
        let frame_start = self.cursor;
        let frame_end = search_start + rel_idx;
        let next_cursor = frame_end + sep_len;
        self.cursor = next_cursor;
        self.scan_pos = next_cursor;
        Some(&self.buf[frame_start..frame_end])
    }

    pub fn compact(&mut self) {
        if self.cursor == 0 {
            return;
        }
        if self.cursor >= self.buf.len() {
            self.buf.clear();
            if self.buf.capacity() > MAX_RETAINED_BUFFER_CAPACITY {
                self.buf.shrink_to(MAX_RETAINED_BUFFER_CAPACITY);
            }
            self.cursor = 0;
            self.scan_pos = 0;
            return;
        }
        let remaining = self.buf.len() - self.cursor;
        self.buf.copy_within(self.cursor.., 0);
        self.buf.truncate(remaining);
        self.scan_pos = self.scan_pos.saturating_sub(self.cursor).min(remaining);
        self.cursor = 0;
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.cursor >= self.buf.len()
    }
}

pub fn parse_stream_event(payload: serde_json::Value) -> GatewayChatStreamEvent {
    match payload.get("type").and_then(serde_json::Value::as_str).unwrap_or_default() {
        "chat.delta" => GatewayChatStreamEvent::Delta(
            payload
                .get("delta")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
        ),
        "chat.done" => GatewayChatStreamEvent::Done {
            finish_reason: payload
                .get("finish_reason")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned),
            usage: payload.get("usage").cloned(),
            message_id: payload
                .get("message_id")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned),
            parent_message_id: payload
                .get("parent_message_id")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned),
        },
        "chat.error" => GatewayChatStreamEvent::Error(
            payload
                .get("error")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("gateway stream failed")
                .to_string(),
        ),
        _ => GatewayChatStreamEvent::Other(payload),
    }
}

/// Parses a JSON SSE payload directly into `GatewayChatStreamEvent`, avoiding intermediate
/// `serde_json::Value` DOM construction for high-frequency `chat.delta`, `chat.done`, and
/// `chat.error` frames while falling back seamlessly to `GatewayChatStreamEvent::Other(Value)`
/// for all other event kinds.
pub fn parse_stream_event_str(raw: &str) -> Result<GatewayChatStreamEvent, String> {
    let mut deserializer = serde_json::Deserializer::from_str(raw);
    let event = StreamEventSeed.deserialize(&mut deserializer).map_err(|err| err.to_string())?;
    deserializer.end().map_err(|err| err.to_string())?;
    Ok(event)
}

enum FastEventType {
    Delta,
    Done,
    Error,
    Other(String),
    NonString(Value),
}

impl FastEventType {
    fn into_value(self) -> Value {
        match self {
            Self::Delta => Value::String("chat.delta".to_string()),
            Self::Done => Value::String("chat.done".to_string()),
            Self::Error => Value::String("chat.error".to_string()),
            Self::Other(text) => Value::String(text),
            Self::NonString(value) => value,
        }
    }

    fn is_known_fast_kind(&self) -> bool {
        matches!(self, Self::Delta | Self::Done | Self::Error)
    }
}

struct FastEventTypeSeed;

impl<'de> DeserializeSeed<'de> for FastEventTypeSeed {
    type Value = FastEventType;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct FastEventTypeVisitor;

        impl<'de> Visitor<'de> for FastEventTypeVisitor {
            type Value = FastEventType;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("any valid JSON value")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(match v {
                    "chat.delta" => FastEventType::Delta,
                    "chat.done" => FastEventType::Done,
                    "chat.error" => FastEventType::Error,
                    other => FastEventType::Other(other.to_string()),
                })
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(match v.as_str() {
                    "chat.delta" => FastEventType::Delta,
                    "chat.done" => FastEventType::Done,
                    "chat.error" => FastEventType::Error,
                    _ => FastEventType::Other(v),
                })
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(FastEventType::NonString(Value::Bool(v)))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(FastEventType::NonString(Value::Number(v.into())))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(FastEventType::NonString(Value::Number(v.into())))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(FastEventType::NonString(Number::from_f64(v).map_or(Value::Null, Value::Number)))
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(FastEventType::NonString(Value::Null))
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(FastEventType::NonString(Value::Null))
            }

            fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                FastEventTypeSeed.deserialize(deserializer)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut vec = Vec::new();
                while let Some(elem) = seq.next_element::<Value>()? {
                    vec.push(elem);
                }
                Ok(FastEventType::NonString(Value::Array(vec)))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut obj = Map::new();
                while let Some((k, v)) = map.next_entry::<String, Value>()? {
                    obj.insert(k, v);
                }
                Ok(FastEventType::NonString(Value::Object(obj)))
            }
        }

        deserializer.deserialize_any(FastEventTypeVisitor)
    }
}

struct BorrowedKey<'de>(Cow<'de, str>);

impl<'de> serde::Deserialize<'de> for BorrowedKey<'de> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct BorrowedKeyVisitor;

        impl<'de> Visitor<'de> for BorrowedKeyVisitor {
            type Value = BorrowedKey<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object key")
            }

            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E> {
                Ok(BorrowedKey(Cow::Borrowed(v)))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(BorrowedKey(Cow::Owned(v.to_string())))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(BorrowedKey(Cow::Owned(v)))
            }
        }

        deserializer.deserialize_str(BorrowedKeyVisitor)
    }
}

struct StreamEventSeed;

impl<'de> DeserializeSeed<'de> for StreamEventSeed {
    type Value = GatewayChatStreamEvent;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct StreamEventVisitor;

        impl<'de> Visitor<'de> for StreamEventVisitor {
            type Value = GatewayChatStreamEvent;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a gateway chat stream JSON value")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(Value::Bool(v)))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(Value::Number(v.into())))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(Value::Number(v.into())))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(
                    Number::from_f64(v).map_or(Value::Null, Value::Number),
                ))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(Value::String(v.to_string())))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(Value::String(v)))
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(Value::Null))
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(GatewayChatStreamEvent::Other(Value::Null))
            }

            fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                StreamEventSeed.deserialize(deserializer)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut vec = Vec::new();
                while let Some(elem) = seq.next_element::<Value>()? {
                    vec.push(elem);
                }
                Ok(GatewayChatStreamEvent::Other(Value::Array(vec)))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut event_type: Option<FastEventType> = None;
                let mut delta: Option<Value> = None;
                let mut error: Option<Value> = None;
                let mut finish_reason: Option<Value> = None;
                let mut usage: Option<Value> = None;
                let mut message_id: Option<Value> = None;
                let mut parent_message_id: Option<Value> = None;
                let mut fallback_map: Option<Map<String, Value>> = None;

                while let Some(BorrowedKey(key)) = map.next_key::<BorrowedKey<'de>>()? {
                    if let Some(obj) = fallback_map.as_mut() {
                        let value = map.next_value::<Value>()?;
                        obj.insert(key.into_owned(), value);
                        continue;
                    }

                    match key.as_ref() {
                        "type" => {
                            event_type = Some(map.next_value_seed(FastEventTypeSeed)?);
                        }
                        "delta" => {
                            if matches!(
                                event_type,
                                Some(FastEventType::Done | FastEventType::Error)
                            ) {
                                let _ = map.next_value::<IgnoredAny>()?;
                            } else {
                                delta = Some(map.next_value::<Value>()?);
                            }
                        }
                        "error" => {
                            if matches!(
                                event_type,
                                Some(FastEventType::Delta | FastEventType::Done)
                            ) {
                                let _ = map.next_value::<IgnoredAny>()?;
                            } else {
                                error = Some(map.next_value::<Value>()?);
                            }
                        }
                        "finish_reason" => {
                            if matches!(
                                event_type,
                                Some(FastEventType::Delta | FastEventType::Error)
                            ) {
                                let _ = map.next_value::<IgnoredAny>()?;
                            } else {
                                finish_reason = Some(map.next_value::<Value>()?);
                            }
                        }
                        "usage" => {
                            if matches!(
                                event_type,
                                Some(FastEventType::Delta | FastEventType::Error)
                            ) {
                                let _ = map.next_value::<IgnoredAny>()?;
                            } else {
                                usage = Some(map.next_value::<Value>()?);
                            }
                        }
                        "message_id" => {
                            if matches!(
                                event_type,
                                Some(FastEventType::Delta | FastEventType::Error)
                            ) {
                                let _ = map.next_value::<IgnoredAny>()?;
                            } else {
                                message_id = Some(map.next_value::<Value>()?);
                            }
                        }
                        "parent_message_id" => {
                            if matches!(
                                event_type,
                                Some(FastEventType::Delta | FastEventType::Error)
                            ) {
                                let _ = map.next_value::<IgnoredAny>()?;
                            } else {
                                parent_message_id = Some(map.next_value::<Value>()?);
                            }
                        }
                        _ => {
                            if event_type.as_ref().is_some_and(FastEventType::is_known_fast_kind) {
                                let _ = map.next_value::<IgnoredAny>()?;
                            } else {
                                let mut obj = materialize_map(
                                    event_type.take(),
                                    delta.take(),
                                    error.take(),
                                    finish_reason.take(),
                                    usage.take(),
                                    message_id.take(),
                                    parent_message_id.take(),
                                );
                                let value = map.next_value::<Value>()?;
                                obj.insert(key.into_owned(), value);
                                fallback_map = Some(obj);
                            }
                        }
                    }
                }

                if let Some(obj) = fallback_map {
                    return Ok(parse_stream_event(Value::Object(obj)));
                }

                match event_type {
                    Some(FastEventType::Delta) => {
                        Ok(GatewayChatStreamEvent::Delta(take_string(delta).unwrap_or_default()))
                    }
                    Some(FastEventType::Done) => Ok(GatewayChatStreamEvent::Done {
                        finish_reason: take_string(finish_reason),
                        usage,
                        message_id: take_string(message_id),
                        parent_message_id: take_string(parent_message_id),
                    }),
                    Some(FastEventType::Error) => Ok(GatewayChatStreamEvent::Error(
                        take_string(error).unwrap_or_else(|| "gateway stream failed".to_string()),
                    )),
                    other => {
                        let obj = materialize_map(
                            other,
                            delta,
                            error,
                            finish_reason,
                            usage,
                            message_id,
                            parent_message_id,
                        );
                        Ok(GatewayChatStreamEvent::Other(Value::Object(obj)))
                    }
                }
            }
        }

        deserializer.deserialize_any(StreamEventVisitor)
    }
}

fn take_string(value: Option<Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => Some(text),
        _ => None,
    }
}

fn materialize_map(
    event_type: Option<FastEventType>,
    delta: Option<Value>,
    error: Option<Value>,
    finish_reason: Option<Value>,
    usage: Option<Value>,
    message_id: Option<Value>,
    parent_message_id: Option<Value>,
) -> Map<String, Value> {
    let mut obj = Map::new();
    if let Some(event_type) = event_type {
        obj.insert("type".to_string(), event_type.into_value());
    }
    if let Some(value) = delta {
        obj.insert("delta".to_string(), value);
    }
    if let Some(value) = error {
        obj.insert("error".to_string(), value);
    }
    if let Some(value) = finish_reason {
        obj.insert("finish_reason".to_string(), value);
    }
    if let Some(value) = usage {
        obj.insert("usage".to_string(), value);
    }
    if let Some(value) = message_id {
        obj.insert("message_id".to_string(), value);
    }
    if let Some(value) = parent_message_id {
        obj.insert("parent_message_id".to_string(), value);
    }
    obj
}

pub fn take_next_sse_event(buffer: &mut String) -> Option<String> {
    let (idx, sep_len) = sse_separator(buffer.as_bytes())?;
    let frame = buffer[..idx].to_string();
    buffer.drain(..idx + sep_len);
    Some(frame)
}

#[cfg(test)]
pub(crate) fn take_next_sse_bytes(buffer: &mut Vec<u8>) -> Option<String> {
    let (idx, sep_len) = sse_separator(buffer)?;
    let frame = String::from_utf8_lossy(&buffer[..idx]).into_owned();
    buffer.drain(..idx + sep_len);
    Some(frame)
}

fn sse_separator(buffer: &[u8]) -> Option<(usize, usize)> {
    let mut index = 0;
    let len = buffer.len();
    while index < len {
        let byte = buffer[index];
        if byte == b'\n' {
            if index + 1 < len && buffer[index + 1] == b'\n' {
                return Some((index, 2));
            }
        } else if byte == b'\r'
            && index + 3 < len
            && buffer[index + 1] == b'\n'
            && buffer[index + 2] == b'\r'
            && buffer[index + 3] == b'\n'
        {
            return Some((index, 4));
        }
        index += 1;
    }
    None
}

pub(crate) fn extract_sse_data(frame: &str) -> Cow<'_, str> {
    let mut first: Option<&str> = None;
    let mut owned: Option<String> = None;
    for raw_line in frame.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(value) = line.strip_prefix("data:") {
            let piece = value.trim_start();
            if let Some(buf) = owned.as_mut() {
                buf.push('\n');
                buf.push_str(piece);
            } else if let Some(prev) = first {
                let mut buf = String::with_capacity(prev.len() + 1 + piece.len());
                buf.push_str(prev);
                buf.push('\n');
                buf.push_str(piece);
                owned = Some(buf);
            } else {
                first = Some(piece);
            }
        }
    }
    match owned {
        Some(buf) => Cow::Owned(buf),
        None => Cow::Borrowed(first.unwrap_or("")),
    }
}

pub(crate) fn parse_sse_frame_borrowed(
    frame: &str,
) -> Result<Option<BorrowedSseFrame<'_>>, String> {
    let mut id = None;
    let mut first: Option<&str> = None;
    let mut owned: Option<String> = None;

    for raw_line in frame.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(value) = line.strip_prefix("id:") {
            id =
                Some(value.trim().parse::<u64>().map_err(|_| {
                    "gateway stream SSE id must be a non-negative integer".to_string()
                }));
        } else if let Some(value) = line.strip_prefix("data:") {
            let piece = value.trim_start();
            if let Some(buf) = owned.as_mut() {
                buf.push('\n');
                buf.push_str(piece);
            } else if let Some(prev) = first {
                let mut buf = String::with_capacity(prev.len() + 1 + piece.len());
                buf.push_str(prev);
                buf.push('\n');
                buf.push_str(piece);
                owned = Some(buf);
            } else {
                first = Some(piece);
            }
        }
    }

    let data = match owned {
        Some(buf) => Cow::Owned(buf),
        None => Cow::Borrowed(first.unwrap_or("")),
    };
    if data.is_empty() {
        return Ok(None);
    }
    Ok(Some(BorrowedSseFrame { id: id.transpose()?, data }))
}

pub fn parse_sse_frame(frame: &str) -> Result<Option<GatewaySseFrame>, String> {
    Ok(parse_sse_frame_borrowed(frame)?
        .map(|frame| GatewaySseFrame { id: frame.id, data: frame.data.into_owned() }))
}

pub(crate) fn required_event_id(id: Option<u64>, resumable: bool) -> Result<u64, String> {
    match (id, resumable) {
        (Some(id), _) => Ok(id),
        (None, true) => Err("gateway resumable stream event is missing SSE id".to_string()),
        (None, false) => Ok(0),
    }
}

pub(crate) fn event_name(event: &GatewayChatStreamEvent) -> &'static str {
    match event {
        GatewayChatStreamEvent::Delta(_) => "chat.delta",
        GatewayChatStreamEvent::Done { .. } => "chat.done",
        GatewayChatStreamEvent::Error(_) => "chat.error",
        GatewayChatStreamEvent::Other(_) => "other",
    }
}

pub(crate) fn is_terminal_stream_event(event: &GatewayChatStreamEvent) -> bool {
    matches!(event, GatewayChatStreamEvent::Done { .. } | GatewayChatStreamEvent::Error(_))
}
