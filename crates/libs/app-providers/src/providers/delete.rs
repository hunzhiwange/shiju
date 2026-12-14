use std::path::Path;
use vw_api_app_provider_edit::catalog::ProviderSelection;
use vw_api_app_identity::{AppId};

pub fn ensure_unreferenced(home: &Path, app: AppId, id: &str) -> Result<(), String> {
    super::validate_identity(id)?;
    match app {
        AppId::Kimi
        | AppId::OpenCode
        | AppId::OpenClaw
        | AppId::Hermes
        | AppId::Pi
        | AppId::Omp
        | AppId::Mcode => {}
        _ => return Err("application provider references unavailable".into()),
    }
    let (members, selection) = super::catalog::observe(home, app)
        .map_err(|_| "application provider references unavailable")?;
    if members.contains_key(id)
        || matches!(selection, ProviderSelection::Selected { id: selected } if selected == id)
    {
        return Err("application provider is referenced".into());
    }
    Ok(())
}
