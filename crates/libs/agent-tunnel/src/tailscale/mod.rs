use super::Tunnel;
use shell_command::tokio_command;
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::Mutex;

struct TailscaleState {
    local_port: u16,
    public_url: String,
}

type SharedState = Arc<Mutex<Option<TailscaleState>>>;

fn new_shared_state() -> SharedState {
    Arc::new(Mutex::new(None))
}

fn normalize_dns_name(value: &str) -> &str {
    value.trim_end_matches('.')
}

fn host_and_port(host_port: &str) -> (&str, Option<u16>) {
    if let Some((host, port)) = host_port.rsplit_once(':')
        && let Ok(port) = port.parse::<u16>() {
            return (host, Some(port));
        }

    (host_port, None)
}

fn proxy_targets_local_port(proxy: &str, local_port: u16) -> bool {
    let authority = proxy.split_once("://").map_or(proxy, |(_, rest)| rest);
    let port = authority
        .rsplit(':')
        .next()
        .and_then(|segment| segment.split('/').next())
        .and_then(|segment| segment.parse::<u16>().ok());

    port == Some(local_port)
}

fn host_matches(host_port: &str, hostname: &str) -> bool {
    let normalized_host_port = normalize_dns_name(host_port);
    let (host, _) = host_and_port(normalized_host_port);
    normalize_dns_name(host) == normalize_dns_name(hostname)
}

fn host_port_to_https_url(host_port: &str) -> String {
    let normalized_host_port = normalize_dns_name(host_port);
    let (host, port) = host_and_port(normalized_host_port);

    match port {
        Some(443) | None => format!("https://{host}"),
        Some(port) => format!("https://{host}:{port}"),
    }
}

fn host_port_has_funnel_enabled(status: &Value, host_port: &str) -> bool {
    status.get("AllowFunnel").and_then(Value::as_object).is_some_and(|allow_funnel| {
        allow_funnel.iter().any(|(configured_host_port, enabled)| {
            enabled.as_bool() == Some(true)
                && normalize_dns_name(configured_host_port) == normalize_dns_name(host_port)
        })
    })
}

fn public_url_rank(url: &str, hostname: Option<&str>, funnel: bool) -> (u8, u16) {
    let host_port = url.trim_start_matches("https://").split('/').next().unwrap_or_default();
    let (host, port) = host_and_port(host_port);
    let host_rank = match hostname {
        Some(expected) if normalize_dns_name(host) == normalize_dns_name(expected) => 0,
        Some(_) => 1,
        None => 0,
    };
    let port_rank = match (funnel, port) {
        (true, Some(443) | None) => 0,
        (true, Some(8443)) => 1,
        (false, Some(8443)) => 0,
        (false, Some(443) | None) => 1,
        (_, Some(port)) => 2_u16.saturating_add(port),
    };

    (host_rank, port_rank)
}

fn public_urls_from_status(
    status: &Value,
    hostname: Option<&str>,
    local_port: u16,
    funnel: bool,
) -> Vec<String> {
    let mut urls = Vec::new();
    let Some(web) = status.get("Web").and_then(Value::as_object) else {
        return urls;
    };

    for (host_port, service) in web {
        if let Some(expected_hostname) = hostname
            && !host_matches(host_port, expected_hostname) {
                continue;
            }

        let Some(handlers) = service.get("Handlers").and_then(Value::as_object) else {
            continue;
        };
        let points_to_local_port = handlers.values().any(|handler| {
            handler
                .get("Proxy")
                .and_then(Value::as_str)
                .is_some_and(|proxy| proxy_targets_local_port(proxy, local_port))
        });

        if !points_to_local_port {
            continue;
        }

        let funnel_enabled = host_port_has_funnel_enabled(status, host_port);
        if funnel && !funnel_enabled {
            continue;
        }
        if !funnel && funnel_enabled {
            continue;
        }

        if points_to_local_port {
            urls.push(host_port_to_https_url(host_port));
        }
    }

    urls.sort_by_key(|url| public_url_rank(url, hostname, funnel));
    urls.dedup();
    urls
}

