use agent_knowledge::embeddings::{OpenAiEmbedding, catalog};
use llm_runtime::aisdk::media::deployment_url;
use model_types::Model;

fn supported(model: &Model) -> bool {
    deployment_url(&model.api.url).is_some()
        && model.status == "active"
        && !model.api.id.trim().is_empty()
        && [&model.id, &model.api.id].iter().any(|id| {
            id.split(|c: char| !c.is_ascii_alphanumeric()).any(|part| {
                matches!(part.to_ascii_lowercase().as_str(), "embed" | "embedding" | "embeddings")
            })
        })
}

pub(super) fn install() {
    catalog::install(catalog::Catalog {
        list: || {
            Box::pin(async {
                let mut ids = Vec::new();
                for (provider, info) in agent_provider::provider::list().await? {
                    let has_key =
                        info.key.as_deref().is_some_and(provider_model_discovery::is_real_bearer);
                    for (id, model) in info.models {
                        if supported(&model) && (has_key || model.connection().is_some()) {
                            ids.push(format!("{provider}/{id}"));
                        }
                    }
                }
                ids.sort();
                Ok(ids)
            })
        },
        resolve: |id, dimensions| {
            Box::pin(async move {
                let (provider, name) =
                    id.split_once('/').ok_or_else(|| anyhow::anyhow!("invalid embedding model"))?;
                let info = agent_provider::provider::list_for_execution(Some(provider))
                    .await?
                    .remove(provider)
                    .ok_or_else(|| anyhow::anyhow!("embedding provider unavailable"))?;
                let model = info
                    .models
                    .get(name)
                    .filter(|m| supported(m))
                    .ok_or_else(|| anyhow::anyhow!("embedding model unavailable"))?;
                let key = if model.connection().is_some() {
                    super::connections::relay::bound_api_key(model).await
                } else {
                    info.key.filter(|key| provider_model_discovery::is_real_bearer(key))
                }
                .ok_or_else(|| anyhow::anyhow!("embedding connection unavailable"))?;
                Ok(Box::new(OpenAiEmbedding::new(&model.api.url, &key, &model.api.id, dimensions))
                    as Box<dyn agent_knowledge::embeddings::EmbeddingProvider>)
            })
        },
    });
}
