use vw_api_app_identity::AppId;

pub use app_versions::latest::open_code_cli_version;
use app_versions::latest::{NPM_REGISTRY, NpmReleaseSource, native_cli_npm_source};

pub fn open_code_cli_install_args(version: &str) -> Result<Vec<String>, &'static str> {
    native_cli_install_args(AppId::OpenCode, version)
}

pub fn native_cli_install_args(app: AppId, version: &str) -> Result<Vec<String>, &'static str> {
    let source = native_cli_npm_source(app).ok_or("no fixed native CLI npm source")?;
    let scripts = allow_scripts(app).then_some(source.package);
    fixed_install_args(source, scripts, version)
}

pub(super) fn allow_scripts(app: AppId) -> bool {
    matches!(app, AppId::Claude | AppId::GrokBuild | AppId::OpenCode)
}

pub(super) fn fixed_install_args(
    source: NpmReleaseSource,
    scripts: Option<&'static str>,
    version: &str,
) -> Result<Vec<String>, &'static str> {
    let version = source.version(version).ok_or("invalid fixed native CLI version")?;
    let mut args = vec![
        "install".into(),
        "--global".into(),
        format!("{}@{version}", source.package),
        format!("--registry={NPM_REGISTRY}"),
        "--engine-strict".into(),
        "--include=optional".into(),
    ];
    if let Some(scripts) = scripts {
        args.push("--ignore-scripts=false".into());
        args.push(format!("--allow-scripts={scripts}"));
    } else {
        args.push("--ignore-scripts=true".into());
    }
    Ok(args)
}

/// Fixed npm argv for the authorized executor, never a shell command.
/// No caller-supplied package, version, script or extra argument is accepted.
/// The executor must pass these as separate arguments to its authorized npm
/// executable, including on Windows/WSL; do not join them into shell source.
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
        _ => {
            return Err("application has no reviewed npm installation recipe");
        }
    };
    Ok(args)
}

/// Selectable npm releases are stable versions. The gateway still checks the
/// package identity and installed manifest again during preflight.
pub fn is_newer_cli_version(candidate: &str, installed: &str) -> bool {
    let source = NpmReleaseSource { package: "", minimum_major: 0 };
    matches!(
        (source.version(candidate), source.version(installed)),
        (Some(next), Some(current)) if next > current
    )
}
