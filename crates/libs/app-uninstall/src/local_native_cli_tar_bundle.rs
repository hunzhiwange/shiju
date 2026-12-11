use super::{AppId, Archive, BUNDLE_PAYLOAD, BUNDLE_PREFIX, TarBundle, check_cancellation, digest};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
};

// Snowflake's reviewed Linux distribution has up to 20,573 members.
fn entry_limit(app: AppId) -> usize {
    if app == AppId::CortexCode { 24_576 } else { 4096 }
}

const PLAYWRIGHT_TARGET: &str = "../playwright-core/cli.js";

// Cortex ships exactly these two npm shims. Never use a tar-supplied target
// as a filesystem path or allow a link to become an extraction parent.
fn approved_link(app: AppId, relative: &Path, target: &[u8]) -> bool {
    app == AppId::CortexCode
        && target == PLAYWRIGHT_TARGET.as_bytes()
        && matches!(
            relative.to_str().and_then(|name| name.split_once('/')).map(|(_, rest)| rest),
            Some(
                "node_modules/@playwright/mcp/node_modules/.bin/playwright-core"
                    | "node_modules/playwright/node_modules/.bin/playwright-core"
            )
        )
}

fn validate_link_destination(link: &Path) -> Result<(), String> {
    let module = link.parent().and_then(Path::parent).ok_or("invalid reviewed npm link")?;
    let script = module.join("playwright-core/cli.js");
    if !script.symlink_metadata().is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
        || !script.canonicalize().is_ok_and(|real| real == script)
    {
        return Err("reviewed npm link does not point to a private file".into());
    }
    Ok(())
}

const MAX_DEPTH: usize = 32;
const MAX_UNPACKED_BYTES: u64 = 1024 * 1024 * 1024;

fn member_path(path: &[u8]) -> Result<PathBuf, String> {
    let path = std::str::from_utf8(path).map_err(|_| "invalid reviewed tar path")?;
    let path = path.strip_suffix('/').unwrap_or(path);
    if path.len() > 4096
        || path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
        || path.split('/').count() > MAX_DEPTH
        || path.split('/').any(|component| matches!(component, "" | "." | ".."))
    {
        return Err("invalid reviewed tar path".into());
    }
    Ok(path.into())
}

fn private_directory(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

fn charge(total: &mut u64, size: u64) -> Result<(), String> {
    *total = total
        .checked_add(size)
        .filter(|total| *total <= MAX_UNPACKED_BYTES)
        .ok_or("reviewed tar bundle exceeds unpacked size limit")?;
    Ok(())
}

pub(super) fn extract(
    app: AppId,
    archive: &Archive,
    bundle: &TarBundle,
    data: &Path,
    payload: &Path,
) -> Result<PathBuf, String> {
    if digest(data)? != archive.sha256 {
        return Err("reviewed archive identity could not be verified".into());
    }
    let member = member_path(archive.member.as_bytes())?;
    let directory = member
        .parent()
        .filter(|parent| parent.components().count() == 1)
        .ok_or("reviewed tar launcher must be in the distribution directory")?;
    fs::DirBuilder::new()
        .mode(0o700)
        .create(payload)
        .map_err(|_| "reviewed tar staging unavailable")?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(data)
        .map_err(|_| "reviewed tar unavailable")?;
    // The additional budget covers tar headers, padding and PAX records.
    let mut tar =
        tar::Archive::new(GzDecoder::new(file).take(MAX_UNPACKED_BYTES + 16 * 1024 * 1024));
    let mut seen = BTreeSet::new();
    let mut links = Vec::new();
    let mut total = 0;
    for item in tar.entries().map_err(|_| "reviewed tar reader unavailable")? {
        check_cancellation()?;
        let mut item = item.map_err(|_| "invalid reviewed tar header")?;
        let path = member_path(&item.path_bytes())?;
        let kind = item.header().entry_type();
        if !path.starts_with(directory)
            || (path == directory && !kind.is_dir())
            || (kind.is_dir() && item.size() != 0)
            || seen.len() >= entry_limit(app)
            || !seen.insert(path.clone())
        {
            return Err("invalid member in reviewed tar bundle".into());
        }
        if kind.is_symlink()
            && item.size() == 0
            && item.link_name_bytes().is_some_and(|target| approved_link(app, &path, &target))
        {
            links.push(payload.join(path));
            continue;
        }
        if !kind.is_dir() && !kind.is_file() {
            return Err("invalid member in reviewed tar bundle".into());
        }
        let target = payload.join(path);
        if kind.is_dir() {
            private_directory(&target).map_err(|_| "reviewed tar directory staging failed")?;
            continue;
        }
        charge(&mut total, item.size())?;
        let mode = item.header().mode().map_err(|_| "invalid reviewed tar permissions")?;
        let mode = if mode & 0o111 != 0 { 0o700 } else { 0o600 };
        private_directory(target.parent().ok_or("invalid reviewed tar parent")?)
            .map_err(|_| "reviewed tar parent staging failed")?;
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(target)
            .map_err(|_| "reviewed tar file staging failed")?;
        let copied = io::copy(&mut item, &mut out).map_err(|_| "reviewed tar data unavailable")?;
        if copied != item.size() {
            return Err("reviewed tar file is truncated".into());
        }
    }
    for link in links {
        validate_link_destination(&link)?;
        symlink(PLAYWRIGHT_TARGET, link).map_err(|_| "reviewed npm link creation failed")?;
    }
    let launcher = payload.join(member);
    verify(app, archive, bundle, payload, &launcher)?;
    Ok(launcher)
}

pub(super) fn owned_version(
    app: AppId,
    bundle: &TarBundle,
    prefix: &Path,
    entry: &Path,
) -> Option<&'static str> {
    if !entry.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
        return None;
    }
    let launcher = entry.canonicalize().ok()?;
    let Component::Normal(generation) = launcher.strip_prefix(prefix).ok()?.components().next()?
    else {
        return None;
    };
    if !generation.to_str().is_some_and(|name| name.starts_with(BUNDLE_PREFIX)) {
        return None;
    }
    let payload = prefix.join(generation).join(BUNDLE_PAYLOAD);
    let member = launcher.strip_prefix(&payload).ok()?;
    if !bundle.releases.iter().any(|release| member == Path::new(release.member)) {
        return None;
    }
    let executable_sha256 = digest(&launcher).ok()?;
    let tree_sha256 = tree_digest(app, &payload).ok()?;
    bundle
        .releases
        .iter()
        .find(|release| {
            member == Path::new(release.member)
                && release.executable_sha256 == executable_sha256
                && bundle.tree_sha256.contains(&(release.version, tree_sha256))
        })
        .map(|release| release.version)
}

