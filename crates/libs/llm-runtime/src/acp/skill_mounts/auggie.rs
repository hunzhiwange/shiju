//! Configure the restricted Auggie process from the request-owned skill lease.
use super::super::{host::SkillLease, model_source::profile::AcpLaunchProfile};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(target_os = "linux")]
pub(in crate::acp) fn validate_protocol_owner(
    profile: Option<&AcpLaunchProfile>,
    servers: &[agent_client_protocol::McpServer],
) -> anyhow::Result<()> {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let profile = profile.ok_or_else(|| anyhow::anyhow!("Missing current Auggie launch profile"))?;
    anyhow::ensure!(!profile.binding.cancelled().is_cancelled(), "Auggie launch was revoked");
    super::super::model_source::drivers::auggie::validate_linux_mcp(profile)?;
    let published = fs::read(profile.directory().join("model.json"))?;
    let model: serde_json::Value = serde_json::from_slice(&published)?;
    anyhow::ensure!(
        model["mcpServers"] == serde_json::to_value(servers)?,
        "Auggie protocol declarations differ from the reviewed projection"
    );
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(profile.directory().join("linux/config/model.json"))?;
    let metadata = file.metadata()?;
    anyhow::ensure!(
        metadata.is_file() && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.nlink() == 1 && metadata.mode() & 0o7777 == 0o600
            && metadata.len() <= 1024 * 1024,
        "Invalid Auggie private MCP configuration"
    );
    let mut staged = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut staged)?;
    anyhow::ensure!(staged == published, "Auggie staged MCP configuration changed");
    profile.validate_managed_mcp()?;
    Ok(())
}

pub(in crate::acp) fn protocol_mcp_servers(
    sandbox: Option<&acp_client::AuggieSandbox>,
    servers: &[agent_client_protocol::McpServer],
) -> Vec<agent_client_protocol::McpServer> {
    // Linux's fixed launcher reads the validated projection from model.json.
    // Its ACP peer must never also receive generic project/user declarations.
    // The managed request validates its current profile before this factory call.
    if cfg!(target_os = "linux") && sandbox.is_some() {
        Vec::new()
    } else {
        servers.to_vec()
    }
}

