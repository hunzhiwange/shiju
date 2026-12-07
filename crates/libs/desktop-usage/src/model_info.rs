//! Usage projection of the gateway's resolved model metadata.

use crate::view_types::UsageModelInfo;
use model_types::{ModelCost, ModelLimit};
use serde_json::Value;

pub fn from_catalog(
    provider_id: &str,
    provider_name: &str,
    model_id: &str,
    model_name: &str,
    detail: &Value,
) -> Option<UsageModelInfo> {
    let limit: ModelLimit = serde_json::from_value(detail.get("limit")?.clone()).ok()?;
    let cost: Option<ModelCost> =
        detail.get("cost").and_then(|value| serde_json::from_value(value.clone()).ok());

    Some(UsageModelInfo {
        provider_id: provider_id.to_owned(),
        provider_name: provider_name.to_owned(),
        model_id: model_id.to_owned(),
        model_name: model_name.to_owned(),
        context_limit: limit.context,
        input_limit: model_state::effective_input_window(&limit),
        output_limit: limit.output,
        limit_is_default: model_state::is_default_model_limit(&limit),
        cost_input_per_million: cost.as_ref().map_or(0.0, |price| price.input),
        cost_output_per_million: cost.as_ref().map_or(0.0, |price| price.output),
        cost_cache_read_per_million: cost.as_ref().map_or(0.0, |price| price.cache.read),
        cost_cache_write_per_million: cost.as_ref().map_or(0.0, |price| price.cache.write),
    })
}
