use {vw_api_transport::id::ProjectScope, vw_api_project_profiles::ProjectProfileCategory, vw_api_project_profiles::ProjectProfilePayload, vw_api_project_profiles::ProjectProfileScope, vw_api_project_profiles::ProjectProfileSkillRef};
use vw_api_app_provider_environment::mode_state::ProviderModeStatus;

pub struct SnapshotScope<'a> {
    pub project: &'a ProjectScope,
    pub target_host_id: &'a str,
    pub group: ProjectProfileScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotReadFailure {
    Denied,
    Unavailable,
    Unsupported,
    Conflict,
    InvalidReference,
    NoActiveProvider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotError {
    pub category: ProjectProfileCategory,
    pub reason: SnapshotReadFailure,
}

impl std::fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "project profile snapshot {:?}: {:?}", self.category, self.reason)
    }
}

impl std::error::Error for SnapshotError {}

pub fn snapshot_current<P, M, S>(
    scope: &SnapshotScope<'_>,
    read_provider: P,
    read_mcp: M,
    read_skills: S,
) -> Result<ProjectProfilePayload, SnapshotError>
where
    P: FnOnce(&SnapshotScope<'_>) -> Result<ProviderModeStatus, SnapshotReadFailure>,
    M: FnOnce(&SnapshotScope<'_>) -> Result<Vec<String>, SnapshotReadFailure>,
    S: FnOnce(&SnapshotScope<'_>) -> Result<Vec<ProjectProfileSkillRef>, SnapshotReadFailure>,
{
    use ProjectProfileCategory::{Mcp, Provider, Skill};
    let error = |category, reason| SnapshotError { category, reason };
    if scope.target_host_id.trim().is_empty() {
        return Err(error(Provider, SnapshotReadFailure::Denied));
    }
    let provider = read_provider(scope).map_err(|reason| error(Provider, reason))?;
    let provider = provider.in_use_provider
        .ok_or_else(|| error(Provider, SnapshotReadFailure::NoActiveProvider))?;
    if provider.trim().is_empty() {
        return Err(error(Provider, SnapshotReadFailure::InvalidReference));
    }
    let mut mcp = read_mcp(scope).map_err(|reason| error(Mcp, reason))?;
    if mcp.iter().any(|id| id.trim().is_empty()) {
        return Err(error(Mcp, SnapshotReadFailure::InvalidReference));
    }
    mcp.sort();
    mcp.dedup();
    let mut skills = read_skills(scope).map_err(|reason| error(Skill, reason))?;
    if skills.iter().any(|skill| skill.installation_id.trim().is_empty()) {
        return Err(error(Skill, SnapshotReadFailure::InvalidReference));
    }
    skills.sort_by(|a, b| a.installation_id.cmp(&b.installation_id));
    skills.dedup_by(|a, b| a.installation_id == b.installation_id);
    let mut payload = ProjectProfilePayload::default();
    *payload.providers.get_mut(scope.group) = Some(provider);
    *payload.mcp.get_mut(scope.group) = Some(mcp);
    *payload.skills.get_mut(scope.group) = Some(skills);
    Ok(payload)
}
