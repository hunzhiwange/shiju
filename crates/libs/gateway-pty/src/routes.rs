use std::future::Future;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use serde::Deserialize;
use tokio::sync::Notify;

use crate::host::{InstanceQuery, PtyHost};
use agent_pty as pty;
use gateway_types::ApiError;

const PTY_FALLBACK_POLL_INTERVAL: Duration = Duration::from_millis(500);

pub fn router<S, H: PtyHost>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/pty", get(pty_list::<H>).post(pty_create::<H>))
        .route("/pty/{pty_id}", get(pty_get::<H>).put(pty_update::<H>).delete(pty_remove::<H>))
        .route("/pty/{pty_id}/connect", get(pty_connect_ws::<H>))
}

pub async fn pty_list<H: PtyHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<Vec<pty::pty::Info>>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    let result =
        H::with_instance(dir, move || Box::pin(async move { Ok(pty::pty::list().await) })).await?;
    Ok(Json(result))
}

pub async fn pty_create<H: PtyHost>(
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(input): Json<pty::pty::CreateInput>,
) -> Result<Json<pty::pty::Info>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    let result = H::with_instance(dir, move || {
        Box::pin(async move {
            pty::pty::create(input).await.map_err(|e| ApiError::bad_request(e.to_string()))
        })
    })
    .await?;
    Ok(Json(result))
}

