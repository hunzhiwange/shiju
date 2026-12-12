use super::{name::normalize_icon_name, validation::is_valid_custom_icon};
use vw_api_app_identity::{AddCustomIconResult, AgentAppsErrorCode, CustomIconEntry};

pub fn add_icon(
    icons: &[CustomIconEntry],
    name: &str,
    data: &str,
    id: &str,
    created_at: i64,
) -> Result<(AddCustomIconResult, Option<Vec<CustomIconEntry>>), AgentAppsErrorCode> {
    let name = normalize_icon_name(name)?;
    if !is_valid_custom_icon(data) {
        return Err(AgentAppsErrorCode::InvalidInput);
    }
    if let Some(existing) = icons.iter().find(|icon| icon.data == data) {
        return Ok((AddCustomIconResult { icon: existing.clone(), existed: true }, None));
    }
    if icons.len() >= 100 {
        return Err(AgentAppsErrorCode::Conflict);
    }
    let icon = CustomIconEntry { id: id.to_owned(), name, data: data.to_owned(), created_at };
    let mut updated = Vec::with_capacity(icons.len() + 1);
    updated.push(icon.clone());
    updated.extend_from_slice(icons);
    Ok((AddCustomIconResult { icon, existed: false }, Some(updated)))
}

pub fn rename_icon(
    icons: &[CustomIconEntry],
    id: &str,
    name: &str,
) -> Result<Vec<CustomIconEntry>, AgentAppsErrorCode> {
    let name = normalize_icon_name(name)?;
    let index = icons.iter().position(|icon| icon.id == id).ok_or(AgentAppsErrorCode::NotFound)?;
    let mut updated = icons.to_vec();
    updated[index].name = name;
    Ok(updated)
}

pub fn delete_icon(icons: &[CustomIconEntry], id: &str) -> Option<Vec<CustomIconEntry>> {
    if !icons.iter().any(|icon| icon.id == id) {
        return None;
    }
    Some(icons.iter().filter(|icon| icon.id != id).cloned().collect())
}
