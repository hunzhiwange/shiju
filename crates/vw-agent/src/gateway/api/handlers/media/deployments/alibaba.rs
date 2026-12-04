//! Published media operations for Alibaba Model Studio pay-as-you-go deployments.

use llm_runtime::aisdk::media::{
    MediaEndpoint, MediaProtocol, deployment_url, is_dashscope_compatible,
};
use model_types::{Info, Model};
use reqwest::Url;

use super::{Cap, MediaModel, Route, compatible, deployment_id, operation};

#[cfg(test)]
#[path = "alibaba_tests.rs"]
mod tests;

struct NativeModel {
    id: &'static str,
    endpoint: &'static str,
    capabilities: &'static [Cap],
}

const NATIVE_MODELS: &[NativeModel] = &[
    NativeModel {
        id: "qwen-image-3.0",
        endpoint: "dashscope-image",
        capabilities: &[Cap::ImageGeneration, Cap::ImageEdit],
    },
    NativeModel {
        id: "qwen-image-3.0-pro",
        endpoint: "dashscope-image",
        capabilities: &[Cap::ImageGeneration, Cap::ImageEdit],
    },
    NativeModel {
        id: "wan2.6-t2v",
        endpoint: "dashscope-video",
        capabilities: &[Cap::VideoGeneration],
    },
    NativeModel {
        id: "wan2.7-t2v",
        endpoint: "dashscope-video",
        capabilities: &[Cap::VideoGeneration],
    },
    NativeModel {
        id: "cosyvoice-v3-flash",
        endpoint: "bailian-cosyvoice",
        capabilities: &[Cap::TextToSpeech],
    },
    NativeModel {
        id: "cosyvoice-v3-plus",
        endpoint: "bailian-cosyvoice",
        capabilities: &[Cap::TextToSpeech],
    },
    NativeModel { id: "qwen3-asr-flash", endpoint: "dashscope-asr", capabilities: &[Cap::FileAsr] },
];

pub(super) fn is_provider(id: &str) -> bool {
    matches!(id, "alibaba" | "alibaba-cn")
}

fn native_models(provider: &str) -> impl Iterator<Item = &'static NativeModel> {
    // The CosyVoice HTTP SSE contract used here is documented for Beijing.
    let speech_enabled = provider == "alibaba-cn";
    NATIVE_MODELS
        .iter()
        .filter(move |native| native.endpoint != "bailian-cosyvoice" || speech_enabled)
}

pub(super) fn endpoint_type(model: &Model) -> Option<&'static str> {
    if MediaProtocol::ChatVision.supports_native_video(&model.provider_id, &model.api.id) {
        return Some("chat-completions");
    }
    native_models(&model.provider_id)
        .find(|native| native.id == model.api.id)
        .map(|native| native.endpoint)
}

pub(super) struct Deployment<'a> {
    base: Url,
    model: &'a Model,
    key: String,
}

pub(super) async fn deployment<'a>(
    provider: &'a Info,
    ambient_key: Option<&str>,
) -> Option<Deployment<'a>> {
    if !is_provider(&provider.id) {
        return None;
    }
    let (model, base) = provider
        .models
        .values()
        .filter_map(|model| {
            let base = deployment_url(&model.api.url)?;
            (model.provider_id == provider.id
                && compatible(model)
                && is_dashscope_compatible(&provider.id, &base))
            .then_some((model, base))
        })
        .min_by(|(a, _), (b, _)| a.id.cmp(&b.id))?;
    let key = if model.connection().is_some() {
        crate::provider::connections::relay::dashscope_media_key(model).await?
    } else {
        ambient_key.filter(|key| !key.starts_with("sk-sp-"))?.to_owned()
    };
    Some(Deployment { base, model, key })
}

impl Deployment<'_> {
    pub(super) fn key_for(&self, model: &Model, base: &Url) -> Option<&str> {
        let same_connection = match (self.model.connection(), model.connection()) {
            (None, None) => true,
            (Some(expected), Some(actual)) => {
                expected.id == actual.id && expected.revision == actual.revision
            }
            _ => false,
        };
        (self.base.as_str().trim_end_matches('/') == base.as_str().trim_end_matches('/')
            && self.model.api.adapter == model.api.adapter
            && same_connection)
            .then_some(self.key.as_str())
    }

    pub(super) fn extend_routes(
        &self,
        provider: &Info,
        configured_provider: Option<&serde_json::Value>,
        selected: Option<&(String, String)>,
        routes: &mut Vec<Route>,
    ) {
        let deployment = deployment_id(&provider.id, &self.base);
        if selected.is_some_and(|(id, _)| *id != deployment) {
            return;
        }
        let overrides = configured_provider
            .and_then(|provider| provider.get("models"))
            .and_then(serde_json::Value::as_object);
        for native in native_models(&provider.id) {
            // The chat discovery endpoint can omit models served by native media endpoints.
            // Leave existing model entries and explicit overrides to the regular projection.
            if provider.models.contains_key(native.id)
                || overrides.is_some_and(|models| models.contains_key(native.id))
            {
                continue;
            }
            let Some(protocol) = MediaProtocol::from_endpoint_type(native.endpoint) else {
                continue;
            };
            let Some(endpoint) = MediaEndpoint::for_dashscope(
                protocol,
                &provider.id,
                native.id,
                self.base.clone(),
                self.key.clone(),
            ) else {
                continue;
            };
            for &capability in native.capabilities {
                if selected.is_some_and(|(_, model)| model != native.id)
                    && capability != Cap::FileAsr
                {
                    continue;
                }
                routes.push(Route {
                    provider_id: provider.id.clone(),
                    model: MediaModel {
                        deployment_id: deployment.clone(),
                        model_id: native.id.into(),
                        display_name: native.id.into(),
                        operations: vec![operation(capability)],
                    },
                    capability,
                    endpoint: endpoint.clone(),
                });
            }
        }
    }
}
