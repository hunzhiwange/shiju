use super::{executable, official_install_command, official_install_command_for_host};
use crate::{
    manual_commands::{self, ManualAction, ManualMethod, ManualPlatform},
    native_primary::InstallEnvironment::{self, Posix, Windows, Wsl},
    npm,
    process::HostProcessEnvironment,
};
use std::collections::HashSet;
use vw_api_app_identity::AppId::{self, *};

const ALL_APPS: [AppId; 46] = [
    Claude,
    ClaudeDesktop,
    Codex,
    Gemini,
    GrokBuild,
    OpenCode,
    OpenClaw,
    Hermes,
    Pi,
    Mcode,
    Kimi,
    Dsh,
    Agy,
    Omp,
    Aionrs,
    Amp,
    Auggie,
    Autohand,
    CodeBuddy,
    Copilot,
    CorustAgent,
    CortexCode,
    Cursor,
    DeepAgents,
    DimCode,
    Dirac,
    Droid,
    GlmAgent,
    Goose,
    Harn,
    Iflow,
    Junie,
    KiloCode,
    Kiro,
    MiMoCode,
    Nova,
    Poolside,
    Qoder,
    Qwen,
    ShiJu,
    Sigit,
    Snow,
    Stakpak,
    Trae,
    Vibe,
    VtCode,
];

fn expected_executable(app: AppId) -> Option<&'static str> {
    Some(match app {
        ClaudeDesktop => return None,
        Claude => "claude",
        Codex => "codex",
        Gemini => "gemini",
        GrokBuild => "grok",
        OpenCode => "opencode",
        OpenClaw => "openclaw",
        Hermes => "hermes",
        Pi => "pi",
        Mcode => "mcode",
        Kimi => "kimi",
        Dsh => "dsh",
        Agy => "agy",
        Omp => "omp",
        Aionrs => "aionrs",
        Amp => "amp",
        Auggie => "auggie",
        Autohand => "autohand",
        CodeBuddy => "codebuddy",
        Copilot => "copilot",
        CorustAgent => "corust-agent-acp",
        CortexCode => "cortex",
        Cursor => "cursor-agent",
        DeepAgents => "deepagents-acp",
        DimCode => "dim",
        Dirac => "dirac",
        Droid => "droid",
        GlmAgent => "glm-acp-agent",
        Goose => "goose",
        Harn => "harn",
        Iflow => "iflow",
        Junie => "junie",
        KiloCode => "kilo",
        Kiro => "kiro-cli",
        MiMoCode => "mimo",
        Nova => "nova",
        Poolside => "pool",
        Qoder => "qoder",
        Qwen => "qwen",
        ShiJu => "shiju",
        Sigit => "sigit",
        Snow => "snow",
        Stakpak => "stakpak",
        Trae => "traecli",
        Vibe => "vibe",
        VtCode => "vtcode",
    })
}

