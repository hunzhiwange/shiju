use agent_config::runtime::Config;
use anyhow::Result;

use super::query_engine::QueryEngine;

pub async fn process_message<H: super::query_engine::QueryEngineHost>(config: Config, message: &str, session_id: &str) -> Result<String> {
    let mut engine = QueryEngine::<H>::new(config, session_id).await?;
    engine.submit_message(message).await
}