pub(super) fn verify(
    app: AppId,
    archive: &Archive,
    bundle: &TarBundle,
    payload: &Path,
    launcher: &Path,
) -> Result<(), String> {
    let expected = bundle.tree_sha256.iter().find(|(version, _)| *version == archive.version);
    if digest(launcher)? != archive.executable_sha256
        || !payload.canonicalize().is_ok_and(|real| real == payload)
        || !launcher.canonicalize().is_ok_and(|real| real == launcher)
        || expected.map(|(_, hash)| *hash) != Some(tree_digest(app, payload)?)
    {
        return Err("reviewed tar bundle identity could not be verified".into());
    }
    Ok(())
}

pub(super) fn tree_digest(app: AppId, payload: &Path) -> Result<[u8; 32], String> {
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut remaining = entry_limit(app);
    hash_directory(app, payload, payload, 0, &mut remaining, &mut total, &mut hash)?;
    Ok(hash.finalize().into())
}

fn hash_directory(
    app: AppId,
    root: &Path,
    directory: &Path,
    depth: usize,
    remaining: &mut usize,
    total: &mut u64,
    hash: &mut Sha256,
) -> Result<(), String> {
    if depth > MAX_DEPTH
        || !directory
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_dir() && meta.permissions().mode() & 0o7777 == 0o700)
    {
        return Err("invalid directory in reviewed tar bundle".into());
    }
    let mut children = fs::read_dir(directory)
        .map_err(|_| "reviewed tar directory unavailable")?
        .take(*remaining + 1)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "reviewed tar directory unreadable")?;
    children.sort_unstable_by_key(|entry| entry.file_name());
    for child in children {
        check_cancellation()?;
        *remaining = remaining.checked_sub(1).ok_or("reviewed tar bundle exceeds entry limit")?;
        let path = child.path();
        let relative = path.strip_prefix(root).map_err(|_| "invalid reviewed tar ownership")?;
        let name = relative.as_os_str().as_encoded_bytes();
        member_path(name)?;
        let meta = child.metadata().map_err(|_| "reviewed tar entry unavailable")?;
        let mode = meta.permissions().mode() & 0o7777;
        // Bind the type and name of every member, including the reviewed link text.
        hash.update(if meta.is_dir() {
            b"d"
        } else if meta.is_symlink() {
            b"l"
        } else {
            b"f"
        });
        hash.update((name.len() as u64).to_be_bytes());
        hash.update(name);
        if meta.is_dir() {
            hash_directory(app, root, &path, depth + 1, remaining, total, hash)?;
        } else if meta.is_symlink() && meta.nlink() == 1 {
            let target = fs::read_link(&path).map_err(|_| "reviewed npm link unreadable")?;
            let bytes = target.as_os_str().as_encoded_bytes();
            if !approved_link(app, relative, bytes) {
                return Err("invalid link in reviewed tar bundle".into());
            }
            validate_link_destination(&path)?;
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        } else if meta.is_file() && meta.nlink() == 1 && matches!(mode, 0o600 | 0o700) {
            charge(total, meta.len())?;
            hash.update([u8::from(mode == 0o700)]);
            hash.update(meta.len().to_be_bytes());
            hash.update(digest(&path)?);
        } else {
            return Err("invalid file or link in reviewed tar bundle".into());
        }
    }
    Ok(())
}
