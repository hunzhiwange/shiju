use async_trait::async_trait;

use super::QQChannel;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl channel_types::Channel for QQChannel {
    fn name(&self) -> &str {
        "qq"
    }

    async fn send(
        &self,
        message: &channel_types::SendMessage,
    ) -> anyhow::Result<()> {
        self.send_message(message).await
    }

    async fn listen(
        &self,
        tx: tokio::sync::mpsc::Sender<channel_types::ChannelMessage>,
    ) -> anyhow::Result<()> {
        self.listen_gateway(tx).await
    }

    async fn health_check(&self) -> bool {
        self.fetch_access_token().await.is_ok()
    }
}

#[cfg(test)]
#[path = "channel_impl_tests.rs"]
mod channel_impl_tests;
