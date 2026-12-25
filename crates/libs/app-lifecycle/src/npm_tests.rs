use super::npm::{install_args, is_newer_cli_version, package_name};
use vw_api_app_identity::AppId::*;

#[test]
fn cc_apps_npm_install_allowlist_fixed_packages() {
    for (app, pkg) in [
        (Claude, "@anthropic-ai/claude-code"),
        (Codex, "@openai/codex"),
        (Gemini, "@google/gemini-cli"),
        (GrokBuild, "@xai-official/grok"),
        (OpenCode, "opencode-ai"),
        (OpenClaw, "openclaw"),
        (Pi, "@earendil-works/pi-coding-agent"),
        (Mcode, "@minimax-ai/code"),
        (Kimi, "@moonshot-ai/kimi-code"),
        (Dsh, "@deepseek-ai/dsh"),
        (Amp, "@ampcode/cli"),
        (Auggie, "@augmentcode/auggie"),
        (Autohand, "autohand-cli"),
        (CodeBuddy, "@tencent-ai/codebuddy-code"),
        (Copilot, "@github/copilot"),
        (DeepAgents, "deepagents-acp"),
        (DimCode, "dimcode"),
        (Dirac, "dirac-cli"),
        (Droid, "@factory/cli"),
        (GlmAgent, "glm-acp-agent"),
        (Iflow, "@iflow-ai/iflow-cli"),
        (KiloCode, "@kilocode/cli"),
        (Nova, "@compass-ai/nova"),
        (Qoder, "@qoder-ai/qodercli"),
        (Qwen, "@qwen-code/qwen-code"),
        (Sigit, "@getsigit/sigit"),
        (Snow, "snow-ai"),
    ] {
        assert_eq!(package_name(app), Some(pkg));
        let args = install_args(app).expect("reviewed npm app");
        let latest = format!("{pkg}@latest");
        assert_eq!(&args[..3], &["i", "-g", latest.as_str()]);
    }
}

#[test]
fn cc_apps_npm_install_allowlist_scripts_and_engine() {
    for (app, scripts) in [
        (Claude, "--allow-scripts=@anthropic-ai/claude-code"),
        (GrokBuild, "--allow-scripts=@xai-official/grok"),
        (OpenCode, "--allow-scripts=opencode-ai"),
        (Mcode, "--allow-scripts=@minimax-ai/code,better-sqlite3"),
    ] {
        assert_eq!(
            &install_args(app).unwrap()[3..],
            &["--ignore-scripts=false", "--include=optional", scripts]
        );
    }
    assert_eq!(&install_args(Dsh).unwrap()[3..], &["--engine-strict"]);
    for app in [
        Codex, Gemini, OpenClaw, Pi, Kimi, Amp, Auggie, Autohand, CodeBuddy, Copilot, DeepAgents,
        DimCode, Dirac, Droid, GlmAgent, Iflow, KiloCode, Nova, Qoder, Qwen, Sigit, Snow,
    ] {
        assert_eq!(install_args(app).unwrap().len(), 3);
    }
}

#[test]
fn cc_apps_npm_install_allowlist_rejects_unsupported_apps_and_raw_input() {
    for app in [
        ClaudeDesktop,
        Hermes,
        Agy,
        Omp,
        Aionrs,
        CorustAgent,
        CortexCode,
        Cursor,
        Goose,
        Harn,
        Junie,
        Kiro,
        MiMoCode,
        Poolside,
        ShiJu,
        Stakpak,
        Trae,
        Vibe,
        VtCode,
    ] {
        assert!(package_name(app).is_none(), "{app:?} should not have npm package_name");
        assert!(install_args(app).is_err(), "{app:?} should not have npm install_args");
    }
    for raw in ["@evil/package", "codex;touch /tmp/pwned", "--allow-scripts=*", "grok"] {
        assert!(
            serde_json::from_value::<vw_api_app_identity::AppId>(serde_json::Value::String(
                raw.into()
            ))
            .is_err()
        );
    }
    assert!(is_newer_cli_version("1.3.0", "1.2.9"));
    assert!(!is_newer_cli_version("1.2.9", "1.3.0"));
}
