//! 实时事件广播与 `GET /api/events` SSE 接口，使用可选 skey Bearer 鉴权。
//!
//! `BroadcastObserver` 将观测事件转发到广播通道，客户端以
//! `Content-Type: text/event-stream` 接收事件。

pub use agent_gateway::sse::{BroadcastObserver, handle_sse_events};
