use super::native_primary::{InstallCommand, InstallEnvironment};
use vw_api_app_identity::{AppId};

const HERMES_INSTALLER: &str =
    "https://raw.githubusercontent.com/NousResearch/hermes-agent/main/scripts/install";

pub fn install_command(
    app: AppId,
    environment: InstallEnvironment,
) -> Result<InstallCommand, &'static str> {
    recipe(app, environment, false)
}

pub fn update_command(
    app: AppId,
    environment: InstallEnvironment,
) -> Result<InstallCommand, &'static str> {
    recipe(app, environment, true)
}

fn recipe(
    app: AppId,
    environment: InstallEnvironment,
    update: bool,
) -> Result<InstallCommand, &'static str> {
    let base = match app {
        AppId::Hermes => HERMES_INSTALLER,
        AppId::Agy => "https://antigravity.google/cli/install",
        _ => return Err("application has no reviewed Hermes/Antigravity native recipe"),
    };
    if update && app == AppId::Agy {
        return Ok(InstallCommand { program: "agy", args: vec!["update".into()] });
    }
    match environment {
        InstallEnvironment::Posix | InstallEnvironment::Wsl => {
            let installer = format!(
                "(tmp=$(mktemp) || exit $?; trap 'rm -f \"$tmp\"' EXIT; curl -fsSL {base}.sh -o \"$tmp\" && bash \"$tmp\")"
            );
            let script = if update { format!("hermes update || {installer}") } else { installer };
            Ok(InstallCommand { program: "bash", args: vec!["-c".into(), script] })
        }
        InstallEnvironment::Windows => {
            let installer = format!(
                "& powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command '$ErrorActionPreference = \"Stop\"; Invoke-RestMethod \"{base}.ps1\" | Invoke-Expression'; exit $LASTEXITCODE"
            );
            let script = if update {
                format!(
                    "$ErrorActionPreference = 'Stop'; try {{ & hermes update; if ($LASTEXITCODE -eq 0) {{ exit 0 }} }} catch {{ }}; {installer}"
                )
            } else {
                installer
            };
            Ok(InstallCommand {
                program: "powershell",
                args: vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    script,
                ],
            })
        }
    }
}

pub fn agy_managed_install(directory: &std::path::Path) -> InstallCommand {
    InstallCommand { program: "bash", args: vec!["-c".into(),
        "(tmp=$(mktemp) || exit $?; trap 'rm -f \"$tmp\"' EXIT; curl -fsSL https://antigravity.google/cli/install.sh -o \"$tmp\" && bash \"$tmp\" --dir \"$1\")".into(),
        "shiju-agy-install".into(), directory.to_string_lossy().into_owned()] }
}

pub(super) fn hermes_managed_install(checkout: String) -> InstallCommand {
    InstallCommand {
        program: "bash",
        args: vec![
            "-c".into(),
            format!(
                r#"(tmp=$(mktemp) || exit $?; trap 'rm -f "$tmp"' EXIT; curl -fsSL {HERMES_INSTALLER}.sh -o "$tmp" && bash "$tmp" "$@")"#
            ),
            "shiju-hermes-install".into(),
            "--non-interactive".into(),
            "--skip-browser".into(),
            "--skip-computer-use".into(),
            "--no-gateway-service".into(),
            "--dir".into(),
            checkout,
        ],
    }
}
