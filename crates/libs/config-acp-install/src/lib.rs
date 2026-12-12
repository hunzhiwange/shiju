#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcpInstallPlatform {
    Unix,
    Windows,
}

pub fn acp_install_command(agent: &str) -> Option<(&'static str, &'static [&'static str])> {
    if cfg!(target_os = "linux") && agent == "auggie" {
        return None;
    }
    acp_install_command_for_platform(
        agent,
        if cfg!(windows) { AcpInstallPlatform::Windows } else { AcpInstallPlatform::Unix },
    )
}

pub fn acp_install_command_for_platform(
    agent: &str,
    platform: AcpInstallPlatform,
) -> Option<(&'static str, &'static [&'static str])> {
    let args: &[&str] = match agent {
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
        "cortex-code" => return None,
        "corust-agent" => return None,
        "harn" => return None,
        "junie" => return None,
        "poolside" => return None,
        "stakpak" => return None,
        "vtcode" => return None,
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

pub fn acp_install_supported(agent: &str) -> bool {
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
