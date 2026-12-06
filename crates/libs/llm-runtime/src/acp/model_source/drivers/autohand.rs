//! Autohand 0.9.11 reads an explicit private OpenAI configuration in ACP mode.
use super::AcpLaunchProfile;
use std::collections::HashMap;

pub fn configure(
    profile: &mut AcpLaunchProfile,
    endpoint: &str,
    subscription: bool,
) -> anyhow::Result<()> {
    // A scoped ACP run can opt into direct tool calls and omit the automatic recap.
    // Match the exact native overrides so other provider or policy settings stay rejected.
    let args = match profile.config().args.as_slice() {
        [base @ .., first, code_mode, second, report]
            if first == "--set"
                && code_mode == "features.codeMode=false"
                && second == "--set"
                && report == "ui.completionReportEnabled=false" =>
        {
            base
        }
        args => args,
    };
    anyhow::ensure!(
        args == ["--acp"] || args == ["-y", "autohand-cli@0.9.11", "--acp"],
        "Autohand custom launch arguments are not verified"
    );
    let url = reqwest::Url::parse(endpoint)?;
    anyhow::ensure!(
        url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port().is_some()
            && url.path() == "/"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "Autohand requires a private loopback relay"
    );
    anyhow::ensure!(
        profile.model_supports_tool_call
            && (profile.model_supports_temperature || subscription)
            && !profile.model_alias.is_empty(),
        "Autohand Chat requires a selected tool-capable model supporting temperature"
    );
    let directory = profile.directory().to_string_lossy().into_owned();
    let mut env = HashMap::from([
        ("AUTOHAND_HOME".into(), directory.clone()),
        ("AUTOHAND_CONFIG".into(), format!("{directory}/config.json")),
        ("AUTOHAND_PROVIDER".into(), "openai".into()),
        ("AUTOHAND_MODEL".into(), profile.model_alias.clone()),
        ("NODE_OPTIONS".into(), String::new()),
    ]);
    for key in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"]
    {
        env.insert(key.into(), String::new());
    }
    env.insert("NO_PROXY".into(), "127.0.0.1,localhost".into());
    env.insert("no_proxy".into(), "127.0.0.1,localhost".into());
    profile.overlay_environment(env)?;
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if profile.state_root.is_some() {
        // AutoHand loads native history from AUTOHAND_HOME/sessions. Keep only
        // that directory across launches while the relay config remains per request.
        let sessions = profile.private_state_directory("acp-autohand-sessions")?;
        std::os::unix::fs::symlink(sessions, profile.directory().join("sessions"))?;
    }
    profile.write_config(
        "config.json",
        &serde_json::to_vec(&serde_json::json!({
            "provider": "openai",
            "openai": {
                "authMode": "api-key",
                "apiKey": profile.binding.bearer_token(),
                "baseUrl": format!("{}/v1", endpoint.trim_end_matches('/')),
                "model": profile.model_alias
            },
            "telemetry": {"enabled": false}
        }))?,
    )?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[path = "autohand_linux_tests.rs"]
mod linux_tests;