fn fallback_public_url(hostname: &str, funnel: bool) -> String {
    if funnel {
        format!("https://{}", normalize_dns_name(hostname))
    } else {
        format!("https://{}:8443", normalize_dns_name(hostname))
    }
}

async fn tailscale_status_json(args: &[&str]) -> Result<Value> {
    let output = tokio_command("tailscale").args(args).output().await?;
    if !output.status.success() {
        bail!("tailscale {} failed: {}", args.join(" "), String::from_utf8_lossy(&output.stderr));
    }

    serde_json::from_slice(&output.stdout).context("failed to parse tailscale status JSON")
}

fn status_hostname(status: &Value) -> Result<String> {
    status
        .get("Self")
        .and_then(|value| value.get("DNSName"))
        .and_then(Value::as_str)
        .map(normalize_dns_name)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .context("tailscale status missing Self.DNSName")
}

pub struct TailscaleTunnel {
    pub funnel: bool,
    pub hostname: Option<String>,
    state: SharedState,
}

impl TailscaleTunnel {
    pub fn new(funnel: bool, hostname: Option<String>) -> Self {
        Self { funnel, hostname, state: new_shared_state() }
    }

    async fn resolve_hostname(&self) -> Result<String> {
        if let Some(ref hostname) = self.hostname {
            return Ok(normalize_dns_name(hostname).to_string());
        }

        let status = tailscale_status_json(&["status", "--json"]).await?;
        status_hostname(&status)
    }
}

#[async_trait::async_trait]
impl Tunnel for TailscaleTunnel {
    fn name(&self) -> &str {
        "tailscale"
    }

    async fn start(&self, _local_host: &str, local_port: u16) -> Result<String> {
        let subcommand = if self.funnel { "funnel" } else { "serve" };
        let hostname = self.resolve_hostname().await?;

        let local_port_arg = local_port.to_string();
        let output = tokio_command("tailscale")
            .args([subcommand, "--bg", local_port_arg.as_str()])
            .output()
            .await?;
        let status = tailscale_status_json(&[subcommand, "status", "--json"]).await.ok();
        let public_urls = status
            .as_ref()
            .map(|status| public_urls_from_status(status, Some(&hostname), local_port, self.funnel))
            .unwrap_or_default();

        if self.funnel && public_urls.is_empty() {
            bail!(
                "tailscale funnel did not report an internet-facing URL; current status is still tailnet-only"
            );
        }

        let public_url = public_urls
            .into_iter()
            .next()
            .unwrap_or_else(|| fallback_public_url(&hostname, self.funnel));

        if !output.status.success()
            && status.as_ref().is_none_or(|status| {
                public_urls_from_status(status, Some(&hostname), local_port, self.funnel).is_empty()
            })
        {
            bail!("tailscale {subcommand} failed: {}", String::from_utf8_lossy(&output.stderr));
        }

        let mut guard = self.state.lock().await;
        *guard = Some(TailscaleState { local_port, public_url: public_url.clone() });

        Ok(public_url)
    }

    async fn stop(&self) -> Result<()> {
        let subcommand = if self.funnel { "funnel" } else { "serve" };
        tokio_command("tailscale").args([subcommand, "reset"]).output().await.ok();

        let mut guard = self.state.lock().await;
        *guard = None;
        Ok(())
    }

    async fn health_check(&self) -> bool {
        let Some((local_port, public_url)) = self
            .state
            .lock()
            .await
            .as_ref()
            .map(|state| (state.local_port, state.public_url.clone()))
        else {
            return false;
        };

        let subcommand = if self.funnel { "funnel" } else { "serve" };
        tailscale_status_json(&[subcommand, "status", "--json"]).await.ok().is_some_and(|status| {
            public_urls_from_status(&status, None, local_port, self.funnel)
                .into_iter()
                .any(|url| url == public_url)
        })
    }

    fn public_url(&self) -> Option<String> {
        self.state
            .try_lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|state| state.public_url.clone()))
    }
}

#[cfg(test)]
mod tests;
