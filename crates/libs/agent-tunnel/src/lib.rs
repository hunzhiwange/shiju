mod cloudflare;
mod custom;
mod ngrok;
mod none;
mod tailscale;

pub use cloudflare::CloudflareTunnel;
pub use custom::CustomTunnel;
pub use ngrok::NgrokTunnel;
#[allow(unused_imports)]
pub use none::NoneTunnel;
pub use tailscale::TailscaleTunnel;

use config_gateway::{TailscaleTunnelConfig, TunnelConfig};
use anyhow::{Result, bail};
use std::sync::Arc;
use tokio::sync::Mutex;

#[async_trait::async_trait]
pub trait Tunnel: Send + Sync {
    fn name(&self) -> &str;

    async fn start(&self, local_host: &str, local_port: u16) -> Result<String>;

    async fn stop(&self) -> Result<()>;

    async fn health_check(&self) -> bool;

    fn public_url(&self) -> Option<String>;
}

pub(crate) struct TunnelProcess {
    pub child: tokio::process::Child,
    pub public_url: String,
}

pub(crate) type SharedProcess = Arc<Mutex<Option<TunnelProcess>>>;

pub(crate) fn new_shared_process() -> SharedProcess {
    Arc::new(Mutex::new(None))
}

pub(crate) async fn kill_shared(proc: &SharedProcess) -> Result<()> {
    let mut guard = proc.lock().await;
    if let Some(ref mut tp) = *guard {
        tp.child.kill().await.ok();
        tp.child.wait().await.ok();
    }
    *guard = None;
    Ok(())
}

pub fn create_tunnel(config: &TunnelConfig) -> Result<Option<Box<dyn Tunnel>>> {
    match config.provider.as_str() {
        "none" | "" => Ok(None),

        "cloudflare" => {
            let cf = config.cloudflare.as_ref().ok_or_else(|| {
                anyhow::anyhow!(
                    "tunnel.provider = \"cloudflare\" but [tunnel.cloudflare] section is missing"
                )
            })?;
            Ok(Some(Box::new(CloudflareTunnel::new(cf.token.clone()))))
        }

        "tailscale" => {
            let ts = config
                .tailscale
                .as_ref()
                .unwrap_or(&TailscaleTunnelConfig { funnel: false, hostname: None });
            Ok(Some(Box::new(TailscaleTunnel::new(ts.funnel, ts.hostname.clone()))))
        }

        "ngrok" => {
            let ng = config.ngrok.as_ref().ok_or_else(|| {
                anyhow::anyhow!("tunnel.provider = \"ngrok\" but [tunnel.ngrok] section is missing")
            })?;
            Ok(Some(Box::new(NgrokTunnel::new(ng.auth_token.clone(), ng.domain.clone()))))
        }

        "custom" => {
            let cu = config.custom.as_ref().ok_or_else(|| {
                anyhow::anyhow!(
                    "tunnel.provider = \"custom\" but [tunnel.custom] section is missing"
                )
            })?;
            let has_start_command = !cu.start_command.trim().is_empty();
            let has_url = cu.url.as_deref().is_some_and(|value| !value.trim().is_empty());
            let has_auth_token =
                cu.auth_token.as_deref().is_some_and(|value| !value.trim().is_empty());
            let has_health_url =
                cu.health_url.as_deref().is_some_and(|value| !value.trim().is_empty());
            let has_url_pattern =
                cu.url_pattern.as_deref().is_some_and(|value| !value.trim().is_empty());

            if !has_start_command
                && !has_url
                && !has_auth_token
                && !has_health_url
                && !has_url_pattern
            {
                return Ok(None);
            }

            Ok(Some(Box::new(CustomTunnel::new(
                cu.start_command.clone(),
                cu.health_url.clone(),
                cu.url_pattern.clone(),
            ))))
        }

        other => bail!(
            "Unknown tunnel provider: \"{other}\". Valid: none, cloudflare, tailscale, ngrok, custom"
        ),
    }
}

#[cfg(test)]
mod tests;
