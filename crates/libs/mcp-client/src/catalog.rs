//! 有界工具目录分页；拒绝循环游标，不返回不完整目录。
use anyhow::{Result, bail};
use rmcp::{
    Peer, RoleClient,
    model::{PaginatedRequestParam, Tool},
};
use std::{collections::HashSet, time::Duration};

pub const DEFAULT_STARTUP_TIMEOUT: Duration = Duration::from_secs(30);

pub async fn list_tools(peer: &Peer<RoleClient>) -> Result<Vec<Tool>> {
    list_tools_with_timeout(peer, DEFAULT_STARTUP_TIMEOUT).await
}

pub(crate) async fn list_tools_with_timeout(peer: &Peer<RoleClient>, timeout: Duration) -> Result<Vec<Tool>> {
    collect_with_timeout("tools/list", timeout, |cursor| async move {
        let page = peer.list_tools(Some(PaginatedRequestParam { cursor })).await?;
        Ok((page.tools, page.next_cursor))
    })
    .await
}
pub async fn collect<T, F, Fut>(method: &str, fetch: F) -> Result<Vec<T>>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<(Vec<T>, Option<String>)>>,
{
    collect_with_timeout(method, DEFAULT_STARTUP_TIMEOUT, fetch).await
}

async fn collect_with_timeout<T, F, Fut>(method: &str, timeout: Duration, mut fetch: F) -> Result<Vec<T>>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<(Vec<T>, Option<String>)>>,
{
    tokio::time::timeout(timeout, async {
        let mut tools = Vec::new();
        let mut cursor = None;
        let mut seen = HashSet::new();
        for _ in 0..100 {
            let (items, next_cursor) = fetch(cursor).await?;
            if items.len() > 2048_usize.saturating_sub(tools.len()) {
                bail!("{method} exceeded the catalog limit of 2048 items");
            }
            tools.extend(items);
            let Some(next) = next_cursor else {
                return Ok(tools);
            };
            if next.len() > 64 * 1024 {
                bail!("{method} pagination cursor exceeds 65536 bytes");
            }
            if !seen.insert(next.clone()) {
                bail!("{method} returned a repeated pagination cursor");
            }
            cursor = Some(next);
        }
        bail!("{method} exceeded the pagination limit of 100 pages")
    })
    .await
    .map_err(|_| anyhow::anyhow!("{method} pagination timed out"))?
}
