use super::npm::install_args;
use vw_api_app_identity::AppId::*;

#[test]
fn cc_apps_npm_install_allowlist_fixed_packages() {
    for (app, package) in [
        (Claude, "@anthropic-ai/claude-code@latest"),
        (Codex, "@openai/codex@latest"),
        (Gemini, "@google/gemini-cli@latest"),
        (GrokBuild, "@xai-official/grok@latest"),
        (OpenCode, "opencode-ai@latest"),
        (OpenClaw, "openclaw@latest"),
        (Pi, "@earendil-works/pi-coding-agent@latest"),
        (Mcode, "@minimax-ai/code@latest"),
        (Kimi, "@moonshot-ai/kimi-code@latest"),
        (Dsh, "@deepseek-ai/dsh@latest"),
    ] {
        let args = install_args(app).expect("reviewed npm app");
        assert_eq!(&args[..3], &["i", "-g", package]);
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
    for app in [Codex, Gemini, OpenClaw, Pi, Kimi] {
        assert_eq!(install_args(app).unwrap().len(), 3);
    }
}

#[test]
fn cc_apps_npm_install_allowlist_rejects_unsupported_apps_and_raw_input() {
    for app in [ClaudeDesktop, Hermes, Agy, Omp] {
        assert!(install_args(app).is_err());
    }
    for raw in ["@evil/package", "codex;touch /tmp/pwned", "--allow-scripts=*", "grok"] {
        assert!(
            serde_json::from_value::<vw_api_app_identity::AppId>(serde_json::Value::String(
                raw.into()
            ))
            .is_err()
        );
    }
}

#[test]
fn cc_apps_npm_install_allowlist_ordinary_cli_pins_version_and_preserves_script_policy() {
    for (app, package, scripts) in [
        (Claude, "@anthropic-ai/claude-code", true),
        (Codex, "@openai/codex", false),
        (Gemini, "@google/gemini-cli", false),
        (GrokBuild, "@xai-official/grok", true),
        (OpenClaw, "openclaw", false),
        (Pi, "@earendil-works/pi-coding-agent", false),
        (Kimi, "@moonshot-ai/kimi-code", false),
    ] {
        let args = super::npm::native_cli_install_args(app, "1.2.3").unwrap();
        assert_eq!(args[2], format!("{package}@1.2.3"));
        assert!(args.iter().any(|arg| arg == "--engine-strict"));
        assert!(args.iter().any(|arg| arg == &format!("--ignore-scripts={}", !scripts)));
        assert_eq!(args.iter().any(|arg| arg == &format!("--allow-scripts={package}")), scripts);
        assert!(super::npm::native_cli_install_args(app, "1.2.3-beta.1").is_err());
    }
    for raw in ["1.2.3", "2.3.4+build", "2.3.4-rc.1", "https://registry.example/cli", "--force"] {
        assert!(super::npm::open_code_cli_install_args(raw).is_err());
    }
    assert_eq!(super::npm::open_code_cli_install_args("2.3.4").unwrap()[2], "@opencode/cli@2.3.4");
}
