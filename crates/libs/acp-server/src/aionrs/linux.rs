//! Request-owned Linux views. No host workspace is mounted into the child.
use super::process::failure;
use crate::server::BackendError;
use acp_host_io::isolated_stdio::{
    PrivateStdioRelay, RESTRICTED_STDIO_WORKSPACE, RestrictedStdioPaths, prepare_restricted_stdio,
};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddrV4},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};
use tokio::process::Command;

pub(super) struct Lease {
    // Stop forwarding before deleting its socket and staged inputs.
    pub relay: Option<PrivateStdioRelay>,
    pub workspace: PathBuf,
    pub skills: PathBuf,
    pub read_files: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<PathBuf>>>,
    pub poisoned: std::sync::Arc<std::sync::atomic::AtomicBool>,
    config: PathBuf,
    _root: tempfile::TempDir,
}

impl Lease {
    #[cfg(test)]
    pub fn snapshot(workspace: &Path) -> Result<Self, BackendError> {
        Self::snapshot_in(workspace, None)
    }

    fn snapshot_in(workspace: &Path, parent: Option<&Path>) -> Result<Self, BackendError> {
        let root = match parent {
            Some(parent) => tempfile::tempdir_in(parent),
            None => tempfile::tempdir(),
        }
        .map_err(failure)?;
        let base = root.path().canonicalize().map_err(failure)?;
        let work = base.join("workspace");
        let skills = base.join("skills");
        let config = base.join("config");
        for path in [&work, &skills, &config] {
            fs::create_dir(path).map_err(failure)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(failure)?;
        }
        copy_tree(workspace, &work)?;
        Ok(Self {
            relay: None,
            workspace: work,
            skills,
            config,
            _root: root,
            read_files: std::sync::Arc::default(),
            poisoned: std::sync::Arc::default(),
        })
    }

    pub fn engine(
        engine: &Path,
        workspace: &Path,
        state: &Path,
        skill_root: Option<&Path>,
        endpoint: &str,
        token: &str,
        model: &str,
    ) -> Result<(Command, Self), BackendError> {
        let address = relay_address(endpoint)?;
        if token.len() != 64
            || !token.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            || model.trim().is_empty()
            || model.len() > 256
            || model.chars().any(char::is_control)
        {
            return Err(failure("invalid model binding"));
        }
        let mut lease = Self::snapshot_in(workspace, state.parent())?;
        let mut skill_budget = 64 * 1024 * 1024u64;
        let mut skill_entries = 4096usize;
        if let Some(root) = skill_root {
            let selected = root.join(".aionrs/skills");
            if selected.exists() {
                let destination = lease.skills.join(".aionrs/skills");
                fs::create_dir_all(&destination).map_err(failure)?;
                for entry in fs::read_dir(selected).map_err(failure)? {
                    let entry = entry.map_err(failure)?;
                    let target = fs::read_link(entry.path()).map_err(failure)?;
                    if !target.is_absolute()
                        || target == workspace
                        || !target.starts_with(workspace)
                        || entry.path().canonicalize().map_err(failure)? != target
                    {
                        return Err(failure("invalid skill projection"));
                    }
                    let output = destination.join(entry.file_name());
                    fs::create_dir(&output).map_err(failure)?;
                    let source = open_source_directory(&target)?;
                    copy_directory(source, &output, &mut skill_budget, &mut skill_entries, 0)?;
                }
            }
        }
        let mut config = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(lease.config.join("aionrs-env.json"))
            .map_err(failure)?;
        serde_json::to_writer(
            &mut config,
            &serde_json::json!({
                "schema":1, "api_key":token, "model":model,
            }),
        )
        .map_err(failure)?;
        config.flush().map_err(failure)?;
        lease.relay = Some(PrivateStdioRelay::start(address).map_err(failure)?);
        let mut paths = RestrictedStdioPaths::new(&lease.workspace);
        paths.threads_only = true;
        paths.state = Some(state);
        paths.skills = Some(&lease.skills);
        paths.config = Some(&lease.config);
        paths.model_socket = Some(lease.relay.as_ref().unwrap().socket_path());
        let libraries =
            engine.parent().ok_or_else(|| failure("missing runtime directory"))?.join("libraries");
        if libraries.is_dir() {
            paths.libraries = Some(&libraries);
        }
        let command = prepare_restricted_stdio(
            engine,
            &[
                "--json-stream".into(),
                "--no-color".into(),
                "--project-dir".into(),
                "/tmp/home".into(),
            ],
            paths,
        )
        .map_err(failure)?;
        Ok((command, lease))
    }

