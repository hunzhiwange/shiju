//! Request options saved in native provider catalog records.
use serde_json::Value;
use vw_api_app_identity::AppId;
use vw_api_app_provider_base::validation::ProviderRequestOptions;
use vw_api_app_provider_edit::request_options::{RequestOptionsApplication, RequestOptionsView};

/// Extract the request options supported by the current provider catalog.
pub fn read_stored(value: &Value) -> Result<ProviderRequestOptions, &'static str> {
    let fields = value.as_object().ok_or("invalid stored application provider profile")?;
    let selected = ["cacheInjection", "requestHeaders", "apiKeyField"]
        .into_iter()
        .filter_map(|key| fields.get(key).map(|value| (key.to_owned(), value.clone())))
        .collect();
    serde_json::from_value(Value::Object(selected))
        .map_err(|_| "invalid stored application provider profile")
}

pub fn read(app: AppId, row: &Value) -> Result<ProviderRequestOptions, String> {
    let native = match app {
        AppId::Claude => "claude",
        AppId::Codex => "codex",
        _ => return Err("unsupported request options application".into()),
    };
    if !row.get(native).is_some_and(Value::is_object) {
        return Err("unsupported native request options record".into());
    }
    let options = match row.get("requestOptions") {
        Some(value) => read_stored(value)?,
        None => ProviderRequestOptions::default(),
    };
    super::validation::validate(app, &options)?;
    Ok(options)
}
pub fn view(app: AppId, row: &Value) -> Result<RequestOptionsView, String> {
    let options = read(app, row)?;
    Ok(RequestOptionsView {
        headers_configured: options.request_headers.as_ref().is_some_and(|v| !v.is_empty()),
        application: RequestOptionsApplication::NotApplied,
    })
}
pub fn update(app: AppId, row: &Value, incoming: &ProviderRequestOptions) -> Result<Value, String> {
    let old = read(app, row)?;
    let options = super::validation::merge(app, Some(&old), incoming)?;
    let mut updated = row.clone();
    updated.as_object_mut().ok_or("invalid stored application provider profile")?.insert(
        "requestOptions".into(),
        serde_json::to_value(options).map_err(|_| "invalid request options")?,
    );
    Ok(updated)
}
