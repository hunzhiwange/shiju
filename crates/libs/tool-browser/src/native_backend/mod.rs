use super::actions::BrowserAction;
use anyhow::{Context, Result};
use base64::Engine;
use fantoccini::Locator;
use serde_json::{Value, json};
use std::time::Duration;

mod actions;
mod session;
mod snapshot;
mod webdriver;

use actions::{
    click_with_recovery, element_checked, fill_with_recovery, find_element, hover_element,
    prepare_interactable_element, type_with_recovery, wait_for_selector,
};
use snapshot::snapshot_script;
use webdriver::{
    selector_for_find, webdriver_endpoint_reachable, webdriver_key, xpath_contains_text,
};

pub use session::NativeBrowserState;

impl NativeBrowserState {
    pub fn is_available(_headless: bool, webdriver_url: &str, _chrome_path: Option<&str>) -> bool {
        webdriver_endpoint_reachable(webdriver_url, Duration::from_millis(500))
    }

    #[allow(clippy::too_many_lines)]
    pub async fn execute_action(
        &mut self,
        action: BrowserAction,
        headless: bool,
        webdriver_url: &str,
        chrome_path: Option<&str>,
    ) -> Result<Value> {
        match action {
            BrowserAction::Open { url } => {
                self.ensure_session(headless, webdriver_url, chrome_path).await?;
                let client = self.active_client()?;
                client.goto(&url).await.with_context(|| format!("Failed to open URL: {url}"))?;

                let current_url = client
                    .current_url()
                    .await
                    .context("Failed to read current URL after navigation")?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "open",
                    "url": current_url.as_str(),
                }))
            }

            BrowserAction::Snapshot { interactive_only, compact, depth } => {
                let client = self.active_client()?;
                let snapshot = client
                    .execute(
                        &snapshot_script(interactive_only, compact, depth.map(i64::from)),
                        vec![],
                    )
                    .await
                    .context("Failed to evaluate snapshot script")?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "snapshot",
                    "data": snapshot,
                }))
            }

            BrowserAction::Click { selector } => {
                let client = self.active_client()?;
                click_with_recovery(client, &selector).await?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "click",
                    "selector": selector,
                }))
            }

            BrowserAction::Fill { selector, value } => {
                let client = self.active_client()?;
                fill_with_recovery(client, &selector, &value).await?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "fill",
                    "selector": selector,
                }))
            }

            BrowserAction::Type { selector, text } => {
                let client = self.active_client()?;
                type_with_recovery(client, &selector, &text).await?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "type",
                    "selector": selector,
                    "typed": text.len(),
                }))
            }

            BrowserAction::GetText { selector } => {
                let client = self.active_client()?;
                let text: String = find_element(client, &selector).await?.text().await?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "get_text",
                    "selector": selector,
                    "text": text,
                }))
            }

            BrowserAction::GetTitle => {
                let client = self.active_client()?;
                let title = client.title().await.context("Failed to read page title")?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "get_title",
                    "title": title,
                }))
            }

            BrowserAction::GetUrl => {
                let client = self.active_client()?;
                let url = client.current_url().await.context("Failed to read current URL")?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "get_url",
                    "url": url.as_str(),
                }))
            }

            BrowserAction::Screenshot { path, full_page } => {
                let client = self.active_client()?;
                let png = client.screenshot().await.context("Failed to capture screenshot")?;

                let mut payload = json!({
                    "backend": "rust_native",
                    "action": "screenshot",
                    "full_page": full_page,
                    "bytes": png.len(),
                });

                if let Some(path_str) = path {
                    tokio::fs::write(&path_str, &png)
                        .await
                        .with_context(|| format!("Failed to write screenshot to {path_str}"))?;
                    payload["path"] = Value::String(path_str);
                } else {
                    payload["png_base64"] =
                        Value::String(base64::engine::general_purpose::STANDARD.encode(&png));
                }

                Ok(payload)
            }

            BrowserAction::Wait { selector, ms, text } => {
                let client = self.active_client()?;

                if let Some(sel) = selector.as_ref() {
                    wait_for_selector(client, sel).await?;
                    Ok(json!({
                        "backend": "rust_native",
                        "action": "wait",
                        "selector": sel,
                    }))
                } else if let Some(duration_ms) = ms {
                    tokio::time::sleep(Duration::from_millis(duration_ms)).await;
                    Ok(json!({
                        "backend": "rust_native",
                        "action": "wait",
                        "ms": duration_ms,
                    }))
                } else if let Some(needle) = text.as_ref() {
                    let xpath = xpath_contains_text(needle);
                    client.wait().for_element(Locator::XPath(&xpath)).await.with_context(|| {
                        format!("Timed out waiting for text to appear: {needle}")
                    })?;
                    Ok(json!({
                        "backend": "rust_native",
                        "action": "wait",
                        "text": needle,
                    }))
                } else {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    Ok(json!({
                        "backend": "rust_native",
                        "action": "wait",
                        "ms": 250,
                    }))
                }
            }

            BrowserAction::Press { key } => {
                let client = self.active_client()?;
                let key_input = webdriver_key(&key);

                match client.active_element().await {
                    Ok(element) => {
                        element.send_keys(&key_input).await?;
                    }
                    Err(_) => {
                        find_element(client, "body").await?.send_keys(&key_input).await?;
                    }
                }

                Ok(json!({
                    "backend": "rust_native",
                    "action": "press",
                    "key": key,
                }))
            }

            BrowserAction::Hover { selector } => {
                let client = self.active_client()?;
                let element = find_element(client, &selector).await?;
                hover_element(client, &element).await?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "hover",
                    "selector": selector,
                }))
            }

            BrowserAction::Scroll { direction, pixels } => {
                let client = self.active_client()?;
                let amount = i64::from(pixels.unwrap_or(600));

                let (dx, dy) = match direction.as_str() {
                    "up" => (0, -amount),
                    "down" => (0, amount),
                    "left" => (-amount, 0),
                    "right" => (amount, 0),
                    _ => anyhow::bail!(
                        "Unsupported scroll direction '{direction}'. Use up/down/left/right"
                    ),
                };

                let position = client
                    .execute(
                        "window.scrollBy(arguments[0], arguments[1]); return { x: window.scrollX, y: window.scrollY };",
                        vec![json!(dx), json!(dy)],
                    )
                    .await
                    .context("Failed to execute scroll script")?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "scroll",
                    "position": position,
                }))
            }

            BrowserAction::IsVisible { selector } => {
                let client = self.active_client()?;
                let visible: bool = find_element(client, &selector).await?.is_displayed().await?;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "is_visible",
                    "selector": selector,
                    "visible": visible,
                }))
            }

            BrowserAction::Close => {
                self.reset_session().await;

                Ok(json!({
                    "backend": "rust_native",
                    "action": "close",
                    "closed": true,
                }))
            }

            BrowserAction::Find { by, value, action, fill_value } => {
                let client = self.active_client()?;
                let selector = selector_for_find(&by, &value);

                let payload = match action.as_str() {
                    "click" => {
                        click_with_recovery(client, &selector).await?;
                        json!({"result": "clicked"})
                    }
                    "fill" => {
                        let fill = fill_value.ok_or_else(|| {
                            anyhow::anyhow!("find_action='fill' requires fill_value")
                        })?;
                        fill_with_recovery(client, &selector, &fill).await?;
                        json!({"result": "filled", "typed": fill.len()})
                    }
                    "text" => {
                        let element: fantoccini::elements::Element =
                            find_element(client, &selector).await?;
                        let text = element.text().await?;
                        json!({"result": "text", "text": text})
                    }
                    "hover" => {
                        let element = prepare_interactable_element(client, &selector).await?;
                        hover_element(client, &element).await?;
                        json!({"result": "hovered"})
                    }
                    "check" => {
                        let element = prepare_interactable_element(client, &selector).await?;
                        let checked_before = element_checked(&element).await?;

                        if !checked_before {
                            click_with_recovery(client, &selector).await?;
                        }

                        let refreshed = find_element(client, &selector).await?;
                        let checked_after = element_checked(&refreshed).await?;

                        json!({
                            "result": "checked",
                            "checked_before": checked_before,
                            "checked_after": checked_after,
                        })
                    }
                    _ => anyhow::bail!(
                        "Unsupported find_action '{action}'. Use click/fill/text/hover/check"
                    ),
                };

                Ok(json!({
                    "backend": "rust_native",
                    "action": "find",
                    "by": by,
                    "value": value,
                    "selector": selector,
                    "data": payload,
                }))
            }
        }
    }
}
#[cfg(test)]
mod tests;
