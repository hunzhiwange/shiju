use super::{
    ApiError, Extension, GatewaySettingsStore, Json, Query, TenantScope, run_desktop_settings_task,
};
use axum::body::Bytes;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gateway_desktop_settings::note_files::{Attachment, MAX_FILES};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(super) trait HasFiles {
    fn files(&self) -> &[Attachment];
}

pub(super) fn ids(notes: &[impl HasFiles]) -> HashSet<String> {
    notes.iter().flat_map(|n| n.files()).map(|f| f.id.clone()).collect()
}

pub(super) fn valid(notes: &[impl HasFiles]) -> bool {
    notes.iter().all(|note| {
        let mut seen = HashSet::new();
        note.files().len() <= MAX_FILES
            && note.files().iter().all(|f| f.valid() && seen.insert(&f.id))
    })
}

pub(super) fn namespace(tenant: &TenantScope, collection: &str) -> String {
    format!("{collection}.files.{}", tenant.user_id().as_ref())
}

fn collection(kind: &str) -> Result<&'static str, ApiError> {
    match kind {
        "memos" => Ok(super::memos::NAMESPACE),
        "stickies" => Ok(super::stickies::NAMESPACE),
        _ => Err(ApiError::bad_request("invalid note collection")),
    }
}

#[derive(Deserialize)]
pub(super) struct Upload {
    kind: String,
    name: String,
}
#[derive(Deserialize)]
pub(super) struct Download {
    kind: String,
    id: String,
}

#[derive(Serialize, Deserialize)]
struct Blob {
    file: Attachment,
    data: String,
}

pub(super) async fn upload(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<Upload>,
    content: Bytes,
) -> Result<Json<Attachment>, ApiError> {
    let collection = collection(&query.kind)?;
    run_desktop_settings_task(move |store| {
        save(store, &tenant, collection, query.name, &content).map(Json)
    })
    .await
}

fn save(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    collection: &str,
    name: String,
    bytes: &[u8],
) -> Result<Attachment, ApiError> {
    let file =
        Attachment { id: uuid::Uuid::new_v4().simple().to_string(), name, size: bytes.len() };
    if !file.valid() {
        return Err(ApiError::bad_request("invalid note attachment"));
    }
    let blob = Blob { file: file.clone(), data: STANDARD.encode(bytes) };
    let raw = serde_json::to_string(&blob).map_err(|_| ApiError::internal("invalid attachment"))?;
    store
        .upsert(tenant, &namespace(tenant, collection), &file.id, &raw)
        .map_err(|_| ApiError::internal("attachment upload failed"))?;
    if let Err(error) = super::note_store::register(store, tenant, collection, file.clone()) {
        store
            .delete(tenant, &namespace(tenant, collection), &file.id)
            .map_err(|_| ApiError::internal("attachment cleanup failed"))?;
        return Err(error);
    }
    Ok(file)
}

pub(super) async fn download(
    Extension(tenant): Extension<TenantScope>,
    Query(query): Query<Download>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let collection = collection(&query.kind)?;
    let bytes =
        run_desktop_settings_task(move |store| load(store, &tenant, collection, &query.id)).await?;
    Ok((
        [
            ("content-type", "application/octet-stream"),
            ("cache-control", "no-store"),
            ("x-content-type-options", "nosniff"),
            ("content-disposition", "attachment"),
        ],
        bytes,
    ))
}

fn load(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    collection: &str,
    id: &str,
) -> Result<Vec<u8>, ApiError> {
    let raw = store
        .get(tenant, &namespace(tenant, collection), id)
        .map_err(|_| ApiError::internal("attachment read failed"))?
        .ok_or_else(|| ApiError::not_found("attachment not found"))?;
    let blob: Blob =
        serde_json::from_str(&raw).map_err(|_| ApiError::internal("invalid attachment"))?;
    let bytes = STANDARD.decode(blob.data).map_err(|_| ApiError::internal("invalid attachment"))?;
    if blob.file.id != id || blob.file.size != bytes.len() {
        return Err(ApiError::internal("invalid attachment"));
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "note_files_tests.rs"]
mod tests;
