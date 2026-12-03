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
    config: PathBuf,
    _root: tempfile::TempDir,
}

impl Lease {
    pub fn snapshot(workspace: &Path) -> Result<Self, BackendError> {
        let root = tempfile::tempdir().map_err(failure)?;
        let base = root.path().canonicalize().map_err(failure)?;
        let work = base.join("workspace");
        let skills = base.join("skills");
        let config = base.join("config");
        for path in [&work, &skills, &config] {
            fs::create_dir(path).map_err(failure)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(failure)?;
        }
        copy_tree(workspace, &work)?;
        Ok(Self { relay: None, workspace: work, skills, config, _root: root })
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
        let mut lease = Self::snapshot(workspace)?;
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

    pub fn worker(
        program: &Path,
        args: &[String],
        workspace: &Path,
        state: &Path,
    ) -> Result<(Command, Self), BackendError> {
        let lease = Self::snapshot(workspace)?;
        let args: Vec<OsString> = args
            .iter()
            .map(|value| {
                if Path::new(value) == workspace {
                    RESTRICTED_STDIO_WORKSPACE.into()
                } else {
                    value.as_str().into()
                }
            })
            .collect();
        let mut paths = RestrictedStdioPaths::new(&lease.workspace);
        paths.threads_only = true;
        paths.state = Some(state);
        let command = prepare_restricted_stdio(program, &args, paths).map_err(failure)?;
        Ok((command, lease))
    }

    pub fn workspace_tool(&self, name: &str, args: &serde_json::Value) -> bool {
        // Snapshot writes have no reviewed host writeback contract yet.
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

fn open_source_directory(path: &Path) -> Result<File, BackendError> {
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
        if matches!(name.to_str(), Some(".git" | ".env" | ".aionrs.toml")) {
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
