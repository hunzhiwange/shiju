use crate::embeddings;
use agent_config::runtime_schema::{EmbeddingRouteConfig, KnowledgeConfig};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedEmbeddingConfig {
    pub provider: String,
    pub model: String,
    pub dimensions: usize,
    api_key: Option<String>,
}

impl std::fmt::Debug for ResolvedEmbeddingConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedEmbeddingConfig")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("dimensions", &self.dimensions)
            .finish_non_exhaustive()
    }
}

impl ResolvedEmbeddingConfig {
    pub fn api_key_configured(&self) -> bool {
        self.api_key.as_deref().map(str::trim).is_some_and(|value| !value.is_empty())
    }

    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref().map(str::trim).filter(|value| !value.is_empty())
    }

    pub fn set_api_key(&mut self, api_key: Option<String>) {
        self.api_key = api_key.and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        });
    }
}

pub fn resolve_embedding_config(
    config: &KnowledgeConfig,
    embedding_routes: &[EmbeddingRouteConfig],
    api_key: Option<&str>,
) -> ResolvedEmbeddingConfig {
    let fallback_api_key =
        api_key.map(str::trim).filter(|value| !value.is_empty()).map(str::to_string);

    let fallback = ResolvedEmbeddingConfig {
        provider: config.embedding_provider.trim().to_string(),
        model: config.embedding_model.trim().to_string(),
        dimensions: config.embedding_dimensions,
        api_key: fallback_api_key.clone(),
    };

    let Some(hint) = config
        .embedding_model
        .strip_prefix("hint:")
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return fallback;
    };

    let Some(route) = embedding_routes.iter().find(|route| route.hint.trim() == hint) else {
        tracing::warn!(
            hint,
            "Unknown embedding route hint; falling back to knowledge embedding settings"
        );
        return fallback;
    };

    let provider = route.provider.trim();
    let model = route.model.trim();
    let dimensions = route.dimensions.unwrap_or(config.embedding_dimensions);

    if provider.is_empty() || model.is_empty() || dimensions == 0 {
        tracing::warn!(
            hint,
            "Invalid embedding route configuration; falling back to knowledge embedding settings"
        );
        return fallback;
    }

    let routed_api_key = route
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|value: &&str| !value.is_empty())
        .map(|value| value.to_string());

    ResolvedEmbeddingConfig {
        provider: provider.to_string(),
        model: model.to_string(),
        dimensions,
        api_key: routed_api_key.or(fallback_api_key),
    }
}

pub fn create_embedding_provider_with_routes(
    config: &KnowledgeConfig,
    embedding_routes: &[EmbeddingRouteConfig],
    api_key: Option<&str>,
) -> (Arc<dyn embeddings::EmbeddingProvider>, ResolvedEmbeddingConfig) {
    let resolved = resolve_embedding_config(config, embedding_routes, api_key);
    let embedder: Arc<dyn embeddings::EmbeddingProvider> =
        Arc::from(embeddings::create_embedding_provider(
            &resolved.provider,
            resolved.api_key.as_deref(),
            &resolved.model,
            resolved.dimensions,
        ));
    (embedder, resolved)
}
