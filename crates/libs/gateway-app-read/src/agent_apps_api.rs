use vw_api_app_identity::{
    AddCustomIconRequest,
    AddCustomIconResult,
    CustomIconEntry,
    RenameCustomIconRequest,
};

use super::GatewayAppReadClient;

impl GatewayAppReadClient {
    pub async fn custom_icons_list(&self) -> Result<Vec<CustomIconEntry>, String> {
        self.transport.get_json("/v1/agent-apps/custom-icons", &[]).await
    }
}

impl GatewayAppReadClient {
    pub async fn custom_icon_add(
        &self,
        request: &AddCustomIconRequest,
    ) -> Result<AddCustomIconResult, String> {
        self.transport.post_json("/v1/agent-apps/custom-icons", &[], request).await
    }

    pub async fn custom_icon_rename(
        &self,
        id: &str,
        request: &RenameCustomIconRequest,
    ) -> Result<CustomIconEntry, String> {
        self.transport.patch_json(&custom_icon_path(id), &[], request).await
    }

    pub async fn custom_icon_delete(&self, id: &str) -> Result<(), String> {
        self.transport.delete_empty(&custom_icon_path(id), &[]).await
    }
}

fn custom_icon_path(id: &str) -> String {
    let mut encoded = String::new();
    for byte in id.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("/v1/agent-apps/custom-icons/{encoded}")
}
