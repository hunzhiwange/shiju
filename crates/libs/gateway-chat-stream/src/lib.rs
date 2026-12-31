mod normalize;
mod sse;
mod transport;
mod types;

pub use normalize::{
    decode_collaboration_event, normalize_chat_stream_event, normalize_chat_tool_event,
};
pub use sse::{
    GatewaySseFrame, SseFrameBuffer, parse_sse_frame, parse_stream_event, parse_stream_event_str,
    take_next_sse_event,
};
pub use transport::{
    apply_stream_resume, stream_chat, stream_chat_resumable, stream_chat_resumable_with_headers,
    stream_json_sse,
};
#[cfg(not(target_arch = "wasm32"))]
pub use transport::{
    stream_chat_blocking, stream_chat_blocking_with_idle_timeout, stream_chat_with_idle_timeout,
};
pub use types::*;

#[cfg(test)]
use sse::{event_name, is_terminal_stream_event};
#[cfg(test)]
use transport::stream_http_failure_message;
#[cfg(test)]
mod stream_tests;
