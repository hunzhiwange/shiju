use channel_types::{Channel, ChannelMessage, SendMessage};
#[cfg(target_arch = "wasm32")]
use async_trait::async_trait;
#[cfg(not(target_arch = "wasm32"))]
use tokio::io::{self, AsyncBufReadExt, BufReader};
#[cfg(not(target_arch = "wasm32"))]
use uuid::Uuid;

pub struct CliChannel;

impl CliChannel {
    pub fn new() -> Self {
        Self
    }
}

impl Default for CliChannel {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn listen_from_reader(
    reader: Box<dyn tokio::io::AsyncBufRead + Unpin + Send>,
    tx: tokio::sync::mpsc::Sender<ChannelMessage>,
) -> anyhow::Result<()> {
    let mut lines = reader.lines();

    while let Ok(Some(line)) = lines.next_line().await {
        let line = line.trim().to_string();

        if line.is_empty() {
            continue;
        }

        if line == "/quit" || line == "/exit" {
            break;
        }

        let msg = ChannelMessage {
            instance_id: "default".to_string(),
            id: Uuid::new_v4().to_string(),
            sender: "user".to_string(),
            reply_target: "user".to_string(),
            content: line,
            channel: "cli".to_string(),
            timestamp: unix_timestamp_secs(std::time::SystemTime::now()),
            thread_ts: None,
        };

        if tx.send(msg).await.is_err() {
            break;
        }
    }

    Ok(())
}

fn write_cli_message(message: &SendMessage) {
    use std::io::Write;

    let mut stdout = std::io::stdout();
    stdout.write_all(message.content.as_bytes()).expect("failed to write cli message");
    stdout.write_all(b"\n").expect("failed to write cli newline");
}

fn unix_timestamp_secs(now: std::time::SystemTime) -> u64 {
    now.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(not(target_arch = "wasm32"))]
impl Channel for CliChannel {
    fn name(&self) -> &str {
        "cli"
    }

    fn send<'life0, 'life1, 'async_trait>(
        &'life0 self,
        message: &'life1 SendMessage,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = anyhow::Result<()>> + Send + 'async_trait>,
    >
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            write_cli_message(message);
            Ok(())
        })
    }

    fn listen<'life0, 'async_trait>(
        &'life0 self,
        tx: tokio::sync::mpsc::Sender<ChannelMessage>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = anyhow::Result<()>> + Send + 'async_trait>,
    >
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        Box::pin(async move {
            let stdin = io::stdin();
            let reader = Box::new(BufReader::new(stdin));
            listen_from_reader(reader, tx).await
        })
    }
}

#[cfg(target_arch = "wasm32")]
#[async_trait(?Send)]
impl Channel for CliChannel {
    fn name(&self) -> &str {
        "cli"
    }

    async fn send(&self, message: &SendMessage) -> anyhow::Result<()> {
        write_cli_message(message);
        Ok(())
    }

    async fn listen(&self, _tx: tokio::sync::mpsc::Sender<ChannelMessage>) -> anyhow::Result<()> {
        std::future::pending::<()>().await;
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
