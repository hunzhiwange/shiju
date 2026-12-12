use vw_api_app_identity::{
    AddCustomIconRequest,
    AddCustomIconResult,
    CustomIconEntry,
    RenameCustomIconRequest,
};

use super::GatewayClient;

impl GatewayClient {
    pub async fn custom_icons_list(&self) -> Result<Vec<CustomIconEntry>, String> {
        gateway_app_read::GatewayAppReadClient::new(self.transport.clone())
            .custom_icons_list().await
    }
    pub async fn custom_icon_add(
        &self,
        request: &AddCustomIconRequest,
    ) -> Result<AddCustomIconResult, String> {
        gateway_app_read::GatewayAppReadClient::new(self.transport.clone())
            .custom_icon_add(request).await
    }
    pub async fn custom_icon_rename(
        &self,
        id: &str,
        request: &RenameCustomIconRequest,
    ) -> Result<CustomIconEntry, String> {
        gateway_app_read::GatewayAppReadClient::new(self.transport.clone())
            .custom_icon_rename(id, request).await
    }
    pub async fn custom_icon_delete(&self, id: &str) -> Result<(), String> {
        gateway_app_read::GatewayAppReadClient::new(self.transport.clone())
            .custom_icon_delete(id).await
    }
}
