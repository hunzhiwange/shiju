//! Full fixed Windows runtime identity; Node alone never proves Qwen controls.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

const FINGERPRINT: &str = "40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2";

pub(super) fn verified_entry(command: &str, args: &[String]) -> bool {
    // Local-account launches remain disabled. The suffix is emitted by the
    // request-owned driver, and its values must match the managed CLI contract.
    if args.len() != 10
        || args[1..3] != ["--acp", "--experimental-skills"]
        || args[3..7] != ["--shiju-model-source", "--auth-type", "openai", "--model"]
        || args[8] != "--openai-base-url"
        || args[7].strip_prefix("shiju-").is_none_or(|alias| {
            alias.len() != 32 || !alias.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
        || !loopback_url(&args[9])
    {
        return false;
    }
    runtime_root(command, &args[0]).and_then(|root| fingerprint(&root)).as_deref()
        == Some(FINGERPRINT)
}

fn loopback_url(url: &str) -> bool {
    let Some(port) = url.strip_prefix("http://127.0.0.1:").and_then(|s| s.strip_suffix("/v1"))
    else {
        return false;
    };
    !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port != 0)
}

fn runtime_root(command: &str, script: &str) -> Option<PathBuf> {
    let command = Path::new(command);
    if !command.is_absolute() || command.components().any(|part| part == Component::ParentDir) {
        return None;
    }
    let root = command.parent()?.parent()?.parent()?;
    if command != root.join("qwen-code/node/node.exe")
        || Path::new(script) != root.join("qwen-code/lib/cli-entry.js")
    {
        return None;
    }
    Some(root.to_path_buf())
}

fn fingerprint(root: &Path) -> Option<String> {
    let mut directories = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(directory) = directories.pop() {
        let metadata = directory.symlink_metadata().ok()?;
        if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
            return None;
        }
        let entries = fs::read_dir(directory).ok()?.collect::<Result<Vec<_>, _>>().ok()?;
        if entries.is_empty() {
            return None;
        }
        for entry in entries {
            let path = entry.path();
            let metadata = path.symlink_metadata().ok()?;
            if metadata.file_attributes() & 0x400 != 0 {
                return None;
            }
            if metadata.is_dir() {
                directories.push(path);
            } else if metadata.is_file() {
                let name = path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
                files.push((name, path));
            } else {
                return None;
            }
        }
    }
    if files.len() != 1418 {
        return None;
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    for (name, path) in files {
        let mut file_digest = Sha256::new();
        let mut file = fs::File::open(path).ok()?;
        loop {
            let count = file.read(&mut buffer).ok()?;
            if count == 0 {
                break;
            }
            file_digest.update(&buffer[..count]);
        }
        digest.update(name.as_bytes());
        digest.update([0]);
        digest.update(file_digest.finalize());
    }
    Some(hex::encode(digest.finalize()))
}

#[cfg(test)]
#[path = "qwen_windows_tests.rs"]
mod tests;
