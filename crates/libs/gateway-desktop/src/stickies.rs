use super::{
    ApiError, Extension, GatewaySettingsStore, Json, TenantScope, run_desktop_settings_task,
};
use gateway_desktop_settings::NoteChanges;
use gateway_desktop_settings::stickies::{Board, Edit, Folder, Note};

pub(super) const NAMESPACE: &str = "desktop.stickies";

pub(super) async fn load(
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<Board>, ApiError> {
    run_desktop_settings_task(move |store| read(store, &tenant).map(Json)).await
}

fn read(store: &GatewaySettingsStore, tenant: &TenantScope) -> Result<Board, ApiError> {
    let raw = store
        .get(tenant, NAMESPACE, tenant.user_id().as_ref())
        .map_err(|_| ApiError::internal("failed to load sticky notes"))?;
    raw.as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map(Option::unwrap_or_default)
        .map_err(|_| ApiError::internal("invalid sticky notes"))
}

pub(super) async fn save(
    Extension(tenant): Extension<TenantScope>,
    Json(changes): Json<NoteChanges<Edit>>,
) -> Result<Json<bool>, ApiError> {
    run_desktop_settings_task(move |store| write(store, &tenant, changes).map(Json)).await
}

pub(super) fn write(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    changes: NoteChanges<Edit>,
) -> Result<bool, ApiError> {
    super::note_store::write(store, tenant, NAMESPACE, changes, apply)
}

impl super::note_files::HasFiles for Note {
    fn files(&self) -> &[gateway_desktop_settings::note_files::Attachment] {
        &self.attachments
    }
}

fn apply(notes: &mut Vec<Note>, edits: Vec<Edit>) -> bool {
    for edit in edits {
        match edit {
            Edit::Delete(index) => {
                if notes.get(index).is_none_or(|note| note.folder != Folder::Trash) {
                    return false;
                }
                notes.remove(index);
            }
            Edit::Create(note) if note.folder == Folder::Board => notes.insert(0, note),
            Edit::Update(index, note) => {
                let Some(current) = notes.get_mut(index) else { return false };
                if current.folder != note.folder || current.folder == Folder::Trash {
                    return false;
                }
                *current = note;
            }
            Edit::Move(index, folder) => {
                let Some(note) = notes.get_mut(index) else { return false };
                note.folder = folder;
                if folder != Folder::Board {
                    note.reminder = None;
                }
            }
            _ => return false,
        }
    }

    true
}

#[cfg(test)]
#[path = "stickies_tests.rs"]
mod tests;
