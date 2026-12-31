use serde::Deserialize;
use serde::de::{DeserializeSeed, Error as DeError, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock};
use tracing::debug;

pub use model_catalog_types::{
    Model, ModelCost, ModelCostOver200k, ModelInterleaved, ModelLimit, ModelModalities,
    ModelProviderInfo, Provider,
};

pub use model_reasoning::ReasoningOption;

const BUNDLED_MODELS_TEXT: &str = include_str!("../assets/model/api.json");
const BUNDLED_SHIJU_MODELS_TEXT: &str = include_str!("../assets/model/shiju.json");

static BUNDLED_MODELS_CACHE: OnceLock<Arc<HashMap<String, Provider>>> = OnceLock::new();
static BUNDLED_SHIJU_PROVIDER: OnceLock<Option<Provider>> = OnceLock::new();

pub fn shiju_model_metadata<'a>(
    catalog: &'a HashMap<String, Provider>,
    model_id: &str,
) -> Option<&'a Model> {
    [
        "shiju",
        "alibaba-cn",
        "alibaba-token-plan-cn",
        "moonshotai-cn",
        "deepseek",
        "zhipuai",
        "alibaba",
        "alibaba-token-plan",
        "moonshotai",
        "hyper",
    ]
    .into_iter()
    .find_map(|provider| catalog.get(provider)?.models.get(model_id))
}

#[derive(Deserialize)]
struct ProvidersWrapper {
    providers: HashMap<String, Provider>,
}

#[derive(Deserialize)]
struct DataWrapper {
    data: HashMap<String, Provider>,
}

struct DirectProviderMapSeed<'a> {
    saw_wrapper_key: &'a mut bool,
}

impl<'de> DeserializeSeed<'de> for DirectProviderMapSeed<'_> {
    type Value = HashMap<String, Provider>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct DirectProviderMapVisitor<'a> {
            saw_wrapper_key: &'a mut bool,
        }

        impl<'de> Visitor<'de> for DirectProviderMapVisitor<'_> {
            type Value = HashMap<String, Provider>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a map of providers")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut providers = HashMap::with_capacity(map.size_hint().unwrap_or(0));
                while let Some(key) = map.next_key::<String>()? {
                    if key == "providers" || key == "data" {
                        *self.saw_wrapper_key = true;
                        return Err(A::Error::custom("encountered wrapper key"));
                    }
                    let provider = map.next_value::<Provider>()?;
                    providers.insert(key, provider);
                }
                Ok(providers)
            }
        }

        deserializer
            .deserialize_map(DirectProviderMapVisitor { saw_wrapper_key: self.saw_wrapper_key })
    }
}

struct OptionalProviderMap(Option<HashMap<String, Provider>>);

impl<'de> Deserialize<'de> for OptionalProviderMap {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct OptionalProviderMapVisitor;

        impl<'de> Visitor<'de> for OptionalProviderMapVisitor {
            type Value = OptionalProviderMap;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a provider map or any JSON value")
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_string<E>(self, _: String) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(OptionalProviderMap(None))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptionalProviderMap(None))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut providers = HashMap::with_capacity(map.size_hint().unwrap_or(0));
                while let Some((key, provider)) = map.next_entry::<String, Provider>()? {
                    providers.insert(key, provider);
                }
                Ok(OptionalProviderMap(Some(providers)))
            }
        }

        deserializer.deserialize_any(OptionalProviderMapVisitor)
    }
}

enum WrapperKind {
    Providers(HashMap<String, Provider>),
    Data(HashMap<String, Provider>),
}

struct WrapperPayload(Option<WrapperKind>);

impl<'de> Deserialize<'de> for WrapperPayload {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct WrapperVisitor;

        impl<'de> Visitor<'de> for WrapperVisitor {
            type Value = WrapperPayload;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a wrapped provider object")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut providers = None;
                let mut data = None;
                while let Some(key) = map.next_key::<Cow<'de, str>>()? {
                    match key.as_ref() {
                        "providers" => {
                            providers = map.next_value::<OptionalProviderMap>()?.0;
                        }
                        "data" if providers.is_none() => {
                            data = map.next_value::<OptionalProviderMap>()?.0;
                        }
                        _ => {
                            let _ = map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                let selected =
                    providers.map(WrapperKind::Providers).or_else(|| data.map(WrapperKind::Data));
                Ok(WrapperPayload(selected))
            }
        }

