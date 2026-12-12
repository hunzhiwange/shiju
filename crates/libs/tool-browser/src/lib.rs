pub mod browser_open;
mod actions;
mod agent_browser;
mod backend;
mod computer_use;
mod helpers;
pub mod installation;
mod tool;

#[cfg(feature = "browser-native")]
mod native_backend;

use agent_security::SecurityPolicy;
use std::sync::Arc;

pub use computer_use::ComputerUseConfig;

#[cfg(test)]
pub(crate) fn computer_use_client_for_tests(tool: &BrowserTool) -> computer_use::ComputerUseClient {
    computer_use::ComputerUseClient::new(
        tool.security.clone(),
        tool.allowed_domains.clone(),
        tool.session_name.clone(),
        tool.computer_use.clone(),
    )
}

pub struct BrowserTool {
    security: Arc<SecurityPolicy>,
    allowed_domains: Vec<String>,
    session_name: Option<String>,
    backend: String,
    #[cfg(any(test, feature = "browser-native"))]
    native_headless: bool,
    #[cfg(any(test, feature = "browser-native"))]
    native_webdriver_url: String,
    #[cfg(any(test, feature = "browser-native"))]
    native_chrome_path: Option<String>,
    computer_use: ComputerUseConfig,
    #[cfg(feature = "browser-native")]
    native_state: tokio::sync::Mutex<native_backend::NativeBrowserState>,
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

const BROWSER_TOOL_ID: &str = "Browser";
const BROWSER_TOOL_ALIAS: &str = "browser";
