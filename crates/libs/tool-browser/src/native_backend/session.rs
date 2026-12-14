use anyhow::{Context, Result};
use fantoccini::{Client, ClientBuilder};
use serde_json::{Map, Value};

const AUTOMATION_EVASION_ARG: &str = "--disable-blink-features=AutomationControlled";

#[derive(Default)]
pub struct NativeBrowserState {
    client: Option<Client>,
}

impl NativeBrowserState {
    pub async fn reset_session(&mut self) {
        if let Some(client) = self.client.take() {
            let _ = client.close().await;
        }
    }

    pub fn active_client(&self) -> Result<&Client> {
        self.client.as_ref().ok_or_else(|| {
            anyhow::anyhow!("No active native browser session. Run browser action='open' first")
        })
    }

    pub async fn ensure_session(
        &mut self,
        headless: bool,
        webdriver_url: &str,
        chrome_path: Option<&str>,
    ) -> Result<()> {
        if self.client.is_some() {
            return Ok(());
        }

        let mut capabilities: Map<String, Value> = Map::new();
        let mut chrome_options: Map<String, Value> = Map::new();
        let mut args = vec![Value::String(AUTOMATION_EVASION_ARG.to_string())];

        if headless {
            args.push(Value::String("--headless=new".to_string()));
            args.push(Value::String("--disable-gpu".to_string()));
        }

        if !args.is_empty() {
            chrome_options.insert("args".to_string(), Value::Array(args));
        }

        if let Some(path) = chrome_path {
            let trimmed = path.trim();
            if !trimmed.is_empty() {
                chrome_options.insert("binary".to_string(), Value::String(trimmed.to_string()));
            }
        }

        if !chrome_options.is_empty() {
            capabilities.insert("goog:chromeOptions".to_string(), Value::Object(chrome_options));
        }

        if rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let mut builder =
            ClientBuilder::rustls().context("Failed to initialize WebDriver client builder")?;
        if !capabilities.is_empty() {
            builder.capabilities(capabilities);
        }

        let client = builder
            .connect(webdriver_url)
            .await
            .with_context(|| {
                format!(
                    "Failed to connect to WebDriver at {webdriver_url}. Start chromedriver/geckodriver first"
                )
            })?;

        self.client = Some(client);
        Ok(())
    }
}
#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;
