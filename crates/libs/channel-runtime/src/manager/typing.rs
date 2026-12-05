//! 代理处理任务期间的通道输入状态刷新与取消清理。

use super::*;

/// 周期性刷新输入状态，跳过错过的 tick，避免延迟后集中发送。
/// 取消令牌触发后退出循环并尝试停止输入状态；发送失败仅记调试日志。
/// 调用方应取消令牌并等待任务完成，以便执行清理。
pub fn spawn_scoped_typing_task(
    channel: Arc<dyn Channel>,
    recipient: String,
    cancellation_token: CancellationToken,
) -> tokio::task::JoinHandle<()> {
    let stop_signal = cancellation_token;
    let refresh_interval = Duration::from_secs(CHANNEL_TYPING_REFRESH_INTERVAL_SECS);

    agent_util::spawn(async move {
        let mut interval = tokio::time::interval(refresh_interval);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                () = stop_signal.cancelled() => break,
                _ = interval.tick() => {
                    if let Err(e) = channel.start_typing(&recipient).await {
                        tracing::debug!("Failed to start typing on {}: {e}", channel.name());
                    }
                }
            }
        }

        if let Err(e) = channel.stop_typing(&recipient).await {
            tracing::debug!("Failed to stop typing on {}: {e}", channel.name());
        }
    })
}

#[cfg(test)]
#[path = "typing_tests.rs"]
mod typing_tests;
