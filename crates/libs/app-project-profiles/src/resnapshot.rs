use anyhow::{Context, Result, ensure};
use vw_api_project_profiles::{ProjectProfile, ProjectProfilePayload, ProjectProfileScope};

pub fn merge_snapshot(
    profile: &mut ProjectProfile,
    snapshot: &ProjectProfilePayload,
    scope: ProjectProfileScope,
    expected_version: u64,
    updated_at: i64,
) -> Result<()> {
    ensure!(profile.version == expected_version, "project profile version conflict");
    let version = expected_version.checked_add(1).context("profile version exhausted")?;
    let (Some(provider), Some(mcp), Some(skills)) = (
        snapshot.providers.get(scope),
        snapshot.mcp.get(scope),
        snapshot.skills.get(scope),
    ) else {
        anyhow::bail!("incomplete project profile resnapshot");
    };
    ensure!(
        !provider.trim().is_empty()
            && !mcp.iter().any(|id| id.trim().is_empty())
            && !skills.iter().any(|skill| skill.installation_id.trim().is_empty()),
        "invalid project profile resnapshot reference"
    );
    profile.payload.merge_scope_from(snapshot, scope);
    profile.updated_at = Some(updated_at);
    profile.version = version;
    Ok(())
}