    pub async fn worker(
        program: &Path,
        args: &[String],
        workspace: &Path,
        state: &Path,
        codegraph: bool,
    ) -> Result<(Command, Self), BackendError> {
        let lease = Self::snapshot_in(workspace, state.parent())?;
        let reviewed_graph;
        let program = if codegraph {
            reviewed_graph = reviewed_graph_entry(program)?;
            &reviewed_graph
        } else {
            program
        };
        let libraries =
            program.parent().ok_or_else(|| failure("missing worker runtime"))?.join("libraries");
        if codegraph {
            fs::write(lease.config.join("rustcodegraph.json"), b"{}").map_err(failure)?;
            fs::set_permissions(
                lease.config.join("rustcodegraph.json"),
                fs::Permissions::from_mode(0o600),
            )
            .map_err(failure)?;
            let mut paths = RestrictedStdioPaths::new(&lease.workspace);
            paths.threads_only = true;
            paths.state = Some(state);
            paths.config = Some(&lease.config);
            if libraries.is_dir() {
                paths.libraries = Some(&libraries);
            }
            paths.private_proc = true;
            paths.workspace_write = acp_host_io::isolated_stdio::RestrictedWorkspaceWrite::Root;
            let mut index = acp_host_io::isolated_stdio::spawn_restricted_stdio(
                program,
                &[
                    "--shiju-managed".into(),
                    "init".into(),
                    "--index".into(),
                    RESTRICTED_STDIO_WORKSPACE.into(),
                ],
                paths,
            )
            .map_err(failure)?;
            let mut output = index.take_stdout().ok_or_else(|| failure("missing index output"))?;
            let mut error =
                index.take_stderr().ok_or_else(|| failure("missing index diagnostics"))?;
            let result = tokio::time::timeout(std::time::Duration::from_secs(120), async {
                let mut output_sink = tokio::io::sink();
                let mut error_sink = tokio::io::sink();
                let (status, _, _) = tokio::join!(
                    index.wait(),
                    tokio::io::copy(&mut output, &mut output_sink),
                    tokio::io::copy(&mut error, &mut error_sink)
                );
                status
            })
            .await;
            if !matches!(result, Ok(Ok(status)) if status.success()) {
                let _ = index.cancel().await;
                return Err(failure("isolated index creation failed"));
            }
            if !lease.workspace.join(".rustcodegraph/rustcodegraph.db").is_file() {
                return Err(failure("isolated index missing"));
            }
        }
        let mut args: Vec<OsString> = args
            .iter()
            .map(|value| {
                if Path::new(value) == workspace {
                    RESTRICTED_STDIO_WORKSPACE.into()
                } else {
                    value.as_str().into()
                }
            })
            .collect();
        if codegraph {
            args.insert(0, "--shiju-managed".into());
        }
        let mut paths = RestrictedStdioPaths::new(&lease.workspace);
        paths.threads_only = true;
        paths.state = Some(state);
        if libraries.is_dir() {
            paths.libraries = Some(&libraries);
        }
        if codegraph {
            paths.private_proc = true;
            paths.config = Some(&lease.config);
            paths.workspace_write =
                acp_host_io::isolated_stdio::RestrictedWorkspaceWrite::Subdirectory(Path::new(
                    ".rustcodegraph",
                ));
        }
        let command = prepare_restricted_stdio(program, &args, paths).map_err(failure)?;
        Ok((command, lease))
    }

    pub fn workspace_tool(&self, name: &str, args: &serde_json::Value) -> bool {
        // Writes use the current ACP Host FS; the engine view remains read-only.
        if matches!(name, "Write" | "Edit") {
            return args
                .get("file_path")
                .and_then(serde_json::Value::as_str)
                .and_then(super::host_fs::relative_path)
                .is_some();
        }
        if !matches!(name, "Read" | "Glob") {
            return false;
        }
        let mut args = args.clone();
        let field = if name == "Read" { "file_path" } else { "path" };
        if let Some(value) = args.get(field).and_then(serde_json::Value::as_str) {
            let Some(path) =
                map_path(Path::new(value), Path::new(RESTRICTED_STDIO_WORKSPACE), &self.workspace)
            else {
                return false;
            };
            args[field] = serde_json::json!(path);
        }
        super::backend::workspace_tool(&self.workspace, name, &args)
    }

