use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bookmark {
    pub name: String,
    pub url: String,
    pub folder: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowserData {
    pub revision: u64,
    pub bookmarks: Vec<Bookmark>,
    pub offer_save: bool,
    pub autofill: bool,
    // HTTPS origin -> authenticated ciphertext. No username or password fields.
    pub logins: BTreeMap<String, Vec<u8>>,
}

impl Default for BrowserData {
    fn default() -> Self {
        Self {
            revision: 0,
            bookmarks: vec![],
            offer_save: true,
            autofill: true,
            logins: BTreeMap::new(),
        }
    }
}

impl std::fmt::Debug for BrowserData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrowserData").field("revision", &self.revision).finish_non_exhaustive()
    }
}

impl BrowserData {
    pub fn valid(&self) -> bool {
        self.bookmarks.iter().all(|b| {
            !b.folder.contains(['/', '\\'])
                && !b.name.trim().is_empty()
                && url::Url::parse(&b.url).is_ok_and(|u| {
                    matches!(u.scheme(), "http" | "https")
                        && u.has_host()
                        && u.username().is_empty()
                        && u.password().is_none()
                })
        }) && self.logins.iter().all(|(site, blob)| {
            (41..=16384).contains(&blob.len())
                && url::Url::parse(site).is_ok_and(|u| {
                    u.scheme() == "https" && u.origin().ascii_serialization() == *site
                })
        })
    }
}

impl super::GatewayDesktopSettingsClient {
    pub async fn browser_data(&self) -> Result<BrowserData, String> {
        self.transport.get_json("/v1/desktop/browser-data", &[]).await
    }

    pub async fn save_browser_data(&self, data: &BrowserData) -> Result<bool, String> {
        self.transport.put_json("/v1/desktop/browser-data", &[], data).await
    }
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
