//! 封装模型提供方相关状态与选择逻辑。

pub mod provider {
    pub use provider_resolution::{
        default_model, get_model, get_provider, invalidate_cache, list, list_for_settings,
    };
    pub use model_types::{
        ApiInfo, Capabilities, CapabilityIO, Info, InterleavedCapability, Model, ModelCost,
        ModelCostCache, ModelCostOver200k, ModelLimit, ModelNotFoundError, ParsedModelRef,
        ProviderSource, default_adapter,
    };
    pub use model_types::{parse_model, sort};
}

pub mod provider_models {
    pub use provider_model_cache::{get, invalidate_cache, refresh};
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod provider_tests;
