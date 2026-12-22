use async_trait::async_trait;

mod alibaba;
#[cfg(not(target_arch = "wasm32"))]
pub mod catalog;

pub use alibaba::AlibabaEmbedding;

const ALIBABA_EMBEDDING_BASE_URL: &str = "https://dashscope-intl.aliyuncs.com/compatible-mode/v1";
const ALIBABA_CN_EMBEDDING_BASE_URL: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";

mod provider;
pub use provider::{
    EmbeddingProvider, EmbeddingProviderBounds, NoopEmbedding,
};

pub struct OpenAiEmbedding {
    pub base_url: String,
    api_key: String,
    model: String,
    dims: usize,
}

impl OpenAiEmbedding {
    pub fn new(base_url: &str, api_key: &str, model: &str, dims: usize) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
            dims,
        }
    }

    fn http_client(&self) -> reqwest::Client {
        agent_config::schema::build_runtime_proxy_client("knowledge.embeddings")
    }

    fn has_explicit_api_path(&self) -> bool {
        let Ok(url) = reqwest::Url::parse(&self.base_url) else {
            return false;
        };

        let path = url.path().trim_end_matches('/');
        !path.is_empty() && path != "/"
    }

    fn has_embeddings_endpoint(&self) -> bool {
        let Ok(url) = reqwest::Url::parse(&self.base_url) else {
            return false;
        };

        url.path().trim_end_matches('/').ends_with("/embeddings")
    }

    pub fn embeddings_url(&self) -> String {
        if self.has_embeddings_endpoint() {
            return self.base_url.clone();
        }

        if self.has_explicit_api_path() {
            format!("{}/embeddings", self.base_url)
        } else {
            format!("{}/v1/embeddings", self.base_url)
        }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl EmbeddingProvider for OpenAiEmbedding {
    fn name(&self) -> &str {
        "openai"
    }

    fn dimensions(&self) -> usize {
        self.dims
    }

    async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }

        let body = serde_json::json!({
            "model": self.model,
            "input": texts,
        });

        let resp = self
            .http_client()
            .post(self.embeddings_url())
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            anyhow::bail!("Embedding API error {status}: {text}");
        }

        let json: serde_json::Value = resp.json().await?;

        let data = json
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| anyhow::anyhow!("Invalid embedding response: missing 'data'"))?;

        let mut embeddings = Vec::with_capacity(data.len());

        for item in ordered_items(data)? {
            let embedding = item
                .get("embedding")
                .and_then(|e| e.as_array())
                .ok_or_else(|| anyhow::anyhow!("Invalid embedding item"))?;

            #[allow(clippy::cast_possible_truncation)]
            let vec: Vec<f32> =
                embedding.iter().filter_map(|v| v.as_f64().map(|f| f as f32)).collect();

            embeddings.push(vec);
        }

        Ok(embeddings)
    }
}

pub fn create_embedding_provider(
    provider: &str,
    api_key: Option<&str>,
    model: &str,
    dims: usize,
) -> Box<dyn EmbeddingProvider> {
    let provider = provider.trim();
    let normalized_provider = provider.to_ascii_lowercase();
    match normalized_provider.as_str() {
        #[cfg(not(target_arch = "wasm32"))]
        "catalog" => Box::new(catalog::CatalogEmbedding { model: model.to_owned(), dimensions: dims }),
        "openai" => {
            let key = api_key.unwrap_or("");
            Box::new(OpenAiEmbedding::new("https://api.openai.com", key, model, dims))
        }
        "openrouter" => {
            let key = api_key.unwrap_or("");
            Box::new(OpenAiEmbedding::new("https://openrouter.ai/api/v1", key, model, dims))
        }
        "alibaba" => {
            let key = api_key.unwrap_or("");
            Box::new(AlibabaEmbedding::new("alibaba", ALIBABA_EMBEDDING_BASE_URL, key, model, dims))
        }
        "alibaba-cn" => {
            let key = api_key.unwrap_or("");
            Box::new(AlibabaEmbedding::new(
                "alibaba-cn",
                ALIBABA_CN_EMBEDDING_BASE_URL,
                key,
                model,
                dims,
            ))
        }
        _ if provider.starts_with("custom:") => {
            let base_url = provider.strip_prefix("custom:").unwrap_or("");
            let key = api_key.unwrap_or("");
            Box::new(OpenAiEmbedding::new(base_url, key, model, dims))
        }
        _ => Box::new(NoopEmbedding),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

fn ordered_items(data: &[serde_json::Value]) -> anyhow::Result<Vec<&serde_json::Value>> {
    let mut items: Vec<_> = data.iter().collect();
    if items.iter().any(|item| item.get("index").is_some()) {
        items.sort_by_key(|item| item["index"].as_u64());
        for (position, item) in items.iter().enumerate() {
            anyhow::ensure!(
                item["index"].as_u64() == Some(position as u64),
                "invalid embedding response index"
            );
        }
    }
    Ok(items)
}
