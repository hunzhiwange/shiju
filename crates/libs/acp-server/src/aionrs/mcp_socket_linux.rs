//! Bind and remove only the socket in the pinned private state directory.
use acp_host_io::isolated_stdio::open_private_stdio_directory;
use std::{
    ffi::OsString,
    fs::File,
    io,
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::{Path, PathBuf},
};
use tokio::net::UnixListener;

pub(super) struct Lease {
    directory: File,
    name: OsString,
    identity: (u64, u64),
}

impl Lease {
    fn path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.directory.as_raw_fd())).join(&self.name)
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let path = self.path();
        if path.symlink_metadata().is_ok_and(|m| (m.dev(), m.ino()) == self.identity) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(super) fn bind(path: &Path) -> io::Result<(UnixListener, Lease)> {
    use std::os::unix::fs::PermissionsExt;
    let parent = path.parent().ok_or_else(|| io::Error::other("Missing broker directory"))?;
    let directory = open_private_stdio_directory(parent)?;
    let name = path.file_name().ok_or_else(|| io::Error::other("Missing broker name"))?.to_owned();
    let short = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(&name);
    let listener = UnixListener::bind(&short)?;
    let metadata = short.symlink_metadata()?;
    let lease = Lease { directory, name, identity: (metadata.dev(), metadata.ino()) };
    std::fs::set_permissions(&short, std::fs::Permissions::from_mode(0o600))?;
    let current = open_private_stdio_directory(parent)?.metadata()?;
    let pinned = lease.directory.metadata()?;
    let actual = path.symlink_metadata()?;
    if (current.dev(), current.ino()) != (pinned.dev(), pinned.ino())
        || (actual.dev(), actual.ino()) != lease.identity
    {
        return Err(io::Error::other("Broker state directory changed during binding"));
    }
    Ok((listener, lease))
}

#[cfg(test)]
#[path = "mcp_socket_linux_tests.rs"]
mod tests;
