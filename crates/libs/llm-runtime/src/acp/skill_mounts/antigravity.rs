use super::super::{host::SkillLease, model_source::profile::AcpLaunchProfile};

pub(in crate::acp) fn publish(
    profile: &mut AcpLaunchProfile,
    view: &impl SkillLease,
) -> Result<(), super::Error> {
    #[cfg(any(unix, windows))]
    {
        use super::super::{acp_option_error, to_api_error};

        // agy's additional directory scanner discovers .agents/skills alongside
        // the project's native skills. The gateway owns the selected snapshot.
        let workspace = profile.directory().join("customizations");
        let agents = workspace.join(".agents");
        std::fs::create_dir(&workspace).map_err(to_api_error)?;
        std::fs::create_dir(&agents).map_err(to_api_error)?;
        view.snapshot(&agents.join("skills"))?;
        let path = workspace
            .to_str()
            .ok_or_else(|| acp_option_error("Antigravity skill path is not UTF-8"))?;
        profile.append_arguments(&["--add-dir".into(), path.into()]).map_err(to_api_error)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (profile, view);
        Err(super::super::acp_option_error(
            "Antigravity skill mounting has no reviewed runtime on this platform",
        ))
    }
}
