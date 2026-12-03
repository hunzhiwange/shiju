//! KiloCode GNU model-only launch: private state, empty workspace and Unix relay.
use super::LinuxDriver;

pub(super) fn driver() -> Option<LinuxDriver> {
    #[cfg(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    return Some(LinuxDriver {
        protocol: model_protocols::ModelProtocol::Chat,
        verify_host: linux::verify_host,
        configure: linux::configure,
    });
    #[cfg(not(all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    None
}

#[cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod linux {
    use super::super::AcpLaunchProfile;
    use std::{fs, os::unix::fs::MetadataExt, path::Path};

    pub(super) fn verify_host(config: &agent_config::schema::AcpAgentConfig) -> anyhow::Result<()> {
        anyhow::ensure!(
            config.args == ["acp", "--pure"],
            "KiloCode Linux requires the fixed pure ACP entry"
        );
        let metadata = fs::symlink_metadata("/usr/bin/bwrap")?;
        anyhow::ensure!(
            metadata.is_file() && metadata.uid() == 0 && metadata.mode() & 0o6022 == 0,
            "KiloCode Linux requires trusted non-setuid Bubblewrap"
        );
        Ok(())
    }

    pub(super) fn configure(
        profile: &mut AcpLaunchProfile,
        endpoint: &str,
        directory: &str,
    ) -> anyhow::Result<()> {
        verify_host(profile.config())?;
        anyhow::ensure!(
            profile.state_root.is_some(),
            "KiloCode Linux requires session-owned persistent state"
        );
        let workspace = Path::new(directory).canonicalize()?;
        anyhow::ensure!(workspace.is_dir(), "Invalid KiloCode workspace");
        super::super::kilocode::configure(profile, endpoint)?;
        let settings = serde_json::from_str(&profile.config().env["KILO_CONFIG_CONTENT"])?;
        write_bound_config(profile, settings)
    }

    pub(super) fn write_bound_config(
        profile: &AcpLaunchProfile,
        mut settings: serde_json::Value,
    ) -> anyhow::Result<()> {
        let provider = settings["model"]
            .as_str()
            .and_then(|id| id.split_once('/'))
            .ok_or_else(|| anyhow::anyhow!("Missing KiloCode session model"))?
            .0
            .to_owned();
        settings["provider"][&provider]["options"]["baseURL"] = "http://127.0.0.1:1/v1".into();
        settings["provider"][&provider]["options"]["apiKey"] =
            profile.binding.bearer_token().into();
        // This initial slice has no host workspace or projected tools. Native
        // commands remain denied even when the desktop has a full-access grant.
        settings["permission"] = serde_json::json!({"*": "deny"});
        settings["plugin"] = serde_json::json!([]);
        // The gateway owns chat titles; avoid unrequested auxiliary inference.
        settings["agent"] = serde_json::json!({"title": {"disable": true}});
        settings["autoupdate"] = false.into();
        let stage = profile.directory().join("linux");
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        fs::DirBuilder::new().mode(0o700).create(&stage)?;
        for name in ["workspace", "config"] {
            fs::DirBuilder::new().mode(0o700).create(stage.join(name))?;
        }
        use std::io::Write;
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(stage.join("config/bound.json"))?;
        output.write_all(&serde_json::to_vec(&settings)?)?;
        output.sync_all()?;
        let mut bootstrap = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(stage.join("config/bootstrap.mjs"))?;
        bootstrap.write_all(include_bytes!(
            "../../../../../../../../patches/acp-model-source/kilocode/linux-bound.js"
        ))?;
        bootstrap.sync_all()?;
        Ok(())
    }
}

#[cfg(all(
    test,
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[path = "kilocode_tests.rs"]
mod tests;
