use serde_json::{Map, Value};
use std::collections::BTreeMap;
use vw_api_model_catalog::{ModelMetadataDto, ModelMetadataField, ModelMetadataProvenance};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct HermesModelFill {
    pub changes: Map<String, Value>,
    pub provenance: BTreeMap<ModelMetadataField, ModelMetadataProvenance>,
}

pub fn fill_hermes_model(
    model: &Map<String, Value>,
    resolved: &ModelMetadataDto,
) -> HermesModelFill {
    use ModelMetadataField::{ContextWindow, InputModalities};

    let mut fill = HermesModelFill::default();
    let mut add = |key: &str, field, value| {
        fill.changes.insert(key.into(), value);
        if let Some(source) = resolved.provenance.get(&field) {
            fill.provenance.insert(field, source.clone());
        }
    };

    if model.get("context_length").is_none_or(|value| {
        value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty())
    }) && let Some(window) = resolved.context_window.filter(|window| *window > 0)
    {
        add("context_length", ContextWindow, window.into());
    }

    if !model.contains_key("supports_vision")
        && resolved
            .input_modalities
            .as_ref()
            .is_some_and(|modalities| modalities.iter().any(|mode| mode == "image"))
    {
        add("supports_vision", InputModalities, true.into());
    }

    fill
}
