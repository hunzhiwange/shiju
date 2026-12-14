use vw_gateway_client::GatewayClient;

pub fn local_home(client: &GatewayClient, host: &str) -> Option<String> {
    if host != local_app_auth::HOST_ID || !client.endpoint().is_loopback() {
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Some(directories::BaseDirs::new()?.home_dir().to_string_lossy().into_owned())
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}
