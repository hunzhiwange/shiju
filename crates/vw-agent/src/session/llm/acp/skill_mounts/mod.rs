pub(crate) use llm_runtime::acp::skill_mounts::{
    MountedSkills, configure_native_scanner, prepare_supplier, reject_expanded_invocations,
    validate,
};
pub(super) fn prepare(
    mounts: &[acp_types::SessionSkillMount],
    cwd: &std::path::Path,
    session: &str,
    security: &config_skills::SkillSecurityConfig,
) -> Result<Option<MountedSkills>, super::Error> {
    MountedSkills::prepare(
        mounts,
        cwd,
        session,
        security,
        &crate::session::ui_store::current_tenant_scope(),
    )
}
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod reviewed_revision;
#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(super) use reviewed_revision::prepare_reviewed_revision;

#[cfg(test)]
mod acceptance_tests;