#[test]
fn all_45_native_clis_resolve_executable_and_official_unmanaged_recipes() {
    let unique: HashSet<AppId> = ALL_APPS.into_iter().collect();
    assert_eq!(unique.len(), 46);

    let mut cli_count = 0;
    for app in ALL_APPS {
        let expected = expected_executable(app);
        assert_eq!(executable(app), expected, "unexpected executable mapping for {app:?}");
        if expected.is_some() {
            cli_count += 1;
        }
    }
    assert_eq!(cli_count, 45);

    let no_official_installer = [
        ClaudeDesktop,
        ShiJu,
        Aionrs,
        CorustAgent,
        CortexCode,
        Harn,
        Junie,
        MiMoCode,
        Poolside,
        Stakpak,
        VtCode,
    ];
    for app in no_official_installer {
        for env in [Posix, Wsl, Windows] {
            assert!(
                official_install_command(app, env).is_none(),
                "{app:?} must not expose a one-shot official installer on {env:?}"
            );
        }
    }

    for env in [Posix, Wsl, Windows] {
        let vibe = official_install_command(Vibe, env).expect("Vibe uv installer");
        assert_eq!(vibe.program, "uv");
        assert_eq!(vibe.args, ["tool", "install", "mistral-vibe"]);

        let agy = official_install_command(Agy, env).expect("Agy official installer");
        let agy_script = agy.args.last().expect("Agy installer script");
        if matches!(env, Windows) {
            assert_eq!(agy.program, "powershell");
            assert!(agy_script.contains("https://antigravity.google/cli/install.ps1"));
        } else {
            assert_eq!(agy.program, "bash");
            assert!(agy_script.contains("https://antigravity.google/cli/install.sh"));
        }
    }

    for (app, posix_url, windows_url) in [
        (Cursor, "https://cursor.com/install", "https://cursor.com/install?win32=true"),
        (Droid, "https://app.factory.ai/cli", "https://app.factory.ai/cli/windows"),
        (
            Goose,
            "https://github.com/aaif-goose/goose/releases/download/stable/download_cli.sh",
            "https://github.com/aaif-goose/goose/releases/download/stable/download_cli.ps1",
        ),
        (Kiro, "https://cli.kiro.dev/install", "https://cli.kiro.dev/install.ps1"),
        (Trae, "https://trae.cn/trae-cli/install.sh", "https://trae.cn/trae-cli/install.ps1"),
    ] {
        for env in [Posix, Wsl] {
            let cmd = official_install_command(app, env).expect("POSIX official script");
            assert_eq!(cmd.program, "bash");
            let script = cmd.args.last().expect("script body");
            assert!(script.contains(posix_url), "{app:?} missing {posix_url}: {script}");
        }
        let win = official_install_command(app, Windows).expect("Windows official script");
        assert_eq!(win.program, "powershell");
        let script = win.args.last().expect("PowerShell script body");
        assert!(script.contains("Invoke-RestMethod"), "{app:?} missing Invoke-RestMethod");
        assert!(script.contains(windows_url), "{app:?} missing {windows_url}: {script}");
    }

    assert!(official_install_command(Auggie, Wsl).is_none());
    assert!(official_install_command_for_host(Auggie, Posix, true).is_none());
    assert!(official_install_command_for_host(Auggie, Posix, false).is_some());
    assert_eq!(official_install_command(Auggie, Posix).is_none(), cfg!(target_os = "linux"));
    let auggie_win = official_install_command(Auggie, Windows).expect("Auggie Windows npm");
    assert_eq!(auggie_win.program, "npm");
    assert_eq!(auggie_win.args, ["i", "-g", "@augmentcode/auggie@latest"]);

    assert!(
        manual_commands::commands_for(
            Auggie,
            ManualPlatform::Linux,
            ManualMethod::Npm,
            ManualAction::Install
        )
        .is_empty()
    );
    let vibe_manual = manual_commands::commands_for(
        Vibe,
        ManualPlatform::MacOs,
        ManualMethod::Native,
        ManualAction::Install,
    );
    assert_eq!(vibe_manual.len(), 1);
    assert_eq!(vibe_manual[0].text, "'uv' 'tool' 'install' 'mistral-vibe'");
    let kilo_manual = manual_commands::commands_for(
        KiloCode,
        ManualPlatform::MacOs,
        ManualMethod::Npm,
        ManualAction::Install,
    );
    assert_eq!(kilo_manual.len(), 1);
    assert_eq!(kilo_manual[0].text, "'npm' 'i' '-g' '@kilocode/cli@latest'");

    for (app, pkg) in [
        (Codex, "@openai/codex@latest"),
        (Gemini, "@google/gemini-cli@latest"),
        (OpenClaw, "openclaw@latest"),
        (Pi, "@earendil-works/pi-coding-agent@latest"),
        (Dsh, "@deepseek-ai/dsh@latest"),
        (Amp, "@ampcode/cli@latest"),
        (Autohand, "autohand-cli@latest"),
        (CodeBuddy, "@tencent-ai/codebuddy-code@latest"),
        (Copilot, "@github/copilot@latest"),
        (DeepAgents, "deepagents-acp@latest"),
        (DimCode, "dimcode@latest"),
        (Dirac, "dirac-cli@latest"),
        (GlmAgent, "glm-acp-agent@latest"),
        (Iflow, "@iflow-ai/iflow-cli@latest"),
        (KiloCode, "@kilocode/cli@latest"),
        (Nova, "@compass-ai/nova@latest"),
        (Qoder, "@qoder-ai/qodercli@latest"),
        (Qwen, "@qwen-code/qwen-code@latest"),
        (Sigit, "@getsigit/sigit@latest"),
        (Snow, "snow-ai@latest"),
    ] {
        for env in [Posix, Wsl, Windows] {
            let cmd = official_install_command(app, env).expect("npm global CLI recipe");
            assert_eq!(cmd.program, "npm");
            assert_eq!(&cmd.args[..3], &["i", "-g", pkg]);
            assert_eq!(cmd.args, npm::install_args(app).unwrap());
        }
    }

    for app in ALL_APPS {
        for env in [Posix, Wsl, Windows] {
            if let Some(cmd) = official_install_command(app, env) {
                let combined = format!("{} {}", cmd.program, cmd.args.join(" "));
                for forbidden in [
                    "--dir",
                    "shiju-agy",
                    "shiju-hermes",
                    "shiju-omp",
                    ".shiju-trae",
                    ".vibe-native",
                    "npm_config_prefix",
                    "PI_INSTALL_DIR",
                    "HERMES_HOME",
                ] {
                    assert!(
                        !combined.contains(forbidden),
                        "{app:?} on {env:?} leaked managed isolation token {forbidden}: {combined}"
                    );
                }
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn official_script_recipes_execute_in_host_home_without_private_dir() {
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};

    for (app, url) in [
        (Cursor, "https://cursor.com/install"),
        (Droid, "https://app.factory.ai/cli"),
        (Goose, "https://github.com/aaif-goose/goose/releases/download/stable/download_cli.sh"),
        (Kiro, "https://cli.kiro.dev/install"),
        (Trae, "https://trae.cn/trae-cli/install.sh"),
    ] {
        for env in [InstallEnvironment::Posix, InstallEnvironment::Wsl] {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().join("real-home");
            let tools = dir.path().join("tools");
            let log = dir.path().join("log");
            fs::create_dir_all(&home).unwrap();
            fs::create_dir_all(&tools).unwrap();
            fs::create_dir_all(&log).unwrap();

            let curl = tools.join("curl");
            fs::write(
                &curl,
                "#!/bin/sh\nout=''\nprev=''\nfor arg in \"$@\"; do\n  printf '%s\\n' \"$arg\" >> \"$LOG/curl\"\n  if [ \"$prev\" = '-o' ]; then out=\"$arg\"; fi\n  prev=\"$arg\"\ndone\nprintf 'printf \"%%s|%%s|%%s\\\\n\" \"$HOME\" \"${npm_config_prefix:-}\" \"${CONFIGURE:-}\" > \"$LOG/ran\"\\n' > \"$out\"\n",
            )
            .unwrap();
            fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();

            let recipe = official_install_command(app, env).unwrap();
            let mut command = Command::new(recipe.program);
            command.args(&recipe.args);
            HostProcessEnvironment { home: home.clone(), search_paths: vec![tools] }
                .apply(&mut command)
                .unwrap();
            command.env("LOG", &log);

            let status = command.status().unwrap();
            assert!(status.success(), "{app:?} failed on {env:?}");
            assert!(fs::read_to_string(log.join("curl")).unwrap().contains(url));
            let expected_configure = if app == Goose { "false" } else { "" };
            assert_eq!(
                fs::read_to_string(log.join("ran")).unwrap(),
                format!("{}||{expected_configure}\n", home.display())
            );
        }
    }
}
