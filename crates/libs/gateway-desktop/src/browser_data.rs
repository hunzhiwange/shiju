use super::{ApiError, Extension, Json, TenantScope, run_desktop_settings_task};
use gateway_desktop_settings::browser::BrowserData;

const NAMESPACE: &str = "desktop.browser";

pub(super) async fn load(
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<BrowserData>, ApiError> {
    run_desktop_settings_task(move |store| {
        let raw = store
            .get(&tenant, NAMESPACE, tenant.user_id().as_ref())
            .map_err(|_| ApiError::internal("browser data unavailable"))?;
        raw.as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map(Option::unwrap_or_default)
            .map(Json)
            .map_err(|_| ApiError::internal("invalid browser data"))
    })
    .await
}

pub(super) async fn save(
    Extension(tenant): Extension<TenantScope>,
    Json(mut data): Json<BrowserData>,
) -> Result<Json<bool>, ApiError> {
    if !data.valid() {
        return Err(ApiError::bad_request("invalid browser data"));
    }
    let revision = data.revision;
    data.revision =
        revision.checked_add(1).ok_or_else(|| ApiError::bad_request("invalid revision"))?;
    run_desktop_settings_task(move |store| {
        store
            .update(&tenant, NAMESPACE, tenant.user_id().as_ref(), |raw| {
                let previous =
                    raw.map(serde_json::from_str::<BrowserData>).transpose()?.unwrap_or_default();
                if previous.revision != revision {
                    return Ok((Json(false), None));
                }
                Ok((Json(true), Some(serde_json::to_string(&data)?)))
            })
            .map_err(|_| ApiError::internal("could not save browser data"))
    })
    .await
}
