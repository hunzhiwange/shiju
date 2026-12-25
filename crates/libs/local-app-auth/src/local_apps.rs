use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const HOST_ID: &str = "desktop-local";
#[cfg(unix)]
const PRINCIPAL_ID: &str = "desktop-local-user";

#[derive(Clone)]
pub struct Credentials {
    pub token: String,
}

pub fn policy_path(home: &Path, platform: &str, company: &str) -> PathBuf {
    let scope = serde_json::to_vec(&(platform, company)).expect("string tuple serializes");
    config_runtime_paths::home_config_dir(home)
        .join("local-apps")
        .join(hex::encode(Sha256::digest(scope)))
        .join("access.json")
}

pub fn auth_policy_path(home: &Path, platform: &str, company: &str) -> PathBuf {
    policy_path(home, platform, company).with_file_name("auth-access.json")
}

#[cfg(unix)]
fn check_directory(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::symlink_metadata(path)?;
    anyhow::ensure!(metadata.is_dir() && !metadata.is_symlink(), "授权目录不可为符号链接");
    anyhow::ensure!(
        metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o077 == 0,
        "授权目录权限不安全，请恢复为仅当前用户可访问"
    );
    Ok(())
}

#[cfg(unix)]
fn check_config(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::symlink_metadata(path)?;
    anyhow::ensure!(
        metadata.is_dir()
            && !metadata.is_symlink()
            && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.mode() & 0o022 == 0,
        "配置目录权限不安全或为符号链接"
    );
    Ok(())
}

#[cfg(unix)]
fn create_private_directory(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    match std::fs::DirBuilder::new().mode(0o700).create(path) {
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        result => result,
    }
}

#[cfg(unix)]
fn read_private(path: &Path) -> anyhow::Result<Vec<u8>> {
    use std::{
        io::Read,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    check_directory(path.parent().ok_or_else(|| anyhow::anyhow!("授权目录缺失"))?)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let metadata = file.metadata()?;
    anyhow::ensure!(
        metadata.is_file()
            && metadata.uid() == unsafe { libc::geteuid() }
            && metadata.mode() & 0o077 == 0
            && metadata.len() <= 65536,
        "授权文件权限或大小不安全"
    );
    let mut bytes = Vec::new();
    file.take(65537).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() <= 65536, "授权文件过大");
    Ok(bytes)
}

#[cfg(unix)]
pub fn restore(home: &Path, platform: &str, company: &str) -> anyhow::Result<Option<Credentials>> {
    let policy = policy_path(home, platform, company);
    if !policy.try_exists()? {
        return Ok(None);
    }
    let directory = policy.parent().ok_or_else(|| anyhow::anyhow!("授权目录缺失"))?;
    check_directory(directory.parent().ok_or_else(|| anyhow::anyhow!("授权目录缺失"))?)?;
    check_config(
        directory.parent().and_then(Path::parent).ok_or_else(|| anyhow::anyhow!("配置目录缺失"))?,
    )?;
    let bytes = read_private(&policy.with_file_name("credential"))?;
    let token = String::from_utf8(bytes)?;
    anyhow::ensure!(
        token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()),
        "本机授权凭证无效"
    );
    let document: serde_json::Value = serde_json::from_slice(&read_private(&policy)?)?;
    anyhow::ensure!(
        document["principals"][0]["token_sha256"] == hex::encode(Sha256::digest(token.as_bytes())),
        "本机授权凭证不匹配"
    );
    Ok(Some(Credentials { token }))
}

