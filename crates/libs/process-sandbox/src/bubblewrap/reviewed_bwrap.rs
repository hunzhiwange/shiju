//! Discovery for the ACP isolation supervisor. The normal shell sandbox has
//! its own discovery and does not use this minimum version.

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};

const REVIEWED: &str = "/opt/shiju/libexec/bubblewrap-0.13.1/bwrap";
const SYSTEM: &str = "/usr/bin/bwrap";
const MINIMUM: [u16; 3] = [0, 13, 1];
const REQUIRED_OPTIONS: &[&str] = &["--disable-userns", "--bind-fd", "--ro-bind-fd", "--seccomp"];

pub(super) fn discover() -> io::Result<&'static Path> {
    let mut failures = Vec::new();
    for (candidate, pinned) in [(REVIEWED, true), (SYSTEM, false)] {
        let path = Path::new(candidate);
        match verify(path, pinned) {
            Ok(()) => return Ok(path),
            Err(error) => failures.push(format!("{candidate}: {error}")),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "ACP isolation requires Bubblewrap 0.13.1 or newer with user namespace locking and FD mounts. Install the ShiJu reviewed tool at {REVIEWED} or update the gateway host package. {}",
            failures.join("; ")
        ),
    ))
}

fn verify(path: &Path, pinned: bool) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file()
        || metadata.uid() != 0
        || metadata.mode() & 0o6022 != 0
        || metadata.mode() & 0o111 == 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "expected a root-owned executable without setuid, setgid or group/world write",
        ));
    }
    for parent in path.ancestors().skip(1) {
        let metadata = fs::symlink_metadata(parent)?;
        if !metadata.is_dir() || metadata.uid() != 0 || metadata.mode() & 0o022 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Bubblewrap has an untrusted parent directory",
            ));
        }
    }
    let native = CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let caps = unsafe {
        libc::getxattr(native.as_ptr(), c"security.capability".as_ptr(), std::ptr::null_mut(), 0)
    };
    if caps >= 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Bubblewrap must not have file capabilities",
        ));
    }
    let error = io::Error::last_os_error();
    if !matches!(error.raw_os_error(), Some(libc::ENODATA) | Some(libc::ENOTSUP)) {
        return Err(error);
    }

    let version = output(path, "--version")?;
    verify_version(&version, pinned)?;
    if !has_required_options(&output(path, "--help")?) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "required Bubblewrap options are unavailable",
        ));
    }
    Ok(())
}

fn output(path: &Path, argument: &str) -> io::Result<String> {
    let output = Command::new(path)
        .arg(argument)
        .current_dir("/")
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "Bubblewrap {argument} exited with {}",
            output.status
        )));
    }
    String::from_utf8(output.stdout).map_err(io::Error::other)
}

fn verify_version(output: &str, pinned: bool) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "unrecognized Bubblewrap version");
    let version = output.trim().strip_prefix("bubblewrap ").ok_or_else(invalid)?;
    let mut numbers = version.split('.');
    let mut actual = [0; 3];
    for number in &mut actual {
        let part = numbers.next().ok_or_else(invalid)?;
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(invalid());
        }
        *number = part.parse::<u16>().map_err(|_| invalid())?;
    }
    if numbers.next().is_some() {
        return Err(invalid());
    }
    if actual < MINIMUM || (pinned && actual != MINIMUM) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("unsupported Bubblewrap version {version}"),
        ));
    }
    Ok(())
}

fn has_required_options(help: &str) -> bool {
    REQUIRED_OPTIONS.iter().all(|option| {
        help.lines().any(|line| line.split_ascii_whitespace().next() == Some(*option))
    })
}

#[cfg(test)]
#[path = "reviewed_bwrap_tests.rs"]
mod tests;
