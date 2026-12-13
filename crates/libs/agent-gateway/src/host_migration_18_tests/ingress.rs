use super::*;
use gateway_types::{AgentBody, WebhookBody};
use crate::channel_runtime::GatewayChannels;
type AppState = gateway_types::AppState<(), GatewayChannels, ()>;

use channel_qq::QQChannel;
pub(crate) use agent_config::runtime::Config;
pub(crate) use model_types::Provider;
pub(crate) use gateway_pairing::pairing::PairingGuard;
use async_trait::async_trait;
use axum::extract::ConnectInfo;
use axum::http::HeaderValue;
use parking_lot::Mutex;
use std::net::SocketAddr;
pub(crate) use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
pub(crate) use std::time::Duration;

fn generate_test_secret() -> String {
    let bytes: [u8; 32] = rand::random();
    hex::encode(bytes)
}

#[derive(Default)]
struct MockProvider {
    calls: AtomicUsize,
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for MockProvider {
    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> anyhow::Result<String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok("ok".into())
    }
}

fn test_connect_info() -> ConnectInfo<SocketAddr> {
    ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 30_300)))
}

fn test_public_connect_info() -> ConnectInfo<SocketAddr> {
    ConnectInfo(SocketAddr::from(([203, 0, 113, 10], 30_300)))
}

mod ports;
use ports::{agent, handlers, webhook};
mod agent_auth;
mod qq;
mod webhook_policy;
