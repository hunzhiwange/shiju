use super::{Error, fields as floor};
use serde_json::Value;
use toml_edit::{DocumentMut, Item, Table, TableLike, Value as TomlValue};
const MODEL_CATALOG_JSON: &str = "model_catalog_json";
fn foreign_catalog(doc: &DocumentMut) -> Option<&TomlValue> {
    doc.get(MODEL_CATALOG_JSON).and_then(Item::as_value).filter(|v| {
        v.as_str().is_some_and(|p| {
            std::path::Path::new(p).file_name().and_then(|n| n.to_str())
                != Some("cc-switch-model-catalog.json")
        })
    })
}
const BUILT_IN_IDS: &[&str] = &["openai", "ollama", "lmstudio"];
const RESERVED_TABLE_IDS: &[&str] = &["openai", "ollama", "lmstudio"];
pub const ROW_TOP_FIELDS: &[&str] = &[
    "model",
    "review_model",
    "model_reasoning_effort",
    "plan_mode_reasoning_effort",
    "disable_response_storage",
];

fn is_built_in_id(id: &str) -> bool {
    BUILT_IN_IDS.contains(&id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteAuth {
    EnvKey,
    Bearer,
    Headers,
    None,
}

pub fn requires_openai_auth(auth: RouteAuth, login_on_disk: bool) -> bool {
    matches!(auth, RouteAuth::EnvKey | RouteAuth::Bearer) && login_on_disk
}

#[derive(Debug, Clone)]
pub enum Route {
    Official,
    Custom { table: Table, auth: RouteAuth },
    BuiltIn { id: String },
    Default,
}

#[derive(Debug, Clone)]
pub struct CodexProjection {
    pub route: Route,
    pub top: Vec<(String, TomlValue)>,
    pub nested: Vec<(Vec<String>, TomlValue)>,
    pub exclusive: Vec<(String, TomlValue)>,
}

pub struct RowInput<'a> {
    pub settings: &'a Value,
    pub official: bool,
}

impl CodexProjection {
    pub fn of(input: &RowInput<'_>) -> Result<Self, Error> {
        let settings = input.settings.as_object().ok_or(Error::Shape)?;
        if !settings.contains_key("auth") {
            return Err(Error::Shape);
        }
        let config_text = settings.get("config").and_then(Value::as_str).unwrap_or("");
        let doc = config_text.parse::<DocumentMut>().map_err(|_| Error::Shape)?;

        let mut top: Vec<(String, TomlValue)> = ROW_TOP_FIELDS
            .iter()
            .filter_map(|key| {
                let value = doc.get(key)?.as_value()?.clone();
                Some(((*key).to_string(), undecorated(value)))
            })
            .collect();
        if let Some(pointer) = foreign_catalog(&doc) {
            top.push((MODEL_CATALOG_JSON.to_string(), undecorated(pointer.clone())));
        }
        let nested = floor::CODEX_FLOOR_NESTED
            .iter()
            .filter_map(|segments| {
                let value = value_at(doc.as_table(), segments)?.clone();
                Some((segments.iter().map(|s| (*s).to_string()).collect(), undecorated(value)))
            })
            .collect();
        let exclusive = floor::CODEX_EXCLUSIVE_TOP
            .iter()
            .filter_map(|key| {
                let value = doc.get(key)?.as_value()?.clone();
                Some(((*key).to_string(), undecorated(value)))
            })
            .collect();

        let route = if input.official { Route::Official } else { third_party_route(&doc, input)? };
        Ok(Self { route, top, nested, exclusive })
    }
}

fn undecorated(mut value: TomlValue) -> TomlValue {
    value.decor_mut().clear();
    value
}

fn value_at<'a>(root: &'a Table, segments: &[&str]) -> Option<&'a TomlValue> {
    let (last, parents) = segments.split_last()?;
    let mut current: &dyn TableLike = root;
    for segment in parents {
        current = current.get(segment)?.as_table_like()?;
    }
    current.get(last)?.as_value()
}

