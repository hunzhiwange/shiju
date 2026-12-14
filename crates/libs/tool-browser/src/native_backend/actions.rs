use anyhow::{Context, Result};
use fantoccini::elements::Element;
use fantoccini::{Client, Locator};

pub async fn find_element(client: &Client, selector: &str) -> Result<Element> {
    client.find(Locator::Css(selector)).await.context("Failed to find element")
}

pub async fn wait_for_selector(client: &Client, selector: &str) -> Result<Element> {
    client.wait().for_element(Locator::Css(selector)).await.context("Failed to wait for selector")
}

pub async fn click_with_recovery(client: &Client, selector: &str) -> Result<()> {
    let el = find_element(client, selector).await?;
    el.click().await.context("Failed to click element")
}

pub async fn fill_with_recovery(client: &Client, selector: &str, text: &str) -> Result<()> {
    let el = find_element(client, selector).await?;
    el.clear().await?;
    el.send_keys(text).await.context("Failed to send keys")
}

pub async fn type_with_recovery(client: &Client, selector: &str, text: &str) -> Result<()> {
    let el = find_element(client, selector).await?;
    el.send_keys(text).await.context("Failed to send keys")
}

pub async fn element_checked(element: &Element) -> Result<bool> {
    element.is_selected().await.context("Failed to check if element is selected")
}

pub async fn prepare_interactable_element(client: &Client, selector: &str) -> Result<Element> {
    let el = find_element(client, selector).await?;
    Ok(el)
}

pub async fn hover_element(client: &Client, element: &Element) -> Result<()> {
    let script = r#"
        var element = arguments[0];
        var mouseEvent = new MouseEvent('mouseover', {
            view: window,
            bubbles: true,
            cancelable: true
        });
        element.dispatchEvent(mouseEvent);
    "#;
    client
        .execute(script, vec![serde_json::to_value(element)?])
        .await
        .context("Failed to hover element via JS")?;
    Ok(())
}
#[cfg(test)]
#[path = "actions_tests.rs"]
mod actions_tests;