pub(in crate::acp) fn restricted_launch(
    source: vw_api_acp_model::acp_model_source::AcpModelSource,
    permission: Option<acp_types::PermissionMode>,
    full_access: bool,
    tools_disabled: bool,
) -> bool {
    !full_access
        && !tools_disabled
        && permission == Some(acp_types::PermissionMode::ApproveReads)
        && source == vw_api_acp_model::acp_model_source::AcpModelSource::SessionModel
        && cfg!(any(
            all(target_os = "macos", target_arch = "aarch64"),
            all(
                target_os = "linux",
                target_env = "gnu",
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        ))
}

pub(in crate::acp) fn sandbox(
    profile: &mut AcpLaunchProfile,
    cwd: &Path,
    view: Option<&impl SkillLease>,
) -> anyhow::Result<acp_client::AuggieSandbox> {
    let workspace = cwd.canonicalize()?;
    let launch = profile.directory().canonicalize()?;
    #[cfg(not(target_os = "linux"))]
    let home = launch.join("home");
    #[cfg(target_os = "linux")]
    let home = launch.join("linux/state");
    let entry = Path::new(&profile.config().command).canonicalize()?;
    #[cfg(not(target_os = "linux"))]
    let history =
        super::super::model_source::drivers::auggie::history_directory(profile)?.canonicalize()?;
    #[cfg(target_os = "linux")]
    let history = home.join("history").canonicalize()?;
    anyhow::ensure!(
        workspace.is_dir()
            && workspace.parent().is_some()
            && !launch.starts_with(&workspace)
            && !workspace.starts_with(&launch)
            && !history.starts_with(&workspace)
            && !workspace.starts_with(&history)
            && !entry.starts_with(&workspace),
        "Auggie workspace overlaps the private runtime"
    );
    for key in ["HOME", "VIBEWINDOW_CONFIG_DIR"] {
        if let Some(directory) = std::env::var_os(key) {
            let private = PathBuf::from(directory).canonicalize()?;
            anyhow::ensure!(
                !private.starts_with(&workspace),
                "Auggie workspace contains a private host directory"
            );
        }
    }
    #[cfg(not(target_os = "linux"))]
    let port =
        profile.relay_address().ok_or_else(|| anyhow::anyhow!("Missing Auggie relay"))?.port();
    #[cfg(target_os = "linux")]
    let relay_socket = profile
        .relay_unix_socket()
        .ok_or_else(|| anyhow::anyhow!("Missing Auggie private Unix relay"))?
        .to_path_buf();

    #[cfg(target_os = "linux")]
    super::super::model_source::drivers::auggie::validate_linux_mcp(profile)?;

    #[cfg(not(target_os = "linux"))]
    let skill_roots = {
        let (root, skill_roots) = selection(view)?;
        fs::create_dir(&home)?;
        preserve_disabled_skills(&home)?;
        profile.overlay_environment(std::collections::HashMap::from([(
            "SHIJU_AUGGIE_SKILL_VIEW".into(),
            root,
        )]))?;
        skill_roots
    };
    #[cfg(target_os = "linux")]
    let skill_roots = {
        anyhow::ensure!(
            entry == launch.join("linux/node"),
            "Auggie Linux requires the reviewed session-staged Node"
        );
        acp_client::auggie_linux_io::snapshot_workspace(
            &workspace,
            &launch.join("linux/workspace"),
        )?;
        let selected_root = view.map(|view| view.root().canonicalize()).transpose()?;
        profile.write_config(
            "auggie-workspace.json",
            &serde_json::to_vec(&serde_json::json!({
                "workspace": workspace,
                "skills": selected_root,
            }))?,
        )?;
        let config = launch.join("linux/config");
        anyhow::ensure!(
            config.canonicalize()? == config && config.is_dir(),
            "Missing Auggie private staged config"
        );
        for name in ["model.json", "session.json"] {
            let target = config.join(name);
            anyhow::ensure!(
                !target.exists() && !target.is_symlink(),
                "Auggie staged config already exists"
            );
            let mut source = fs::File::open(launch.join(name))?;
            use std::os::unix::fs::OpenOptionsExt;
            let mut output =
                fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(target)?;
            std::io::copy(&mut source, &mut output)?;
        }
        preserve_disabled_skills(&home)?;
        prepare_linux_skills(view, &launch.join("linux"))?
    };
    Ok(acp_client::AuggieSandbox {
        workspace,
        home,
        launch,
        history,
        skill_roots,
        #[cfg(not(target_os = "linux"))]
        relay_port: port,
        #[cfg(target_os = "linux")]
        relay_socket,
        #[cfg(target_os = "linux")]
        launch_directory: std::sync::Arc::downgrade(&profile.retain_directory()),
    })
}

#[cfg(target_os = "linux")]
pub(super) fn publish_linux(
    profile: &mut AcpLaunchProfile,
    cwd: &Path,
    root: &Path,
) -> Result<(), super::Error> {
    let check = || -> anyhow::Result<()> {
        acp_agent_registry::verify_fixed_linux_cli_launch(
            "auggie",
            &profile.config().command,
            &profile.config().args,
        )
        .map_err(anyhow::Error::msg)?;
        let binding: serde_json::Value =
            serde_json::from_slice(&fs::read(profile.directory().join("auggie-workspace.json"))?)?;
        anyhow::ensure!(
            binding["workspace"] == cwd.canonicalize()?.to_string_lossy().as_ref()
                && binding["skills"] == root.canonicalize()?.to_string_lossy().as_ref(),
            "Auggie skill snapshot belongs to a different request workspace"
        );
        Ok(())
    };
    check().map_err(|error| super::super::acp_option_error(error.to_string()))
}

#[cfg(target_os = "linux")]
fn prepare_linux_skills(
    view: Option<&impl SkillLease>,
    stage: &Path,
) -> anyhow::Result<Vec<PathBuf>> {
    use std::os::unix::fs::DirBuilderExt;
    let target = stage.join("skills");
    anyhow::ensure!(!target.exists() && !target.is_symlink(), "Auggie staged skills already exist");
    let temporary = tempfile::tempdir_in(stage)?;
    let snapshot = temporary.path().join("skills");
    if let Some(view) = view {
        view.snapshot(&snapshot).map_err(|error| anyhow::anyhow!(error.to_string()))?;
    } else {
        fs::DirBuilder::new().mode(0o700).create(&snapshot)?;
    }
    fs::rename(snapshot, &target)?;
    Ok(if view.is_some() { vec![target] } else { Vec::new() })
}

#[cfg(any(not(target_os = "linux"), test))]
fn selection(view: Option<&impl SkillLease>) -> anyhow::Result<(String, Vec<PathBuf>)> {
    let Some(view) = view else {
        return Ok((String::new(), Vec::new()));
    };
    view.validate().map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let root = view.root().canonicalize()?;
    let mut paths = vec![root.clone()];
    for entry in fs::read_dir(&root)? {
        let target = entry?.path().canonicalize()?;
        anyhow::ensure!(target.is_dir(), "Invalid Auggie selected skill directory");
        paths.push(target);
    }
    view.validate().map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let root = root.to_str().ok_or_else(|| anyhow::anyhow!("Non-UTF-8 Auggie skill path"))?;
    Ok((root.into(), paths))
}

fn preserve_disabled_skills(home: &Path) -> anyhow::Result<()> {
    let Some(user_home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Ok(());
    };
    let mut modes = serde_json::Map::new();
    for file in ["disabled-skills.json", "feature-config.json"] {
        match fs::read(user_home.join(".augment").join(file)) {
            Ok(data) => {
                if let Ok(config) = serde_json::from_slice::<serde_json::Value>(&data)
                    && let Some(configured) =
                        config.get("skillModes").and_then(|value| value.as_object())
                {
                    for (skill, mode) in configured {
                        if mode == "disabled" {
                            modes.insert(skill.clone(), mode.clone());
                        } else {
                            modes.remove(skill);
                        }
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    if !modes.is_empty() {
        let directory = home.join(".augment");
        fs::create_dir(&directory)?;
        fs::write(
            directory.join("feature-config.json"),
            serde_json::to_vec(&serde_json::json!({"skillModes": modes}))?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "auggie_tests.rs"]
mod tests;
