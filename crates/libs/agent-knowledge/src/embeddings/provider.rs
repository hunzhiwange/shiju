use async_trait::async_trait;

#[cfg(not(target_arch = "wasm32"))]
pub trait EmbeddingProviderBounds: Send + Sync {}

#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> EmbeddingProviderBounds for T {}

#[cfg(target_arch = "wasm32")]
pub trait EmbeddingProviderBounds {}

#[cfg(target_arch = "wasm32")]
impl<T> EmbeddingProviderBounds for T {}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait EmbeddingProvider: EmbeddingProviderBounds {
    fn name(&self) -> &str;

    fn dimensions(&self) -> usize;

    async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>>;

    async fn embed_one(&self, text: &str) -> anyhow::Result<Vec<f32>> {
        let mut results = self.embed(&[text]).await?;
        results.pop().ok_or_else(|| anyhow::anyhow!("Empty embedding result"))
    }
}

pub struct NoopEmbedding;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl EmbeddingProvider for NoopEmbedding {
    fn name(&self) -> &str {
        "none"
    }

    fn dimensions(&self) -> usize {
        0
    }

    async fn embed(&self, _texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
#[path = "embeddings_tests.rs"]
mod tests;
