//! Register only the host-validated selection in the managed siGit scanner.
use super::super::{
    Error, host::SkillLease, model_source::profile::AcpLaunchProfile, to_api_error,
};
use std::{collections::HashMap, fs};

pub(in crate::acp) fn configure(
    profile: &mut AcpLaunchProfile,
    view: Option<&impl SkillLease>,
) -> Result<(), Error> {
    if cfg!(target_os = "linux") {
        return super::validate("sigit", view.is_some());
    }
    let roots = selection(view).map_err(to_api_error)?;
    profile
        .overlay_environment(HashMap::from([("SIGIT_MANAGED_SKILL_DIRS".into(), roots)]))
        .map_err(to_api_error)
}

fn selection(view: Option<&impl SkillLease>) -> anyhow::Result<String> {
    let Some(view) = view else {
        return Ok("[]".into());
    };
    view.validate()?;
    let root = view.root().canonicalize()?;
    let mut sources = fs::read_dir(root)?
        .map(|entry| {
            let link = entry?.path();
            let target = fs::read_link(&link)?;
            Ok((link, target))
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    sources.sort();
    view.validate()?;
    Ok(serde_json::to_string(&sources)?)
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(in crate::acp) fn configure_linux(
    profile: &mut AcpLaunchProfile,
    workspace: &std::path::Path,
    view: Option<&impl SkillLease>,
) -> anyhow::Result<()> {
    use std::{
        io::{Read, Write},
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
        path::Path,
        sync::Arc,
    };

    let Some(view) = view else { return Ok(()) };
    anyhow::ensure!(
        acp_agent_registry::sigit_linux_skill_snapshot_reviewed()
            && profile.binding.identity().session.ends_with(":sigit"),
        "siGit Skill selection requires its independently reviewed launch"
    );
    let snapshot = view.reviewed_sigit_snapshot(profile.binding.clone(), workspace)?;
    let selected = snapshot.selected_sandbox_directories()?;
    let mount = snapshot.mount_source()?;
    let stage = profile.directory().canonicalize()?.join("linux");
    anyhow::ensure!(
        Path::new(&profile.config().command) == stage.join("package/sigit"),
        "siGit Skill snapshot requires the derived entry"
    );
    for directory in &selected {
        let name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| anyhow::anyhow!("Invalid siGit Skill directory name"))?;
        let mut content = String::new();
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(mount.join(name).join("SKILL.md"))?
            .take(64 * 1024 + 1)
            .read_to_string(&mut content)?;
        anyhow::ensure!(
            content.len() <= 64 * 1024
                && agent_skills::loader::parse_markdown_skill_metadata(&content)
                    .display_name
                    .as_deref()
                    == Some(name),
            "siGit selected Skill directory must match its Markdown name"
        );
    }
    let config = stage.join("config/sigit.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&config)?)?;
    value
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("Invalid private siGit config"))?
        .insert("skill_directories".into(), serde_json::to_value(selected)?);
    let bytes = serde_json::to_vec(&value)?;
    anyhow::ensure!(bytes.len() <= 4096, "siGit Skill selection exceeds its private config limit");
    snapshot.validate()?;
    let mut staged = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o600))
        .tempfile_in(stage.join("config"))?;
    staged.write_all(&bytes)?;
    staged.persist(config)?;
    profile.sigit_skill = Some(Arc::new(snapshot));
    Ok(())
}

#[cfg(test)]
#[path = "sigit_tests.rs"]
mod tests;
