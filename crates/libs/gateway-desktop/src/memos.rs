use super::{
    ApiError, Extension, GatewaySettingsStore, Json, TenantScope, run_desktop_settings_task,
};
use gateway_desktop_settings::{
    CreatedNote, NoteChanges, QuickNoteRequest,
    memos::{Body, CellValues, Edit, Note, Notebook, Sheet},
    note_record::{CreateNoteError, MEMOS_NAMESPACE, create_text_memo_in_raw},
};

pub(super) const NAMESPACE: &str = MEMOS_NAMESPACE;

pub(super) async fn load(
    Extension(tenant): Extension<TenantScope>,
) -> Result<Json<Notebook>, ApiError> {
    run_desktop_settings_task(move |store| read(store, &tenant).map(Json)).await
}

fn read(store: &GatewaySettingsStore, tenant: &TenantScope) -> Result<Notebook, ApiError> {
    let raw = store
        .get(tenant, NAMESPACE, tenant.user_id().as_ref())
        .map_err(|_| ApiError::internal("failed to load memos"))?;
    raw.as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map(Option::unwrap_or_default)
        .map_err(|_| ApiError::internal("invalid memo data"))
}

pub(super) async fn create(
    Extension(tenant): Extension<TenantScope>,
    Json(request): Json<QuickNoteRequest>,
) -> Result<Json<CreatedNote<Note>>, ApiError> {
    run_desktop_settings_task(move |store| create_text(store, &tenant, request.text).map(Json))
        .await
}

pub(super) fn create_text(
    store: &GatewaySettingsStore,
    tenant: &TenantScope,
    text: String,
) -> Result<CreatedNote<Note>, ApiError> {
    store
        .update(tenant, NAMESPACE, tenant.user_id().as_ref(), |raw| {
            match create_text_memo_in_raw(raw, None, text.clone()) {
                Ok((created, encoded)) => Ok((Ok(created), Some(encoded))),
                Err(CreateNoteError::EmptyText) => {
                    Ok((Err(ApiError::bad_request("empty memo text")), None))
                }
                Err(CreateNoteError::InvalidRevision) => {
                    Ok((Err(ApiError::bad_request("invalid revision")), None))
                }
                Err(CreateNoteError::InvalidData) => {
                    Ok((Err(ApiError::internal("failed to create note")), None))
                }
            }
        })
        .map_err(|_| ApiError::internal("failed to create note"))?
}

pub(super) async fn save(
    Extension(tenant): Extension<TenantScope>,
    Json(changes): Json<NoteChanges<Edit>>,
) -> Result<Json<bool>, ApiError> {
    run_desktop_settings_task(move |store| write(store, &tenant, changes).map(Json)).await
}

fn write(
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
            Edit::Place(index, placement) => {
                let Some(note) = notes.get_mut(index) else { return false };
                note.placement = placement;
            }
            Edit::SetRanks(ranks) => {
                for (index, rank) in ranks {
                    let Some(note) = notes.get_mut(index) else { return false };
                    note.placement.rank = rank;
                }
            }
            Edit::Delete(index) => {
                if notes.get(index).is_none_or(|note| !note.placement.trashed) {
                    return false;
                }
                notes.remove(index);
            }
            Edit::Create(note) if note.placement.trashed => return false,
            Edit::Create(note) => notes.insert(0, note),
            Edit::Update(index, note) => {
                if note.placement.trashed
                    || notes.get(index).is_none_or(|old| old.placement.trashed)
                {
                    return false;
                }
                notes[..=index].rotate_right(1);
                notes[0] = note;
            }
        }
    }

    notes.iter().all(Note::valid)
}

// Evaluate drafts independently from persistence. No other notes or users' cells
// are accessible to a formula, and computed values never replace the input.
pub(super) async fn evaluate(
    Extension(_tenant): Extension<TenantScope>,
    Json(values): Json<CellValues>,
) -> Result<Json<CellValues>, ApiError> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let slot = SLOTS.try_acquire().map_err(|_| ApiError::conflict("memo calculation busy"))?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        calculate(values).map(Json)
    })
    .await
    .map_err(|_| ApiError::internal("memo calculation failed"))?
}

fn calculate(values: CellValues) -> Result<CellValues, ApiError> {
    let max_cells = Sheet::MAX_ROWS * Sheet::MAX_COLUMNS;
    if values.keys().any(|key| *key >= max_cells) {
        return Err(ApiError::bad_request("invalid memo address"));
    }
    let mut model = ironcalc_base::Model::new_empty("Memo", "en", "UTC", "en")
        .map_err(|_| ApiError::internal("memo engine unavailable"))?;
    for (&key, value) in &values {
        if value.is_empty() {
            continue;
        }
        let row = i32::from(key / Sheet::MAX_COLUMNS) + 1;
        let column = i32::from(key % Sheet::MAX_COLUMNS) + 1;
        // A leading sign on a phone number or list item must not turn it into a formula.
        let input = if value.starts_with('=') && !within_formula_limits(value) {
            "#NUM!".to_owned()
        } else if value.starts_with(['+', '-']) && value.parse::<f64>().is_err() {
            format!("'{value}")
        } else {
            value.clone()
        };
        model
            .set_user_input(0, row, column, input)
            .map_err(|_| ApiError::bad_request("invalid memo input"))?;
    }
    model.evaluate();
    let mut result = CellValues::new();
    for cell in model.get_all_cells() {
        if !(1..=i32::from(Sheet::MAX_ROWS)).contains(&cell.row)
            || !(1..=i32::from(Sheet::MAX_COLUMNS)).contains(&cell.column)
        {
            continue;
        }
        let key = (cell.row as u16 - 1) * Sheet::MAX_COLUMNS + cell.column as u16 - 1;
        // Only formulas and spilled cells need a display override.
        if values.get(&key).is_some_and(|v| !v.is_empty() && !v.starts_with('=')) {
            continue;
        }
        let text = model
            .get_formatted_cell_value(0, cell.row, cell.column)
            .map_err(|_| ApiError::internal("memo value unavailable"))?;
        result.insert(key, text);
    }
    Ok(result)
}

// The engine guards recursive cell references during evaluation, but parses
// nested expressions before that guard is active. Bound work on the gateway.
fn within_formula_limits(value: &str) -> bool {
    let mut depth = 0usize;
    let mut operators = 0;
    let mut quoted = false;
    for (index, ch) in value.chars().enumerate() {
        if index >= 8192 {
            return false;
        }
        match ch {
            '"' => quoted = !quoted,
            _ if quoted => continue,
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '+' | '-' | '*' | '/' | '^' | '&' | '%' | '<' | '>' | '=' => operators += 1,
            _ => {}
        }
        if depth > 64 || operators > 512 {
            return false;
        }
    }
    true
}

#[cfg(test)]
#[path = "memos_tests.rs"]
mod tests;
