//! 内置 ACP 的固定安装命令，供界面展示和网关执行共用。
//!
//! 原生安装器来源：cursor.com/install、app.factory.ai/cli、
//! aaif-goose/goose 的 download_cli、trae.cn/trae-cli、cli.kiro.dev/install。
//! CodeBuddy 使用官方 @tencent-ai/codebuddy-code，Snow 使用 snow-ai；
//! Vibe 使用 mistral-vibe，Hermes 必须安装 hermes-agent 的 acp/cli extras。
//! 同时保持 Unix/Windows 显式映射，禁止从客户端传入脚本、URL 或包名。

/// 安装命令始终按网关操作系统选择，与桌面客户端所在系统无关。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcpInstallPlatform {
    Unix,
    Windows,
}

/// 仅允许内置包和固定的官方安装器，不执行用户提供的 shell 文本。
pub fn acp_install_command(agent: &str) -> Option<(&'static str, &'static [&'static str])> {
    if cfg!(target_os = "linux") && agent == "auggie" {
        return None;
    }
    acp_install_command_for_platform(
        agent,
        if cfg!(windows) { AcpInstallPlatform::Windows } else { AcpInstallPlatform::Unix },
    )
}

/// 纯数据选择，允许在任一宿主上验证 Unix 与 Windows 的安装契约。
pub fn acp_install_command_for_platform(
    agent: &str,
    platform: AcpInstallPlatform,
) -> Option<(&'static str, &'static [&'static str])> {
    let args: &[&str] = match agent {
        // Native CLI and ShiJu bridge are separate artifacts; no guessed npm installer.
        "aionrs" => return None,
        "autohand" => {
            return Some(match platform {
                AcpInstallPlatform::Unix => (
                    "env",
                    &[
                        "AUTOHAND_SKIP_AHTRACES_INSTALL=1",
                        "AUTOHAND_SKIP_COMPUTER_CONTROL_INSTALL=1",
                        "npm",
                        "install",
                        "-g",
                        "autohand-cli@0.9.11",
                    ],
                ),
                AcpInstallPlatform::Windows => (
                    "powershell",
                    &[
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        "$env:AUTOHAND_SKIP_AHTRACES_INSTALL='1'; $env:AUTOHAND_SKIP_COMPUTER_CONTROL_INSTALL='1'; & npm install -g autohand-cli@0.9.11; exit $LASTEXITCODE",
                    ],
                ),
            });
        }
        // Cortex Code uses the checksum-pinned managed archive on Darwin arm64.
        "cortex-code" => return None,
        // Corust uses a checksum-pinned managed archive on macOS arm64.
        "corust-agent" => return None,
        // Harn uses the separately reviewed native distribution and pipeline on
        // Darwin arm64. There is no shell fallback on other platforms.
        "harn" => return None,
        // Junie uses a reviewed signed app bundle and managed launcher on Darwin arm64.
        "junie" => return None,
        // Poolside uses the pinned managed native installer.
        "poolside" => return None,
        // Stakpak uses the checksum-pinned managed archive on Darwin arm64.
        "stakpak" => return None,
        // VT Code uses the verified native archive on Darwin arm64.
        "vtcode" => return None,
        // The official omp executable requires Bun >=1.4.4 on the gateway host.
        "omp" => &["install", "-g", "@oh-my-pi/pi-coding-agent@18.22.0"],
        "mimo-code" => &["install", "-g", "@mimo-ai/cli@0.1.17"],
        "amp-acp" => &["install", "-g", "amp-acp@0.12.0"],
        "sigit" => &["install", "-g", "@smbcloud/sigit@1.7.10"],
        "nova" => &["install", "-g", "@compass-ai/nova@1.1.65"],
        "grok" => &["install", "-g", "@xai-official/grok@1.0.77"],
        "glm-acp-agent" => &["install", "-g", "glm-acp-agent@1.17.1"],
        "dirac" => &["install", "-g", "dirac-cli@0.5.24"],
        "dimcode" => &["install", "-g", "dimcode@0.5.28"],
        "deepagents" => &["install", "-g", "deepagents-acp@0.1.42"],
        "claude" => &["install", "-g", "@agentclientprotocol/claude-agent-acp@^0.26.0"],
        "codex" => &["install", "-g", "@agentclientprotocol/codex-acp@latest"],
        "gemini" => &["install", "-g", "@google/gemini-cli@latest"],
        "auggie" => &["install", "-g", "@augmentcode/auggie@latest"],
        "codebuddy" => &["install", "-g", "@tencent-ai/codebuddy-code"],
        "snow" => &["install", "-g", "snow-ai"],
        "copilot" => &["install", "-g", "@github/copilot"],
        "iflow" => &["install", "-g", "@iflow-ai/iflow-cli"],
        "kilocode" => &["install", "-g", "@kilocode/cli"],
        "opencode" => &["install", "-g", "opencode-ai@latest"],
        "openclaw" => &["install", "-g", "openclaw"],
        "pi" => &["install", "-g", "pi-acp@^0.0.22"],
        "qoder" => &["install", "-g", "@qoder-ai/qodercli@latest"],
        "qwen" => &["install", "-g", "@qwen-code/qwen-code@latest"],
        "kimi" => &["install", "-g", "@moonshot-ai/kimi-code@2.5.0"],
        "vibe" => return Some(("uv", &["tool", "install", "--python", "3.13", "mistral-vibe"])),
        "hermes" => {
            return Some(("uv", &["tool", "install", "--python", "3.13", "hermes-agent[acp,cli]"]));
        }
        "antigravity" | "cursor" | "droid" | "goose" | "trae" | "kiro" => {
            return official_installer(agent, platform);
        }
        _ => return None,
    };
    Some(("npm", args))
}

// 固定 URL 和固定参数；下载失败必须使整条安装命令失败。Goose 禁止进入交互配置。
fn official_installer(
    agent: &str,
    platform: AcpInstallPlatform,
) -> Option<(&'static str, &'static [&'static str])> {
    match (agent, platform) {
        ("antigravity", AcpInstallPlatform::Unix) => Some((
            "bash",
            &[
                "-c",
                "set -e; tmp=$(mktemp); trap 'rm -f \"$tmp\"' EXIT; curl -fsSL --proto '=https' https://antigravity.google/cli/install.sh -o \"$tmp\"; bash \"$tmp\"",
            ],
        )),
        ("kiro", AcpInstallPlatform::Unix) => Some((
            "bash",
            &[
                "-c",
                "set -euo pipefail; curl -fsSL --proto '=https' https://cli.kiro.dev/install | bash",
            ],
        )),
        ("kiro", AcpInstallPlatform::Windows) => Some((
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference='Stop'; & ([scriptblock]::Create((Invoke-RestMethod 'https://cli.kiro.dev/install.ps1')))",
            ],
        )),
        ("cursor", AcpInstallPlatform::Unix) => Some((
            "bash",
            &[
                "-c",
                "set -euo pipefail; curl -fsSL --proto '=https' https://cursor.com/install | bash",
            ],
        )),
        ("droid", AcpInstallPlatform::Unix) => Some((
            "bash",
            &[
                "-c",
                "set -euo pipefail; curl -fsSL --proto '=https' https://app.factory.ai/cli | sh",
            ],
        )),
        ("goose", AcpInstallPlatform::Unix) => Some((
            "bash",
            &[
                "-c",
                "set -euo pipefail; export CONFIGURE=false; curl -fsSL --proto '=https' https://github.com/aaif-goose/goose/releases/download/stable/download_cli.sh | bash",
            ],
        )),
        ("trae", AcpInstallPlatform::Unix) => Some((
            "bash",
            &[
                "-c",
                "set -euo pipefail; curl -fsSL --proto '=https' https://trae.cn/trae-cli/install.sh | bash",
            ],
        )),
        ("cursor", AcpInstallPlatform::Windows) => Some((
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference='Stop'; & ([scriptblock]::Create((Invoke-RestMethod 'https://cursor.com/install?win32=true')))",
            ],
        )),
        ("droid", AcpInstallPlatform::Windows) => Some((
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference='Stop'; & ([scriptblock]::Create((Invoke-RestMethod 'https://app.factory.ai/cli/windows')))",
            ],
        )),
        ("goose", AcpInstallPlatform::Windows) => Some((
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference='Stop'; $env:CONFIGURE='false'; & ([scriptblock]::Create((Invoke-RestMethod 'https://github.com/aaif-goose/goose/releases/download/stable/download_cli.ps1')))",
            ],
        )),
        ("trae", AcpInstallPlatform::Windows) => Some((
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference='Stop'; & ([scriptblock]::Create((Invoke-RestMethod 'https://trae.cn/trae-cli/install.ps1')))",
            ],
        )),
        _ => None,
    }
}

/// Managed native distributions do not have a shell installation command.
/// Keep their platform support explicit while using the same system install endpoint.
pub fn acp_install_supported(agent: &str) -> bool {
    // Windows installation availability comes from the gateway's per-architecture contract.
    if cfg!(windows) {
        return false;
    }
    if cfg!(target_os = "linux") {
        match agent {
            "corust-agent" => return cfg!(all(target_env = "gnu", target_arch = "x86_64")),
            "junie" | "mimo-code" | "omp" | "poolside" | "stakpak" | "trae" | "vtcode" => {
                return cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")));
            }
            _ => {}
        }
    }
    (matches!(agent, "aionrs" | "cortex-code" | "harn" | "junie" | "vtcode" | "stakpak" | "poolside") && cfg!(all(target_os = "macos", target_arch = "aarch64")))
        || (agent == "corust-agent" && cfg!(all(target_os = "macos", target_arch = "aarch64")))
        || acp_install_command(agent).is_some()
}

#[cfg(test)]
#[path = "acp_install_tests.rs"]
mod tests;
