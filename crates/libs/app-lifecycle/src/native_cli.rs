pub use super::native_primary::{InstallCommand, InstallEnvironment};
use vw_api_app_identity::AppId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostPlatform {
    MacosArm64,
    MacosX64,
    LinuxArm64,
    LinuxX64,
    WindowsArm64,
    WindowsX64,
}

impl HostPlatform {
    pub fn current() -> Option<Self> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => Some(Self::MacosArm64),
            ("macos", "x86_64") => Some(Self::MacosX64),
            ("linux", "aarch64") => Some(Self::LinuxArm64),
            ("linux", "x86_64") => Some(Self::LinuxX64),
            ("windows", "aarch64") => Some(Self::WindowsArm64),
            ("windows", "x86_64") => Some(Self::WindowsX64),
            _ => None,
        }
    }

    pub const fn is_linux(self) -> bool {
        matches!(self, Self::LinuxArm64 | Self::LinuxX64)
    }
}

pub fn executable(app: AppId) -> Option<&'static str> {
    use AppId::*;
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

pub fn official_install_command(
    app: AppId,
    environment: InstallEnvironment,
) -> Option<InstallCommand> {
    let linux_posix =
        cfg!(target_os = "linux") || HostPlatform::current().is_some_and(HostPlatform::is_linux);
    official_install_command_for_host(app, environment, linux_posix)
}

pub(super) fn official_install_command_for_host(
    app: AppId,
    environment: InstallEnvironment,
    linux_posix: bool,
) -> Option<InstallCommand> {
    use AppId::*;
    match app {
        Claude | OpenCode => super::native_primary::install_command(app, environment).ok(),
        GrokBuild | Mcode => super::native_grok_mcode::install_command(app, environment).ok(),
        Hermes | Agy => super::native_hermes_agy::install_command(app, environment).ok(),
        Kimi | Omp => super::native_kimi_omp::install_command(app, environment).ok(),
        Cursor | Droid | Goose | Kiro | Trae => Some(official_script_install(app, environment)),
        Vibe => Some(InstallCommand {
            program: "uv",
            args: vec!["tool".into(), "install".into(), "mistral-vibe".into()],
        }),
        Auggie
            if matches!(environment, InstallEnvironment::Wsl)
                || (matches!(environment, InstallEnvironment::Posix) && linux_posix) =>
        {
            None
        }
        ClaudeDesktop | ShiJu | Aionrs | CorustAgent | CortexCode | Harn | Junie | MiMoCode
        | Poolside | Stakpak | VtCode => None,
        _ => super::npm::install_args(app).ok().map(|args| InstallCommand {
            program: "npm",
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }),
    }
}

fn official_script_install(app: AppId, environment: InstallEnvironment) -> InstallCommand {
    use AppId::*;
    match environment {
        InstallEnvironment::Posix | InstallEnvironment::Wsl => {
            let (url, shell, prefix) = match app {
                Cursor => ("https://cursor.com/install", "bash", ""),
                Droid => ("https://app.factory.ai/cli", "sh", ""),
                Goose => (
                    "https://github.com/aaif-goose/goose/releases/download/stable/download_cli.sh",
                    "bash",
                    "export CONFIGURE=false; ",
                ),
                Kiro => ("https://cli.kiro.dev/install", "bash", ""),
                Trae => ("https://trae.cn/trae-cli/install.sh", "bash", ""),
                _ => unreachable!("official script recipe only supports reviewed native CLIs"),
            };
            let script = format!(
                "({prefix}tmp=$(mktemp) || exit $?; trap 'rm -f \"$tmp\"' EXIT; curl -fsSL --proto '=https' {url} -o \"$tmp\" && {shell} \"$tmp\")"
            );
            InstallCommand { program: "bash", args: vec!["-c".into(), script] }
        }
        InstallEnvironment::Windows => {
            let (url, prefix) = match app {
                Cursor => ("https://cursor.com/install?win32=true", ""),
                Droid => ("https://app.factory.ai/cli/windows", ""),
                Goose => (
                    "https://github.com/aaif-goose/goose/releases/download/stable/download_cli.ps1",
                    "$env:CONFIGURE = 'false'; ",
                ),
                Kiro => ("https://cli.kiro.dev/install.ps1", ""),
                Trae => ("https://trae.cn/trae-cli/install.ps1", ""),
                _ => unreachable!("official script recipe only supports reviewed native CLIs"),
            };
            let script = format!(
                "& powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command '$ErrorActionPreference = \"Stop\"; {prefix}& ([scriptblock]::Create((Invoke-RestMethod \"{url}\")))'; exit $LASTEXITCODE"
            );
            InstallCommand {
                program: "powershell",
                args: vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    script,
                ],
            }
        }
    }
}

#[cfg(test)]
#[path = "native_cli_tests.rs"]
mod tests;
