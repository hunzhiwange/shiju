pub async fn open_project(
    endpoint: gateway_endpoint::GatewayEndpoint,
    path: &str,
    target: &str,
) -> Result<(), String> {
    if target == "finder" {
        desktop_config::config_file_manager::open_gateway_directory(&endpoint, path).await
    } else {
        crate::session_gateway::gateway_external_open_async(endpoint, path, target).await
    }
}