pub async fn pty_get<H: PtyHost>(
    Path(pty_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<pty::pty::Info>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    let result = H::with_instance(dir, move || {
        Box::pin(async move {
            pty::pty::get(&pty_id).await.ok_or_else(|| ApiError::not_found("session not found"))
        })
    })
    .await?;
    Ok(Json(result))
}

pub async fn pty_update<H: PtyHost>(
    Path(pty_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
    Json(input): Json<pty::pty::UpdateInput>,
) -> Result<Json<pty::pty::Info>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    let result = H::with_instance(dir, move || {
        Box::pin(async move {
            let updated = pty::pty::update(&pty_id, input)
                .await
                .map_err(|e| ApiError::bad_request(e.to_string()))?;
            updated.ok_or_else(|| ApiError::not_found("session not found"))
        })
    })
    .await?;
    Ok(Json(result))
}

pub async fn pty_remove<H: PtyHost>(
    Path(pty_id): Path<String>,
    Query(query): Query<InstanceQuery>,
    headers: HeaderMap,
) -> Result<Json<bool>, ApiError> {
    let dir = H::resolve_directory(&query, &headers);
    H::with_instance(dir, move || {
        Box::pin(async move {
            pty::pty::remove(&pty_id).await.map_err(|e| ApiError::bad_request(e.to_string()))?;
            Ok(())
        })
    })
    .await?;
    Ok(Json(true))
}

#[derive(Debug, Deserialize)]
pub struct PtyConnectQuery {
    pub directory: Option<String>,
    pub cursor: Option<i64>,
}

pub async fn pty_connect_ws<H: PtyHost>(
    Path(pty_id): Path<String>,
    ws: WebSocketUpgrade,
    Query(query): Query<PtyConnectQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let dir = H::resolve_directory(&InstanceQuery { directory: query.directory.clone() }, &headers);
    let cursor = query.cursor.unwrap_or(-1);
    Ok(ws.on_upgrade(move |socket| pty_ws_loop::<H>(socket, dir, pty_id, cursor)))
}

struct BusUnsubscribeGuard(Vec<Arc<dyn Fn() + Send + Sync + 'static>>);

impl Drop for BusUnsubscribeGuard {
    fn drop(&mut self) {
        for unsub in &self.0 {
            unsub();
        }
    }
}

fn subscribe_pty_notifications(pty_id: &str, notify: Arc<Notify>) -> BusUnsubscribeGuard {
    let mut unsubs = Vec::with_capacity(3);
    for def in [pty::pty::event::DATA, pty::pty::event::EXITED, pty::pty::event::DELETED] {
        let target_id = pty_id.to_owned();
        let signal = Arc::clone(&notify);
        unsubs.push(agent_bus::subscribe(def, move |event| {
            if event.get("properties").and_then(|props| props.get("id")).and_then(|id| id.as_str())
                == Some(target_id.as_str())
            {
                signal.notify_one();
            }
        }));
    }
    BusUnsubscribeGuard(unsubs)
}

enum PtyWsInbound {
    Text(String),
    Close,
    Ignore,
}

trait PtyWsIo {
    fn recv(&mut self) -> impl Future<Output = Option<PtyWsInbound>> + Send;
    fn send_text(&mut self, text: String) -> impl Future<Output = bool> + Send;
    fn write_pty(&mut self, text: &str) -> impl Future<Output = ()> + Send;
    fn read_pty(&mut self, cursor: i64) -> impl Future<Output = Option<(String, usize)>> + Send;
}

struct AxumPtyWsIo {
    socket: WebSocket,
    pty_id: String,
}

impl PtyWsIo for AxumPtyWsIo {
    async fn recv(&mut self) -> Option<PtyWsInbound> {
        match self.socket.recv().await {
            None => None,
            Some(Ok(Message::Text(text))) => Some(PtyWsInbound::Text(text.to_string())),
            Some(Ok(Message::Binary(bytes))) => match String::from_utf8(bytes.to_vec()) {
                Ok(text) => Some(PtyWsInbound::Text(text)),
                Err(_) => Some(PtyWsInbound::Ignore),
            },
            Some(Ok(Message::Close(_))) | Some(Err(_)) => Some(PtyWsInbound::Close),
            Some(Ok(_)) => Some(PtyWsInbound::Ignore),
        }
    }

    async fn send_text(&mut self, text: String) -> bool {
        self.socket.send(Message::Text(text.into())).await.is_ok()
    }

    async fn write_pty(&mut self, text: &str) {
        pty::pty::write(&self.pty_id, text).await;
    }

    async fn read_pty(&mut self, cursor: i64) -> Option<(String, usize)> {
        pty::pty::read(&self.pty_id, cursor).await
    }
}

async fn flush_pty_output(io: &mut impl PtyWsIo, cur: &mut i64) -> ControlFlow<()> {
    let Some((data, next)) = io.read_pty(*cur).await else {
        return ControlFlow::Break(());
    };
    if !data.is_empty() {
        *cur = next as i64;
        let payload = serde_json::json!({
            "type": "data",
            "data": data,
            "cursor": next
        });
        if !io.send_text(payload.to_string()).await {
            return ControlFlow::Break(());
        }
    }
    ControlFlow::Continue(())
}

async fn drive_pty_ws_loop(
    io: &mut impl PtyWsIo,
    pty_id: &str,
    cursor: i64,
    fallback_interval: Duration,
) {
    let notify = Arc::new(Notify::new());
    let _unsub = subscribe_pty_notifications(pty_id, Arc::clone(&notify));
    let mut cur = cursor;

    if flush_pty_output(io, &mut cur).await.is_break() {
        return;
    }

    let mut fallback = tokio::time::interval(fallback_interval);
    fallback.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Consume the immediate first tick since we just flushed once above.
    fallback.tick().await;

    loop {
        tokio::select! {
            maybe = io.recv() => {
                match maybe {
                    None | Some(PtyWsInbound::Close) => break,
                    Some(PtyWsInbound::Text(text)) => {
                        io.write_pty(&text).await;
                    }
                    Some(PtyWsInbound::Ignore) => {}
                }
            }
            () = notify.notified() => {
                if flush_pty_output(io, &mut cur).await.is_break() {
                    break;
                }
            }
            _ = fallback.tick() => {
                if flush_pty_output(io, &mut cur).await.is_break() {
                    break;
                }
            }
        }
    }
}

async fn pty_ws_loop<H: PtyHost>(
    socket: WebSocket,
    directory: String,
    pty_id: String,
    cursor: i64,
) {
    let _ = H::with_instance(directory, move || {
        Box::pin(async move {
            let mut io = AxumPtyWsIo { socket, pty_id: pty_id.clone() };
            drive_pty_ws_loop(&mut io, &pty_id, cursor, PTY_FALLBACK_POLL_INTERVAL).await;
            Ok(())
        })
    })
    .await;
}

#[cfg(test)]
#[path = "routes_tests.rs"]
mod routes_tests;
