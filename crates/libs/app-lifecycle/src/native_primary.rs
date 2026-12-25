use vw_api_app_identity::AppId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallEnvironment {
    Posix,
    Wsl,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallCommand {
    pub program: &'static str,
    pub args: Vec<String>,
}

pub fn install_command(
    app: AppId,
    environment: InstallEnvironment,
) -> Result<InstallCommand, &'static str> {
    let url = match app {
        AppId::Claude => "https://claude.ai/install.sh",
        AppId::OpenCode => "https://opencode.ai/install",
        _ => return Err("application has no reviewed primary native recipe"),
    };
    let npm_args = super::npm::install_args(app)?;
    match environment {
        InstallEnvironment::Windows => Ok(InstallCommand {
            program: "npm",
            args: npm_args.iter().map(|arg| (*arg).to_owned()).collect(),
        }),
        InstallEnvironment::Posix | InstallEnvironment::Wsl => {
            let npm = npm_args.iter().map(|arg| format!("'{arg}'")).collect::<Vec<_>>().join(" ");
            let script = format!(
                "(tmp=$(mktemp) || exit $?; trap 'rm -f \"$tmp\"' EXIT; curl -fsSL {url} -o \"$tmp\" && bash \"$tmp\") || npm {npm}"
            );
            Ok(InstallCommand { program: "bash", args: vec!["-c".into(), script] })
        }
    }
}
