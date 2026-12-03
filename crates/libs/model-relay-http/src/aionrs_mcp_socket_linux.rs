//! Resolve long Unix socket names through a verified private directory FD.
use process_sandbox::bubblewrap::open_private_stdio_directory;
use std::{
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, MetadataExt},
    },
    path::{Path, PathBuf},
};
use tokio::net::UnixStream;

pub(super) async fn connect(path: &Path) -> io::Result<UnixStream> {
    let parent = path.parent().ok_or_else(|| io::Error::other("Missing broker directory"))?;
    let directory = open_private_stdio_directory(parent)?;
    let pinned = directory.metadata()?;
    let name = path.file_name().ok_or_else(|| io::Error::other("Missing broker name"))?;
    let short = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(name);
    let before = short.symlink_metadata()?;
    if !before.file_type().is_socket()
        || before.mode() & 0o7777 != 0o600
        || before.uid() != pinned.uid()
        || before.nlink() != 1
    {
        return Err(io::Error::other("Expected an owned private broker socket"));
    }
    // Keep directory alive until connect and identity checks finish.
    let stream = UnixStream::connect(&short).await?;
    let after = short.symlink_metadata()?;
    let current = open_private_stdio_directory(parent)?.metadata()?;
    let actual = path.symlink_metadata()?;
    if (current.dev(), current.ino()) != (pinned.dev(), pinned.ino())
        || (before.dev(), before.ino()) != (after.dev(), after.ino())
        || (before.dev(), before.ino()) != (actual.dev(), actual.ino())
        || !after.file_type().is_socket()
        || after.mode() & 0o7777 != 0o600
        || after.uid() != pinned.uid()
    {
        return Err(io::Error::other("Broker changed during connection"));
    }
    Ok(stream)
}
