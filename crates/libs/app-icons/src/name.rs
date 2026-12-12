use vw_api_app_identity::{AgentAppsErrorCode};

pub fn normalize_icon_name(name: &str) -> Result<String, AgentAppsErrorCode> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 {
        return Err(AgentAppsErrorCode::InvalidInput);
    }
    Ok(name.to_owned())
}
