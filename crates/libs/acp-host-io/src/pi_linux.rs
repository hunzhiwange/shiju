//! Explicit model-only Pi candidate. Public discovery/support remains gated.
//! Supplier ACP and Pi RPC run in one offline sandbox, connected by a Worker.
use crate::isolated_stdio::{
    IsolatedStdio, PrivateStdioRelay, RestrictedStdioPaths, spawn_restricted_stdio,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::SocketAddrV4,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

/// Owns the child, private relay and a fresh copy of every runtime/config input.
/// This is an implementation/probe entry, not a production capability grant.
pub struct PiLinuxCandidate {
    process: IsolatedStdio,
    relay: Option<PrivateStdioRelay>,
    _directory: tempfile::TempDir,
}

impl PiLinuxCandidate {
    pub fn process(&mut self) -> &mut IsolatedStdio {
        &mut self.process
    }

    pub async fn cancel(&mut self) -> io::Result<()> {
        let result = self.process.cancel().await;
        if let Some(relay) = self.relay.take() {
            relay.shutdown().await;
        }
        result
    }
}

/// The host must supply only its request-scoped relay bearer, never provider credentials.
/// No host workspace, skills, MCP servers or external tools are exposed.
pub fn spawn_candidate(
    runtime: &Path,
    upstream: SocketAddrV4,
    model: &str,
    relay_token: &str,
    context_limit: u64,
    output_limit: u64,
) -> io::Result<PiLinuxCandidate> {
    validate_binding(model, relay_token, context_limit, output_limit)?;
    let directory = tempfile::Builder::new().prefix("shiju-pi-linux-").tempdir()?;
    fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))?;
    let root = directory.path().canonicalize()?;
    let pin: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../patches/acp-model-source/pi/linux-runtime.json"
    ))
    .map_err(invalid)?;
    let arch = if cfg!(target_arch = "x86_64") { "x64" } else { "arm64" };
    let digest = pin["targets"][arch]["managed_files_sha256"]
        .as_str()
        .ok_or_else(|| invalid("Missing pinned Pi runtime contract"))?;
    stage_runtime(runtime, &root, digest)?;
    let workspace = root.join("workspace");
    let state = root.join("state");
    let config = root.join("config");
    for path in [&workspace, &state, &config] {
        fs::create_dir(path)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(config.join("model.json"))?;
    serde_json::to_writer(
        &mut file,
        &serde_json::json!({"schema": 1, "model": model, "token": relay_token,
            "context": context_limit, "output": output_limit}),
    )
    .map_err(invalid)?;
    file.flush()?;
    let relay = PrivateStdioRelay::start(upstream)?;
    let package = root.join("package");
    let libraries = root.join("libraries");
    let loader =
        if cfg!(target_arch = "x86_64") { "ld-linux-x86-64.so.2" } else { "ld-linux-aarch64.so.1" };
    let process = spawn_restricted_stdio(
        &libraries.join(loader),
        &[
            "--inhibit-cache".into(),
            "--library-path".into(),
            "/app/libraries".into(),
            "/app/package/node".into(),
            "/app/package/linux-launch.mjs".into(),
        ],
        RestrictedStdioPaths {
            state: Some(&state),
            config: Some(&config),
            package: Some(&package),
            libraries: Some(&libraries),
            model_socket: Some(relay.socket_path()),
            threads_only: true,
            private_proc: true,
            ..RestrictedStdioPaths::new(&workspace)
        },
    )?;
    Ok(PiLinuxCandidate { process, relay: Some(relay), _directory: directory })
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

fn validate_binding(model: &str, token: &str, context: u64, output: u64) -> io::Result<()> {
    if model.trim().is_empty()
        || model.len() > 256
        || model.chars().any(char::is_control)
        || token.len() != 64
        || !token.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        || context == 0
        || context > 9_007_199_254_740_991
        || output == 0
        || output > context
    {
        return Err(invalid("Invalid Pi private model binding"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeManifest {
    schema: u32,
    target: String,
    managed_files: BTreeMap<PathBuf, RuntimeFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeFile {
    sha256: String,
    executable: bool,
}

fn regular(path: &Path) -> io::Result<File> {
    // Walk canonical ancestors; no redirects, special files or shared hardlinks.
    if !path.is_absolute() || path.canonicalize()? != path {
        return Err(invalid("Redirected Pi runtime input"));
    }
    for ancestor in path.parent().into_iter().flat_map(Path::ancestors) {
        let meta = ancestor.symlink_metadata()?;
        let uid = unsafe { libc::geteuid() };
        if !meta.is_dir()
            || (meta.uid() != 0 && meta.uid() != uid)
            || (meta.mode() & 0o022 != 0 && meta.mode() & 0o1000 == 0)
        {
            return Err(invalid("Insecure Pi runtime ancestry"));
        }
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || (meta.uid() != 0 && meta.uid() != unsafe { libc::geteuid() })
        || meta.mode() & 0o7022 != 0
    {
        return Err(invalid("Unsafe Pi runtime file"));
    }
    Ok(file)
}

fn stage_runtime(source: &Path, destination: &Path, expected: &str) -> io::Result<()> {
    let mut bytes = Vec::new();
    regular(&source.join("managed-files.json"))?
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 16 * 1024 * 1024 || format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err(invalid("Pi file manifest differs from compiled contract"));
    }
    let manifest: RuntimeManifest = serde_json::from_slice(&bytes).map_err(invalid)?;
    if manifest.schema != 1
        || manifest.target != format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
        || manifest.managed_files.is_empty()
        || !manifest.managed_files.contains_key(Path::new("package/node"))
    {
        return Err(invalid("Invalid Pi runtime target or contract"));
    }
    for (relative, entry) in &manifest.managed_files {
        if relative.components().any(|part| !matches!(part, Component::Normal(_)))
            || !matches!(
                relative.iter().next().and_then(|s| s.to_str()),
                Some("package" | "libraries")
            )
        {
            return Err(invalid("Invalid Pi runtime relative path"));
        }
        let mut input = regular(&source.join(relative))?;
        let executable = input.metadata()?.mode() & 0o111 != 0;
        if executable != entry.executable {
            return Err(invalid("Pi runtime executable bit differs from contract"));
        }
        let output = destination.join(relative);
        fs::create_dir_all(output.parent().ok_or_else(|| invalid("Invalid Pi output"))?)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if entry.executable { 0o700 } else { 0o600 })
            .open(output)?;
        let mut hasher = Sha256::new();
        let mut copied = 0u64;
        let mut buffer = [0; 65536];
        loop {
            let length = input.read(&mut buffer)?;
            if length == 0 {
                break;
            }
            copied += length as u64;
            if copied > 128 * 1024 * 1024 {
                return Err(invalid("Pi runtime file exceeds limit"));
            }
            hasher.update(&buffer[..length]);
            output.write_all(&buffer[..length])?;
        }
        if format!("{:x}", hasher.finalize()) != entry.sha256 {
            return Err(invalid("Pi runtime payload checksum mismatch"));
        }
    }
    // Only the measured copy is mounted. Unexpected source files are never
    // imported, and changes to the source after copying cannot affect the child.
    Ok(())
}

#[cfg(test)]
#[path = "pi_linux_tests.rs"]
mod tests;
