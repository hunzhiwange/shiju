use app_versions::latest::NpmReleaseSource;
pub use app_versions::latest::open_code_cli_version;
use vw_api_app_identity::AppId;

pub fn package_name(app: AppId) -> Option<&'static str> {
    use AppId::*;
    Some(match app {
        Claude => "@anthropic-ai/claude-code",
        Codex => "@openai/codex",
        Gemini => "@google/gemini-cli",
        GrokBuild => "@xai-official/grok",
        OpenCode => "opencode-ai",
        OpenClaw => "openclaw",
        Pi => "@earendil-works/pi-coding-agent",
        Mcode => "@minimax-ai/code",
        Kimi => "@moonshot-ai/kimi-code",
        Dsh => "@deepseek-ai/dsh",
        Amp => "@ampcode/cli",
        Auggie => "@augmentcode/auggie",
        Autohand => "autohand-cli",
        CodeBuddy => "@tencent-ai/codebuddy-code",
        Copilot => "@github/copilot",
        DeepAgents => "deepagents-acp",
        DimCode => "dimcode",
        Dirac => "dirac-cli",
        Droid => "@factory/cli",
        GlmAgent => "glm-acp-agent",
        Iflow => "@iflow-ai/iflow-cli",
        KiloCode => "@kilocode/cli",
        Nova => "@compass-ai/nova",
        Qoder => "@qoder-ai/qodercli",
        Qwen => "@qwen-code/qwen-code",
        Sigit => "@getsigit/sigit",
        Snow => "snow-ai",
        _ => return None,
    })
}

pub fn install_args(app: AppId) -> Result<&'static [&'static str], &'static str> {
    use AppId::*;
    let args: &'static [&'static str] = match app {
        Claude => &[
            "i",
            "-g",
            "@anthropic-ai/claude-code@latest",
            "--ignore-scripts=false",
            "--include=optional",
            "--allow-scripts=@anthropic-ai/claude-code",
        ],
        Codex => &["i", "-g", "@openai/codex@latest"],
        Gemini => &["i", "-g", "@google/gemini-cli@latest"],
        GrokBuild => &[
            "i",
            "-g",
            "@xai-official/grok@latest",
            "--ignore-scripts=false",
            "--include=optional",
            "--allow-scripts=@xai-official/grok",
        ],
        OpenCode => &[
            "i",
            "-g",
            "opencode-ai@latest",
            "--ignore-scripts=false",
            "--include=optional",
            "--allow-scripts=opencode-ai",
        ],
        OpenClaw => &["i", "-g", "openclaw@latest"],
        Pi => &["i", "-g", "@earendil-works/pi-coding-agent@latest"],
        Mcode => &[
            "i",
            "-g",
            "@minimax-ai/code@latest",
            "--ignore-scripts=false",
            "--include=optional",
            "--allow-scripts=@minimax-ai/code,better-sqlite3",
        ],
        Kimi => &["i", "-g", "@moonshot-ai/kimi-code@latest"],
        Dsh => &["i", "-g", "@deepseek-ai/dsh@latest", "--engine-strict"],
        Amp => &["i", "-g", "@ampcode/cli@latest"],
        Auggie => &["i", "-g", "@augmentcode/auggie@latest"],
        Autohand => &["i", "-g", "autohand-cli@latest"],
        CodeBuddy => &["i", "-g", "@tencent-ai/codebuddy-code@latest"],
        Copilot => &["i", "-g", "@github/copilot@latest"],
        DeepAgents => &["i", "-g", "deepagents-acp@latest"],
        DimCode => &["i", "-g", "dimcode@latest"],
        Dirac => &["i", "-g", "dirac-cli@latest"],
        Droid => &["i", "-g", "@factory/cli@latest"],
        GlmAgent => &["i", "-g", "glm-acp-agent@latest"],
        Iflow => &["i", "-g", "@iflow-ai/iflow-cli@latest"],
        KiloCode => &["i", "-g", "@kilocode/cli@latest"],
        Nova => &["i", "-g", "@compass-ai/nova@latest"],
        Qoder => &["i", "-g", "@qoder-ai/qodercli@latest"],
        Qwen => &["i", "-g", "@qwen-code/qwen-code@latest"],
        Sigit => &["i", "-g", "@getsigit/sigit@latest"],
        Snow => &["i", "-g", "snow-ai@latest"],
        _ => {
            return Err("application has no reviewed npm installation recipe");
        }
    };
    Ok(args)
}

pub fn is_newer_cli_version(candidate: &str, installed: &str) -> bool {
    let source = NpmReleaseSource { package: "", minimum_major: 0 };
    matches!(
        (source.version(candidate), source.version(installed)),
        (Some(next), Some(current)) if next > current
    )
}
