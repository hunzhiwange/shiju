use super::{ApiError, GatewaySettingsStore, TenantScope, note_files};
use gateway_desktop_settings::{NoteChanges, note_files::Attachment};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

// Keep the original storage shape so existing notebooks and boards remain readable.
#[derive(Serialize, Deserialize)]
struct Stored<N> {
    revision: u64,
    notes: Vec<N>,
    #[serde(default)]
    last_change: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pending: HashMap<String, (Attachment, u64)>,
}

impl<N> Default for Stored<N> {
    fn default() -> Self {
        Self { revision: 0, notes: Vec::new(), last_change: String::new(), pending: HashMap::new() }
    }
}

// Registration shares the collection lock with note writes. A client may only
// link files uploaded for this collection and user, or copy an existing link.
pub(super) fn register(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    namespace: &str,
    file: Attachment,
) -> Result<(), ApiError> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let expired = store
        .update(tenant, namespace, tenant.user_id().as_ref(), |raw| {
            let mut data = raw
                .map(serde_json::from_str::<Stored<serde_json::Value>>)
                .transpose()?
                .unwrap_or_default();
            let mut expired = Vec::new();
            data.pending.retain(|id, (_, created)| {
                if now.saturating_sub(*created) < 86400 {
                    return true;
                }
                expired.push(id.clone());
                false
            });
            data.pending.insert(file.id.clone(), (file, now));
            Ok((expired, Some(serde_json::to_string(&data)?)))
        })
        .map_err(|_| ApiError::internal("attachment registration failed"))?;
    for id in expired {
        store
            .delete(tenant, &note_files::namespace(tenant, namespace), &id)
            .map_err(|_| ApiError::internal("expired attachment cleanup failed"))?;
    }
    Ok(())
}

pub(super) fn write<N: Serialize + DeserializeOwned + note_files::HasFiles, E: Serialize>(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    namespace: &str,
    changes: NoteChanges<E>,
    apply: impl FnOnce(&mut Vec<N>, Vec<E>) -> bool,
) -> Result<bool, ApiError> {
    if changes.edits.is_empty() {
        return Err(ApiError::bad_request("empty note change"));
    }
    let next =
        changes.revision.checked_add(1).ok_or_else(|| ApiError::bad_request("invalid revision"))?;
    let mut removed = Vec::new();
    let committed = store
        .update(tenant, namespace, tenant.user_id().as_ref(), |raw| {
            let mut current =
                raw.map(serde_json::from_str::<Stored<N>>).transpose()?.unwrap_or_default();
            // An index is meaningful only within its revision. Never replay a delete on a newer list.
            let digest = hex::encode(Sha256::digest(serde_json::to_vec(&changes)?));
            let replacement = if current.revision == changes.revision {
                let before: HashMap<_, _> = current
                    .notes
                    .iter()
                    .flat_map(|n| n.files())
                    .map(|f| (f.id.clone(), f.clone()))
                    .collect();
                if !apply(&mut current.notes, changes.edits) || !note_files::valid(&current.notes) {
                    return Ok((Err(ApiError::bad_request("invalid note change")), None));
                }
                let after = note_files::ids(&current.notes);
                for file in current.notes.iter().flat_map(|note| note.files()) {
                    let original = before
                        .get(&file.id)
                        .or_else(|| current.pending.get(&file.id).map(|(f, _)| f));
                    if original != Some(file) {
                        return Ok((Err(ApiError::bad_request("unknown attachment")), None));
                    }
                }
                current.pending.retain(|id, _| !after.contains(id));
                removed.extend(before.into_keys().filter(|id| !after.contains(id)));
                current.revision = next;
                current.last_change = digest;
                Some(serde_json::to_string(&current)?)
            } else if current.revision == next && current.last_change == digest {
                None
            } else {
                return Ok((Ok(false), None));
            };
            Ok((Ok(true), replacement))
        })
        .map_err(|_| ApiError::internal("failed to update notes"))??;
    // Duplicated stickies can share a file. Only reclaim the last reference after commit.
    for id in removed {
        store
            .delete(tenant, &note_files::namespace(tenant, namespace), &id)
            .map_err(|_| ApiError::internal("attachment cleanup failed"))?;
    }
    Ok(committed)
}
