use super::executable;
use acp_agent_registry::{InstallLog, run_installer};
use semver::Version;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const VERSION: &str = "1.14.0";
const PACKAGE: &str = "chrome-devtools-mcp";
const ENTRY: &str = "out/Default/gen/src/bin/chrome-devtools-mcp.js";
const FLAGS: [&str; 3] = ["--isolated", "--no-usage-statistics", "--no-performance-crux"];

pub(super) fn target_version() -> Version {
    Version::parse(VERSION).expect("bundled version must be valid")
}

pub(super) fn install_root() -> Result<PathBuf, String> {
    let home = directories::UserDirs::new().ok_or("无法定位用户主目录")?;
    Ok(config_runtime_paths::home_config_dir(home.home_dir()).join("bin/chrome-devtools"))
}

fn prefix(root: &Path, version: &Version) -> PathBuf {
    root.join(format!("v{version}"))
}

pub(super) fn entry_at(root: &Path, version: &Version) -> PathBuf {
    prefix(root, version).join("node_modules").join(PACKAGE).join(ENTRY)
}

fn node_name() -> &'static str {
    if cfg!(windows) { "node.exe" } else { "node" }
}

fn npm_name() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

pub(super) fn managed_version(config: &Value, root: &Path) -> Option<Version> {
    let command = Path::new(config["command"].as_str()?);
    let args = config["args"].as_array()?;
    let env = match config.get("env") {
        Some(env) => env.as_array()?.as_slice(),
        None => &[],
    };
    if let [entry, flags @ ..] = args.as_slice()
        && flags_match(flags)
        && env.is_empty()
        && command.is_absolute()
        && command.file_name()?.to_str()? == node_name()
    {
        let entry = Path::new(entry.as_str()?);
        let version_directory = entry.strip_prefix(root).ok()?.components().next()?;
        let version =
            Version::parse(version_directory.as_os_str().to_str()?.strip_prefix('v')?).ok()?;
        return (entry == entry_at(root, &version).as_path()).then_some(version);
    }

    // Legacy installations used npx and populated PATH so its shebang could find Node.
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    let [yes, package, flags @ ..] = args.as_slice() else { return None };
    if yes != "-y"
        || !flags_match(flags)
        || !(env.is_empty()
            || matches!(env, [entry] if entry["name"] == "PATH" && entry["value"].is_string()))
        || (command != Path::new(npx)
            && shell_command::resolve_executable(npx).as_deref() != Some(command))
    {
        return None;
    }
    Version::parse(package.as_str()?.strip_prefix(PACKAGE)?.strip_prefix('@')?).ok()
}

fn flags_match(args: &[Value]) -> bool {
    args.len() == FLAGS.len()
        && args.iter().zip(FLAGS).all(|(arg, flag)| arg.as_str() == Some(flag))
}

pub(super) fn is_installed(config: &Value, root: &Path, version: &Version) -> bool {
    let entry = entry_at(root, version);
    config["args"][0].as_str().is_some_and(|arg| Path::new(arg) == entry.as_path())
        && entry.is_file()
        && config["command"].as_str().is_some_and(|command| Path::new(command).is_file())
}

fn node_path() -> Result<PathBuf, String> {
    shell_command::resolve_executable(node_name())
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "找不到 Node.js，请安装 Node.js LTS 和 npm".into())
}

fn npm_args<'a>(prefix: &'a str, package: &'a str) -> [&'a str; 8] {
    [
        "install",
        "--prefix",
        prefix,
        "--save-exact",
        "--ignore-scripts",
        "--no-audit",
        "--no-fund",
        package,
    ]
}

fn set_launcher(config: &mut Value, node: &Path, entry: &Path) -> Result<(), String> {
    config["command"] = json!(executable(node)?);
    let args = std::iter::once(executable(entry)?).chain(FLAGS).collect::<Vec<_>>();
    config["args"] = json!(args);
    config.as_object_mut().expect("MCP registration is an object").remove("env");
    Ok(())
}

pub(super) fn manual(
    configuration: &mut Value,
    root: &Path,
    version: &Version,
) -> Result<String, String> {
    let node = node_path()?;
    set_launcher(configuration, &node, &entry_at(root, version))?;
    let prefix = prefix(root, version);
    let package = format!("{PACKAGE}@{version}");
    let quote = |arg: &str| {
        let escaped =
            if cfg!(windows) { arg.replace('\'', "''") } else { arg.replace('\'', "'\"'\"'") };
        format!("'{escaped}'")
    };
    let args = npm_args(executable(&prefix)?, &package).map(quote).join(" ");
    Ok(format!("{} {args}", npm_name()))
}

pub(super) async fn install(
    configuration: &mut Value,
    root: &Path,
    version: &Version,
    log: &mut InstallLog,
) -> Result<(), String> {
    let node = node_path()?;
    let prefix = prefix(root, version);
    let entry = entry_at(root, version);
    let package = format!("{PACKAGE}@{version}");
    if !entry.is_file() {
        let npm = shell_command::resolve_executable(npm_name())
            .ok_or("找不到 npm，请安装 Node.js LTS 和 npm")?;
        std::fs::create_dir_all(&prefix)
            .map_err(|error| format!("无法创建 Chrome DevTools MCP 安装目录：{error}"))?;
        tokio::time::timeout(
            Duration::from_secs(120),
            run_installer(
                log,
                "通过 npm 下载 Chrome DevTools MCP",
                executable(&npm)?,
                &npm_args(executable(&prefix)?, &package),
            ),
        )
        .await
        .map_err(|_| "Chrome DevTools MCP 下载超时")??;
    }
    tokio::time::timeout(
        Duration::from_secs(10),
        run_installer(
            log,
            "验证 Chrome DevTools MCP",
            executable(&node)?,
            &[executable(&entry)?, "--help"],
        ),
    )
    .await
    .map_err(|_| "Chrome DevTools MCP 验证超时")??;
    set_launcher(configuration, &node, &entry)
}