    pub async fn stop_relay(&mut self) {
        if let Some(relay) = self.relay.take() {
            relay.shutdown().await;
        }
    }
}

fn reviewed_graph_entry(requested: &Path) -> Result<PathBuf, BackendError> {
    use sha2::{Digest, Sha256};
    let graph = std::env::current_exe().map_err(failure)?.with_file_name("rustcodegraph");
    let digest = |path: &Path| -> Result<Vec<u8>, BackendError> {
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .map_err(failure)?;
        let metadata = file.metadata().map_err(failure)?;
        if !metadata.is_file() || metadata.nlink() != 1 || metadata.mode() & 0o111 == 0 {
            return Err(failure("invalid reviewed graph entry"));
        }
        let mut hash = Sha256::new();
        let mut buffer = [0; 65536];
        loop {
            let count = file.read(&mut buffer).map_err(failure)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        Ok(hash.finalize().to_vec())
    };
    if digest(requested)? != digest(&graph)? {
        return Err(failure("unreviewed graph revision"));
    }
    Ok(graph)
}

pub(super) fn map_path(path: &Path, virtual_root: &Path, staged: &Path) -> Option<PathBuf> {
    let relative = if path.is_absolute() { path.strip_prefix(virtual_root).ok()? } else { path };
    if relative.components().any(|part| {
        matches!(part, Component::ParentDir | Component::RootDir | Component::Prefix(_))
    }) {
        return None;
    }
    Some(staged.join(relative))
}

fn relay_address(endpoint: &str) -> Result<SocketAddrV4, BackendError> {
    let port = endpoint
        .strip_prefix("http://127.0.0.1:")
        .and_then(|value| value.strip_suffix("/v1"))
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| *port != 0)
        .ok_or_else(|| failure("invalid relay origin"))?;
    Ok(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
}

pub(super) fn copy_tree(source: &Path, destination: &Path) -> Result<(), BackendError> {
    let source = open_source_directory(source)?;
    let mut budget = 64 * 1024 * 1024u64;
    let mut count = 4096usize;
    copy_directory(source, destination, &mut budget, &mut count, 0)
}

pub(super) fn open_source_directory(path: &Path) -> Result<File, BackendError> {
    use std::os::fd::AsRawFd;
    if !path.is_absolute() {
        return Err(failure("non-absolute snapshot root"));
    }
    let mut directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open("/")
        .map_err(failure)?;
    // Walk through pinned directory descriptors so a replaced ancestor cannot
    // redirect the read to a symlink target outside the approved workspace.
    for component in path.components().skip(1) {
        let Component::Normal(name) = component else {
            return Err(failure("invalid snapshot root"));
        };
        let child = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(name);
        directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(child)
            .map_err(failure)?;
    }
    Ok(directory)
}

fn copy_directory(
    source: File,
    destination: &Path,
    budget: &mut u64,
    count: &mut usize,
    depth: usize,
) -> Result<(), BackendError> {
    if depth > 64 {
        return Err(failure("snapshot depth limit"));
    }
    use std::os::fd::AsRawFd;
    let source_path = PathBuf::from(format!("/proc/self/fd/{}", source.as_raw_fd()));
    for entry in fs::read_dir(&source_path).map_err(failure)? {
        let entry = entry.map_err(failure)?;
        let name = entry.file_name();
        if matches!(
            name.to_str(),
            Some(".git" | ".env" | ".aionrs.toml" | ".rustcodegraph" | ".ssh" | ".aws" | ".gnupg")
        ) || name.to_str().is_some_and(|name| name.starts_with(".env."))
        {
            continue;
        }
        *count = count.checked_sub(1).ok_or_else(|| failure("snapshot entry limit"))?;
        let mut input = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(source_path.join(&name))
            .map_err(failure)?;
        let metadata = input.metadata().map_err(failure)?;
        let target = destination.join(name);
        if metadata.is_dir() {
            fs::create_dir(&target).map_err(failure)?;
            fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).map_err(failure)?;
            copy_directory(input, &target, budget, count, depth + 1)?;
        } else if metadata.is_file() && metadata.nlink() == 1 {
            // Bound reads even when an owner grows the source during copying.
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(target)
                .map_err(failure)?;
            let copied =
                std::io::copy(&mut (&mut input).take(*budget + 1), &mut output).map_err(failure)?;
            *budget = budget.checked_sub(copied).ok_or_else(|| failure("snapshot byte limit"))?;
        } else {
            return Err(failure("unsupported snapshot entry"));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