        deserializer.deserialize_map(WrapperVisitor)
    }
}

pub fn parse_models_text(label: &str, text: &str) -> Option<HashMap<String, Provider>> {
    let trimmed = text.trim_start_matches([' ', '\t', '\r', '\n']);
    match trimmed.as_bytes().first().copied() {
        Some(b'{') => {
            let mut saw_wrapper_key = false;
            let mut deserializer = serde_json::Deserializer::from_str(text);
            match (DirectProviderMapSeed { saw_wrapper_key: &mut saw_wrapper_key })
                .deserialize(&mut deserializer)
                .and_then(|providers| deserializer.end().map(|()| providers))
            {
                Ok(json) => {
                    debug!(kind = "object", providers = json.len(), "{label}_parsed");
                    return Some(json);
                }
                Err(err) if !saw_wrapper_key && !err.is_data() => {
                    debug!("{label}_parse_invalid");
                    return None;
                }
                Err(_) => {}
            }

            match serde_json::from_str::<WrapperPayload>(text) {
                Ok(WrapperPayload(Some(WrapperKind::Providers(json)))) => {
                    debug!(kind = "object", providers = json.len(), "{label}_parsed_wrapped");
                    return Some(json);
                }
                Ok(WrapperPayload(Some(WrapperKind::Data(json)))) => {
                    debug!(kind = "object", providers = json.len(), "{label}_parsed_data");
                    return Some(json);
                }
                Ok(WrapperPayload(None)) => {}
                Err(_) => {
                    if let Ok(wrapped) = serde_json::from_str::<ProvidersWrapper>(text) {
                        debug!(
                            kind = "object",
                            providers = wrapped.providers.len(),
                            "{label}_parsed_wrapped"
                        );
                        return Some(wrapped.providers);
                    }
                    if let Ok(wrapped) = serde_json::from_str::<DataWrapper>(text) {
                        debug!(
                            kind = "object",
                            providers = wrapped.data.len(),
                            "{label}_parsed_data"
                        );
                        return Some(wrapped.data);
                    }
                }
            }

            if saw_wrapper_key
                && let Ok(json) = serde_json::from_str::<HashMap<String, Provider>>(text)
            {
                debug!(kind = "object", providers = json.len(), "{label}_parsed");
                return Some(json);
            }

            debug!("{label}_parse_failed");
            None
        }
        Some(b'[') => match serde_json::from_str::<Vec<Provider>>(text) {
            Ok(list) => {
                let map = list
                    .into_iter()
                    .filter(|p| !p.id.is_empty())
                    .map(|p| (p.id.clone(), p))
                    .collect::<HashMap<_, _>>();
                debug!(kind = "array", providers = map.len(), "{label}_parsed_array");
                Some(map)
            }
            Err(_) => {
                debug!("{label}_parse_invalid");
                None
            }
        },
        _ => {
            debug!(kind = "other", "{label}_parse_shape");
            None
        }
    }
}

pub fn bundled_models_arc() -> Arc<HashMap<String, Provider>> {
    Arc::clone(BUNDLED_MODELS_CACHE.get_or_init(|| {
        let mut providers =
            parse_models_text("load_bundled", BUNDLED_MODELS_TEXT).unwrap_or_default();
        merge_bundled_shiju(&mut providers, "load_bundled");
        merge_bundled_protocols(&mut providers);
        Arc::new(providers)
    }))
}

pub fn bundled_models(label: &str) -> HashMap<String, Provider> {
    let _ = label;
    bundled_models_arc().as_ref().clone()
}

pub fn merge_bundled_protocols(providers: &mut HashMap<String, Provider>) {
    providers.retain(|id, provider| id != "amazon-bedrock" && provider.id != "amazon-bedrock");
    protocol_catalog::merge(providers);
}

#[path = "protocol_catalog.rs"]
mod protocol_catalog;

pub fn merge_bundled_shiju(providers: &mut HashMap<String, Provider>, label: &str) {
    let _ = label;
    let Some(shiju) = BUNDLED_SHIJU_PROVIDER.get_or_init(|| {
        parse_models_text("load_bundled_shiju", BUNDLED_SHIJU_MODELS_TEXT)
            .and_then(|mut overlay| overlay.remove("shiju"))
    }) else {
        return;
    };
    providers.insert("shiju".to_string(), shiju.clone());
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
