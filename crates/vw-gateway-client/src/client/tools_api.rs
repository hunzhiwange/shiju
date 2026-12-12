use super::GatewayClient;

impl GatewayClient {
    pub async fn tools_list(&self) -> Result<Vec<String>, String> {
        gateway_interaction::GatewayInteractionClient::new(self.transport().clone())
            .tools_list().await
    }
}
