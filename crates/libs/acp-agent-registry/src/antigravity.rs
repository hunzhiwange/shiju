use std::path::PathBuf;

#[cfg(unix)]
use std::{
    fs::OpenOptions,
    io::Read,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
};

pub const ANTIGRAVITY_SESSION_MODEL_TARGET: bool = cfg!(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "windows", any(target_arch = "aarch64", target_arch = "x86_64")),
    all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "aarch64", target_arch = "x86_64")
    ),
));

#[cfg(unix)]
pub(crate) const REVIEWED_VERSION: &str = "1.5.27";

/// Google Antigravity CLI 1.5.27, reviewed with the native ACP server.
#[cfg(unix)]
pub fn reviewed_antigravity_executable(command: &str) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};

    let unreviewed = || format!("Antigravity session model requires the reviewed CLI {REVIEWED_VERSION} for this platform");
    let (size, checksum) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => {
            (265_953_392, "55432efe2bd326182fcdba1d7492a31e2e5b10ce8282beee6e3951e25131ffd3")
        }
        ("linux", "aarch64") if ANTIGRAVITY_SESSION_MODEL_TARGET => {
            (303_518_696, "8cfc8f3138f7f93a8d7803d450379f27db9319c144102ad75635ef5f41f7d049")
        }
        ("linux", "x86_64") if ANTIGRAVITY_SESSION_MODEL_TARGET => {
            (323_187_688, "fc82b2d1a2bd7e70eca6aca6e77094cc05026be44ded2de33019f5cb5749ae10")
        }
        _ => return Err(unreviewed()),
    };
    let path = if command.trim() == "agy" {
        super::agent_registry::resolve_local_agent_command(&["agy", "antigravity"])
            .map(PathBuf::from)
            .ok_or("Antigravity CLI is not installed")?
    } else {
        PathBuf::from(command.trim())
    };
    if !path.is_absolute() {
        return Err("Antigravity ACP executable must be absolute".into());
    }
    let path = path.canonicalize().map_err(|_| "Antigravity CLI is not installed")?;
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .map_err(|_| "Cannot open Antigravity CLI")?;
    let metadata = file.metadata().map_err(|_| "Cannot inspect Antigravity CLI")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 || metadata.len() != size {
        return Err(unreviewed());
    }
    let mut hash = Sha256::new();
    let mut chunk = [0; 64 * 1024];
    loop {
        let count = file.read(&mut chunk).map_err(|_| "Cannot read Antigravity CLI")?;
        if count == 0 {
            break;
        }
        hash.update(&chunk[..count]);
    }
    if hex::encode(hash.finalize()) != checksum {
        return Err(unreviewed());
    }
    Ok(path)
}

#[cfg(windows)]
pub fn reviewed_antigravity_executable(command: &str) -> Result<PathBuf, String> {
    crate::verify_windows_acp_launch("antigravity", command.trim(), &["acp".into()], true)
}

#[cfg(not(any(unix, windows)))]
pub fn reviewed_antigravity_executable(_command: &str) -> Result<PathBuf, String> {
    Err("Antigravity session model has no reviewed executable for this platform".into())
}