fn non_empty_str(item: Option<&Item>) -> Option<String> {
    item.and_then(Item::as_str).map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

fn to_table(item: &Item) -> Option<Table> {
    let mut table = match item {
        Item::Table(table) => table.clone(),
        Item::Value(TomlValue::InlineTable(inline)) => inline.clone().into_table(),
        _ => return None,
    };
    table.decor_mut().clear();
    table.set_implicit(false);
    table.set_dotted(false);
    for (_, value) in table.iter_mut() {
        if let Some(value) = value.as_value_mut() {
            value.decor_mut().clear();
        }
    }
    table.sort_values_by(|_, _, _, _| std::cmp::Ordering::Equal);
    Some(table)
}

fn table_bool(table: &dyn TableLike, key: &str) -> bool {
    table.get(key).and_then(Item::as_bool).unwrap_or(false)
}

fn declares_authorization_header(item: Option<&Item>) -> bool {
    item.and_then(Item::as_table_like)
        .is_some_and(|table| table.iter().any(|(key, _)| key.eq_ignore_ascii_case("authorization")))
}

fn declared_auth(table: &dyn TableLike) -> Option<RouteAuth> {
    if table.get("env_key").is_some() {
        return Some(RouteAuth::EnvKey);
    }
    if table.get("auth").is_some() {
        return Some(RouteAuth::Headers);
    }
    let requires = table_bool(table, "requires_openai_auth");
    if !requires
        && (declares_authorization_header(table.get("http_headers"))
            || declares_authorization_header(table.get("env_http_headers")))
    {
        return Some(RouteAuth::Headers);
    }
    None
}

fn third_party_route(doc: &DocumentMut, input: &RowInput<'_>) -> Result<Route, Error> {
    if doc.as_table().is_empty() && row_key(doc, None, input).is_some() {
        return Err(Error::Shape);
    }
    let providers = doc.get("model_providers").and_then(Item::as_table_like);
    let selector = non_empty_str(doc.get("model_provider"));
    if matches!(selector.as_deref(), Some("amazon-bedrock" | "amazon-bedrock-runtime")) {
        return Err(Error::Shape);
    }
    let row_table = |id: &str| providers.and_then(|p| p.get(id)).and_then(to_table);

    let (table, fallback_name) = match selector.as_deref() {
        Some(id) if !is_built_in_id(id) => match row_table(id) {
            Some(table) => (table, id.to_string()),
            None => return Err(Error::Shape),
        },
        Some(id) if RESERVED_TABLE_IDS.contains(&id) && row_table(id).is_some() => {
            let mut table = row_table(id).expect("checked above");
            table.insert("wire_api", toml_edit::value("responses"));
            (table, "Custom".to_string())
        }
        None | Some("openai") => match non_empty_str(doc.get("openai_base_url")) {
            Some(base_url) => {
                let mut table = Table::new();
                table.insert("name", toml_edit::value("Custom"));
                table.insert("base_url", toml_edit::value(base_url));
                table.insert("wire_api", toml_edit::value("responses"));
                (table, "Custom".to_string())
            }
            None if selector.is_none() => match non_empty_str(doc.get("base_url")) {
                Some(base_url) => {
                    let mut table = Table::new();
                    table.insert("name", toml_edit::value("Custom"));
                    table.insert("base_url", toml_edit::value(base_url));
                    table.insert("wire_api", toml_edit::value("responses"));
                    (table, "Custom".to_string())
                }
                None => return default_route(doc, input),
            },
            None => return built_in_route("openai", doc, input),
        },
        Some(id) => return built_in_route(id, doc, input),
    };
    if table.contains_key("aws") {
        return Err(Error::Shape);
    }
    custom_route(table, &fallback_name, doc, input)
}

fn row_key(doc: &DocumentMut, table: Option<&Table>, input: &RowInput<'_>) -> Option<String> {
    input
        .settings
        .get("auth")
        .and_then(|auth| auth.get("OPENAI_API_KEY"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .or_else(|| table.and_then(|table| non_empty_str(table.get("experimental_bearer_token"))))
        .or_else(|| non_empty_str(doc.get("experimental_bearer_token")))
}

fn keyless_fallback_error() -> Error {
    Error::Keyless
}

fn custom_route(
    mut table: Table,
    fallback_name: &str,
    doc: &DocumentMut,
    input: &RowInput<'_>,
) -> Result<Route, Error> {
    if non_empty_str(table.get("name")).is_none() {
        table.insert("name", toml_edit::value(fallback_name));
    }
    let key = row_key(doc, Some(&table), input);
    let auth = match declared_auth(&table) {
        Some(declared) => declared,
        None => match key {
            Some(key) => {
                table.insert("experimental_bearer_token", toml_edit::value(key));
                RouteAuth::Bearer
            }
            None => {
                let requires = table_bool(&table, "requires_openai_auth");
                let rerouted =
                    doc.get("openai_base_url").is_some() && doc.get("model_providers").is_none();
                if requires || rerouted {
                    return Err(keyless_fallback_error());
                }
                if table.get("query_params").is_some()
                    || declares_authorization_header(table.get("http_headers"))
                    || declares_authorization_header(table.get("env_http_headers"))
                {
                    RouteAuth::Headers
                } else {
                    RouteAuth::None
                }
            }
        },
    };
    if matches!(auth, RouteAuth::Headers | RouteAuth::None) {
        table.remove("requires_openai_auth");
    }
    Ok(Route::Custom { table, auth })
}

fn built_in_route(
    id: &str,
    doc: &DocumentMut,
    input: &RowInput<'_>,
) -> Result<Route, Error> {
    if id == "openai" {
        return match row_key(doc, None, input) {
            Some(_) => Err(no_token_slot_error()),
            None => Err(keyless_fallback_error()),
        };
    }
    Ok(Route::BuiltIn { id: id.to_string() })
}

fn no_token_slot_error() -> Error {
    Error::Shape
}

fn default_route(_doc: &DocumentMut, _input: &RowInput<'_>) -> Result<Route, Error> {
    Ok(Route::Default)
}
