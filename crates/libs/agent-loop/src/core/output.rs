use anyhow::Result;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;


use super::constants::STREAM_CHUNK_MIN_CHARS;
use super::errors::ToolLoopCancelled;



pub async fn update_thinking_progress(
    wire: &ProgressWire,on_delta: Option<&Sender<String>>, iteration: usize) {
    let Some(tx) = on_delta else {
        return;
    };

    let phase = if iteration == 0 {
        "💡 思考中\n".to_string()
    } else {
        format!("💡 思考中 (第{}轮)\n", iteration + 1)
    };
    let _ = tx.send(format!("{}{phase}", wire.progress)).await;
}

pub async fn update_tool_call_progress(
    wire: &ProgressWire,
    on_delta: Option<&Sender<String>>,
    tool_call_count: usize,
    llm_secs: u64,
) {
    let Some(tx) = on_delta else {
        return;
    };

    if tool_call_count == 0 {
        return;
    }

    let _ = tx
        .send(format!(
            "{}\u{1f4ac} Got {tool_call_count} tool call(s) ({llm_secs}s)\n", wire.progress
        ))
        .await;
}

pub async fn send_retry_progress(
    wire: &ProgressWire,on_delta: Option<&Sender<String>>) {
    let Some(tx) = on_delta else {
        return;
    };

    let _ = tx
        .send(format!(
            "{}\u{21bb} Retrying: response implied action without a verifiable tool call\n", wire.progress
        ))
        .await;
}

pub async fn stream_final_response(
    wire: &ProgressWire,
    display_text: &str,
    on_delta: Option<&Sender<String>>,
    cancellation_token: Option<&CancellationToken>,
) -> Result<()> {
    let Some(tx) = on_delta else {
        return Ok(());
    };

    let _ = tx.send(wire.clear.to_string()).await;

    let mut chunk = String::new();
    for word in display_text.split_inclusive(char::is_whitespace) {
        if cancellation_token.is_some_and(CancellationToken::is_cancelled) {
            return Err(ToolLoopCancelled.into());
        }
        chunk.push_str(word);
        if chunk.len() >= STREAM_CHUNK_MIN_CHARS
            && tx.send(std::mem::take(&mut chunk)).await.is_err()
        {
            return Ok(());
        }
    }

    if !chunk.is_empty() {
        let _ = tx.send(chunk).await;
    }

    Ok(())
}

pub struct ProgressWire { pub clear: &'static str, pub progress: &'static str }
