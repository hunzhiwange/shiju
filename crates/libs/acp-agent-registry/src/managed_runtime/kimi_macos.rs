//! Review the native Kimi Code entry before a macOS connection-bound launch.

use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::Read,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};

// Official Kimi Code Darwin arm64 binary, recorded in cli-versions.json.
pub(super) const REVIEWED_VERSION: &str = "2.5.0";
const SHA256: &str = "d4dd02d40f18f3a784699fc37ae0c55d676a4704c37a3b91ab96541b0db673a1";

pub(super) fn verify(command: &str) -> Result<(), String> {
    if !cfg!(target_arch = "aarch64") {
        return Err(
            "Kimi Code bound connections require the reviewed Darwin arm64 executable".into()
        );
    }
    let path = Path::new(command);
    if !path.is_absolute() {
        return Err("Kimi Code executable must be absolute".into());
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "Missing Kimi Code executable")?;
    let metadata = file.metadata().map_err(|_| "Cannot inspect Kimi Code executable")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err("Invalid Kimi Code executable".into());
    }
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let len = file.read(&mut buffer).map_err(|_| "Cannot read Kimi Code executable")?;
        if len == 0 {
            break;
        }
        digest.update(&buffer[..len]);
    }
    if hex::encode(digest.finalize()) != SHA256 {
        return Err(format!("Kimi Code bound connections require the reviewed native {REVIEWED_VERSION} executable"));
    }
    Ok(())
}
