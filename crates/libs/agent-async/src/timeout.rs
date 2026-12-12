use std::future::Future;
use std::time::Duration;

pub async fn with_timeout<T>(fut: impl Future<Output = T>, ms: u64) -> Result<T, String> {
    tokio::time::timeout(Duration::from_millis(ms), fut)
        .await
        .map_err(|_| format!("Operation timed out after {}ms", ms))
}
