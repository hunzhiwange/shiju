use super::EmbeddingProvider;
use std::{future::Future, pin::Pin, sync::OnceLock};

type Task<T> = Pin<Box<dyn Future<Output = anyhow::Result<T>> + Send>>;

pub struct Catalog {
    pub list: fn() -> Task<Vec<String>>,
    pub resolve: fn(String, usize) -> Task<Box<dyn EmbeddingProvider>>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub fn install(catalog: Catalog) {
    CATALOG.get_or_init(|| catalog);
}

pub async fn models() -> anyhow::Result<Vec<String>> {
    match CATALOG.get() {
        Some(host) => (host.list)().await,
        None => Ok(Vec::new()),
    }
}

pub async fn resolve(id: &str, dimensions: usize) -> anyhow::Result<Box<dyn EmbeddingProvider>> {
    let host = CATALOG.get().ok_or_else(|| anyhow::anyhow!("embedding catalog unavailable"))?;
    (host.resolve)(id.to_owned(), dimensions).await
}

pub(super) struct CatalogEmbedding {
    pub model: String,
    pub dimensions: usize,
}

#[async_trait::async_trait]
impl EmbeddingProvider for CatalogEmbedding {
    fn name(&self) -> &str {
        &self.model
    }
    fn dimensions(&self) -> usize {
        self.dimensions
    }
    async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
        resolve(&self.model, self.dimensions)
            .await?
            .embed(texts)
            .await
            .map_err(|_| anyhow::anyhow!("embedding request failed"))
    }
}
