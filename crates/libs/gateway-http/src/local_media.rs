//! Same-user credentials for media requests to a native loopback gateway.

use std::{
    fs,
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::{Path, PathBuf},
};

use gateway_endpoint::GatewayEndpoint;
use reqwest::header::HeaderValue;
use vw_api_transport::TenantScope;

pub const HEADER: &str = "x-shiju-local-media";

const SECRET_BYTES: usize = 32;
const ENCODED_BYTES: usize = SECRET_BYTES * 2;

fn config_dir() -> io::Result<PathBuf> {
    let home = std::env::var_os("VIBEWINDOW_TEST_ROOT")
        .or_else(|| std::env::var_os("VIBEWINDOW_TEST_HOME"))
        .map(PathBuf::from)
        .or_else(|| directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf()))
        .filter(|path| path.is_absolute());
    home.map(config_runtime_paths::home_config_dir)
        .ok_or_else(|| io::Error::other("local media home directory unavailable"))
}

fn credential_path(config: &Path, address: SocketAddr) -> PathBuf {
    let ip = address.ip().to_string().replace(':', "_");
    config.join("local-media").join(format!("{ip}-{}.credential", address.port()))
}

/// Publish a fresh credential after binding the listener, before it starts serving requests.
pub fn issue(address: SocketAddr) -> io::Result<String> {
    let config = config_dir()?;
    fs::create_dir_all(&config)?;
    let path = credential_path(&config, address);
    let directory = path.parent().expect("local media directory");
    let _directory = private_directory(directory, true)?;

    let mut secret = [0; SECRET_BYTES];
    getrandom::fill(&mut secret).map_err(io::Error::other)?;
    let secret = hex::encode(secret);
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    verify_file(temporary.as_file())?;
    temporary.write_all(secret.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(&path).map_err(|error| error.error)?;
    Ok(secret)
}

/// Use only with a native client that disables proxies and redirects for loopback requests.
pub fn request(endpoint: &GatewayEndpoint) -> Option<(SocketAddr, HeaderValue)> {
    if !endpoint.is_loopback()
        || endpoint.tenant_scope() != &TenantScope::default()
        || endpoint.user_id().as_ref() != vw_api_transport::DEFAULT_USER_ID
        || endpoint
            .auth
            .as_ref()
            .and_then(|auth| auth.skey.as_deref())
            .is_some_and(|skey| !skey.trim().is_empty())
    {
        return None;
    }
    let config = config_dir().ok()?;
    let host = endpoint.normalized_host();
    let names = [IpAddr::from(Ipv4Addr::LOCALHOST), IpAddr::from(Ipv6Addr::LOCALHOST)];
    let numeric = host.trim_matches(['[', ']']).parse::<IpAddr>().ok();
    // Send the credential to the exact address that issued it, even for localhost.
    let addresses =
        if host.eq_ignore_ascii_case("localhost") { &names[..] } else { numeric.as_slice() };
    addresses.iter().find_map(|ip| {
        let address = SocketAddr::new(*ip, endpoint.port);
        let path = credential_path(&config, address);
        let _directory = private_directory(path.parent()?, false).ok()?;
        let mut value = HeaderValue::from_str(&read(&path).ok()?).ok()?;
        value.set_sensitive(true);
        Some((address, value))
    })
}

fn read(path: &Path) -> io::Result<String> {
    let file = open_file(path)?;
    verify_file(&file)?;
    let mut value = String::new();
    file.take((ENCODED_BYTES + 1) as u64).read_to_string(&mut value)?;
    if value.len() != ENCODED_BYTES || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid local media credential"));
    }
    Ok(value)
}

#[cfg(unix)]
fn private_directory(path: &Path, create: bool) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};

    let parent = fs::symlink_metadata(path.parent().expect("local media configuration directory"))?;
    // SAFETY: geteuid has no arguments and does not modify memory.
    let uid = unsafe { libc::geteuid() };
    if !parent.is_dir() || parent.uid() != uid || parent.mode() & 0o022 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe local media configuration directory",
        ));
    }
    if create {
        match fs::DirBuilder::new().mode(0o700).create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    let directory = fs::symlink_metadata(path)?;
    if !directory.is_dir() || directory.uid() != uid || directory.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe local media credential directory",
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn open_file(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;

    fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)
}

#[cfg(unix)]
fn verify_file(file: &fs::File) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    let metadata = file.metadata()?;
    // SAFETY: geteuid has no arguments and does not modify memory.
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
        || metadata.nlink() != 1
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe local media credential",
        ));
    }
    Ok(())
}

#[cfg(windows)]
use config_runtime_paths::windows_private_dir::{
    DirectoryGuard, verify_credential_file as verify_file,
};

#[cfg(windows)]
fn private_directory(path: &Path, create: bool) -> io::Result<DirectoryGuard> {
    DirectoryGuard::open_private(path, create)
}

#[cfg(windows)]
fn open_file(path: &Path) -> io::Result<fs::File> {
    config_runtime_paths::windows_private_dir::open_credential_file(path, false)
}