#[cfg(unix)]
pub fn initialize(home: &Path, platform: &str, company: &str) -> anyhow::Result<Credentials> {
    use std::{
        io::Write,
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
    };
    anyhow::ensure!(home.is_absolute() && home.is_dir(), "无法确定本机用户目录");
    anyhow::ensure!(!platform.trim().is_empty() && !company.trim().is_empty(), "缺少当前账号范围");
    if let Some(credentials) = restore(home, platform, company)? {
        return Ok(credentials);
    }
    let policy = policy_path(home, platform, company);
    let root =
        policy.parent().and_then(Path::parent).ok_or_else(|| anyhow::anyhow!("授权目录缺失"))?;
    let config = root.parent().ok_or_else(|| anyhow::anyhow!("配置目录缺失"))?;
    create_private_directory(config)?;
    check_config(config)?;
    create_private_directory(root)?;
    check_directory(root)?;
    let directory = policy.parent().ok_or_else(|| anyhow::anyhow!("授权目录缺失"))?;
    let staging = tempfile::Builder::new().prefix(".initialize-").tempdir_in(root)?;
    std::fs::set_permissions(staging.path(), std::fs::Permissions::from_mode(0o700))?;
    let paths = search_paths(home);
    let mut entropy = [0u8; 32];
    getrandom::fill(&mut entropy).map_err(|_| anyhow::anyhow!("无法生成安全的本机授权"))?;
    let token = hex::encode(entropy);
    let document = serde_json::json!({
        "principals": [{"id": PRINCIPAL_ID, "token_sha256": hex::encode(Sha256::digest(token.as_bytes())),
            "grants": [{"platform_id": platform, "company_id": company, "host_id": HOST_ID,
                "actions": ["install", "update", "uninstall"], "launch": true}]}],
        "hosts": [{"id": HOST_ID, "online": true, "binding": "local", "home": home,
            "search_paths": paths, "applications": if cfg!(target_os = "macos") { PathBuf::from("/Applications") } else { home.join(".local/share/applications") }}]
    });
    for (name, bytes) in [
        ("credential", token.as_bytes().to_vec()),
        ("access.json", serde_json::to_vec_pretty(&document)?),
    ] {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(staging.path().join(name))?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    if directory.exists() {
        return restore(home, platform, company)?
            .ok_or_else(|| anyhow::anyhow!("本机授权目录已存在但不完整，请检查后重试"));
    }
    if let Err(error) = std::fs::rename(staging.path(), directory) {
        return restore(home, platform, company)?.ok_or_else(|| error.into());
    }
    Ok(Credentials { token })
}

#[cfg(unix)]
fn search_paths(home: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for relative in [
        ".local/bin",
        ".npm-global/bin",
        ".volta/bin",
        ".bun/bin",
        ".cargo/bin",
        "bin",
        ".opencode/bin",
        ".kimi-code/bin",
        ".grok/bin",
        ".minimax-code/bin",
        ".local/share/mise/shims",
        "Library/pnpm",
        ".local/share/pnpm",
    ] {
        paths.push(home.join(relative));
    }
    for relative in [".nvm/versions/node", ".local/share/mise/installs/node"] {
        let mut entries: Vec<_> = std::fs::read_dir(home.join(relative))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join("bin"))
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();
        paths.extend(entries);
    }
    for path in [
        "/opt/homebrew/bin",
        "/home/linuxbrew/.linuxbrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
    ] {
        if Path::new(path).is_dir() {
            paths.push(path.into());
        }
    }
    if let Some(value) = std::env::var_os("PATH") {
        for path in std::env::split_paths(&value) {
            if path.is_absolute()
                && !is_legacy_managed_apps_path(&path)
                && path.is_dir()
                && !paths.contains(&path)
            {
                paths.push(path);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let path = PathBuf::from(
            "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS",
        );
        if path.is_dir() && !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths.truncate(64);
    paths
}

#[cfg(unix)]
fn is_legacy_managed_apps_path(path: &Path) -> bool {
    if path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("acp-runtime")) {
        return true;
    }
    let Some(bin) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(apps_dir) = path.parent() else {
        return false;
    };
    let Some(owner_dir) = apps_dir.parent().and_then(Path::file_name).and_then(|s| s.to_str())
    else {
        return false;
    };
    bin == "bin"
        && apps_dir.file_name().and_then(|s| s.to_str()) == Some("apps")
        && matches!(
            owner_dir,
            config_runtime_paths::PROD_HOME_CONFIG_DIR_NAME
                | config_runtime_paths::DEV_HOME_CONFIG_DIR_NAME
                | config_runtime_paths::PROD_APP_DIR_NAME
                | config_runtime_paths::DEV_APP_DIR_NAME
        )
}

#[cfg(not(unix))]
pub fn restore(_: &Path, _: &str, _: &str) -> anyhow::Result<Option<Credentials>> {
    anyhow::bail!("此系统暂不支持本机应用授权")
}
#[cfg(not(unix))]
pub fn initialize(_: &Path, _: &str, _: &str) -> anyhow::Result<Credentials> {
    anyhow::bail!("此系统暂不支持本机应用授权")
}

#[cfg(all(test, unix))]
#[path = "local_apps_tests.rs"]
mod tests;
