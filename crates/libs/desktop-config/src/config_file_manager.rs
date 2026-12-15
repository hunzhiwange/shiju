pub use gateway_desktop_settings::FileManagerAction;
use gateway_desktop_settings::GatewayDesktopSettingsClient;
use gateway_endpoint::GatewayEndpoint;

pub async fn reveal_gateway_path(endpoint: &GatewayEndpoint, path: &str) -> Result<(), String> {
    open_gateway_path(endpoint, path, FileManagerAction::Reveal).await
}

pub async fn open_gateway_text_file(endpoint: &GatewayEndpoint, path: &str) -> Result<(), String> {
    open_gateway_path(endpoint, path, FileManagerAction::OpenTextFile).await
}

pub async fn open_gateway_directory(endpoint: &GatewayEndpoint, path: &str) -> Result<(), String> {
    open_gateway_path(endpoint, path, FileManagerAction::OpenDirectory).await
}

pub async fn open_gateway_file(endpoint: &GatewayEndpoint, path: &str) -> Result<(), String> {
    open_gateway_path(endpoint, path, FileManagerAction::OpenFile).await
}

pub async fn open_gateway_path(
    endpoint: &GatewayEndpoint,
    path: &str,
    action: FileManagerAction,
) -> Result<(), String> {
    let transport = gateway_http::GatewayTransport::new(endpoint.clone())?;
    GatewayDesktopSettingsClient::new(transport).file_manager_open(path, action).await
}
