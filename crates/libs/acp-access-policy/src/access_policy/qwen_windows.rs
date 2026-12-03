//! Full fixed Windows runtime identity; Node alone never proves Qwen controls.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

const FINGERPRINT: &str = if cfg!(target_arch = "aarch64") {
    "64e27560e97f3193b2bd6dc2c1e0c72f98153e18349b037cdab39a1d9123c08b"
} else {
    "40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2"
};
const FILE_COUNT: usize = if cfg!(target_arch = "aarch64") { 1403 } else { 1418 };
const NODE_ENTRY: &str = if cfg!(target_arch = "aarch64") {
    "node-v22.23.4-win-arm64/node.exe"
} else {
    "qwen-code/node/node.exe"
};

// Native-account mode uses the supplier route without the managed suffix.
// Both tree hashes pin every runtime byte, including Node and native helpers.
const NATIVE_FINGERPRINT: &str = if cfg!(target_arch = "aarch64") {
    "c19ddfa7fadbca13862a2cec76973d696d31e12383aff1850b1b7e1161c706d8"
} else {
    "80b89bc22d6fc9b2c0126d003f5ab67dd0f1729eb4d7d6ce89186279e7c64df6"
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LaunchSource {
    CliLocal,
    SessionModel,
}

fn launch_source(args: &[String]) -> Option<LaunchSource> {
    if args.len() < 3 || args[1..3] != ["--acp", "--experimental-skills"] {
        return None;
    }
    if args.len() == 3 {
        return Some(LaunchSource::CliLocal);
    }
    if args.len() != 10
        || args[3..7] != ["--shiju-model-source", "--auth-type", "openai", "--model"]
        || args[8] != "--openai-base-url"
        || args[7].strip_prefix("shiju-").is_none_or(|alias| {
            alias.len() != 32 || !alias.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
        || !loopback_url(&args[9])
    {
        return None;
    }
    Some(LaunchSource::SessionModel)
}

pub(super) fn verified_entry(command: &str, args: &[String]) -> bool {
    verified_bootstrap(command, args).is_some()
}

pub(super) fn verified_bootstrap(command: &str, args: &[String]) -> Option<PathBuf> {
    let source = launch_source(args)?;
    let root = runtime_root(command, &args[0])?;
    let fingerprint = fingerprint(&root)?;
    if !accepts_fingerprint(source, &fingerprint) {
        return None;
    }
    Some(root.join("qwen-code/lib/cli-entry.js"))
}

fn accepts_fingerprint(source: LaunchSource, actual: &str) -> bool {
    actual == FINGERPRINT || (source == LaunchSource::CliLocal && actual == NATIVE_FINGERPRINT)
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
    let script = Path::new(script);
    if !script.is_absolute() || script.components().any(|part| part == Component::ParentDir) {
        return None;
    }
    let root = script.parent()?.parent()?.parent()?;
    if command != root.join(NODE_ENTRY) || script != root.join("qwen-code/lib/cli-entry.js") {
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
    if files.len() != FILE_COUNT {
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
