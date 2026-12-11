use super::*;
use app_lifecycle::native_cli::{Archive, MacosBundle, Official, Recipe, TarBundle};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    os::unix::fs::{OpenOptionsExt, symlink},
    process::Stdio,
};

#[path = "local_native_cli_existing_native.rs"]
mod existing_native;
#[path = "local_native_cli_tar_bundle.rs"]
mod tar_bundle;
pub(in crate::local) use existing_native::owns_hermes;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::local) struct Plan {
    pub(super) source: AppInstallationSource,
    previous: Option<AppInstallation>,
    version: Option<String>,
}

fn bin_path(recipe: &Recipe, prefix: &Path) -> PathBuf {
    prefix.join("bin").join(recipe.executable)
}

fn checked_bin(prefix: &Path, create: bool) -> Result<(), String> {
    let bin = prefix.join("bin");
    if absent(&bin) {
        if !create {
            return Ok(());
        }
        fs::create_dir(&bin).map_err(|_| "managed bin unavailable")?;
    }
    if !bin.symlink_metadata().is_ok_and(|metadata| metadata.is_dir()) {
        return Err("managed bin is not a regular directory".into());
    }
    Ok(())
}

pub(super) fn owns_path(recipe: &Recipe, prefix: &Path) -> bool {
    let path = bin_path(recipe, prefix);
    if checked_bin(prefix, false).is_err()
        || !path.canonicalize().is_ok_and(|real| real.starts_with(prefix))
    {
        return false;
    }
    if let Channel::Official(official) = &recipe.channel {
        return (official.validate)(prefix).is_ok() && (official.owns)(prefix, &path);
    }
    if matches!(recipe.channel, Channel::ExistingNative { .. }) {
        return existing_native::owns(recipe.app, prefix, &path);
    }
    if let Channel::TarBundle(bundle) = &recipe.channel {
        return tar_bundle::owned_version(recipe.app, bundle, prefix, &path).is_some();
    }
    if let Channel::Archive(archives) = &recipe.channel {
        return digest(&path)
            .is_ok_and(|hash| archives.iter().any(|release| release.executable_sha256 == hash));
    }
    recipe.channel.archives().is_some_and(|archives| {
        archives.iter().any(|archive| owns_archive(recipe, archive, prefix, &path))
    })
}

fn owns(recipe: &Recipe, prefix: &Path, inst: &AppInstallation) -> bool {
    let path = bin_path(recipe, prefix);
    if inst.app_id != recipe.app
        || Path::new(&inst.path) != path
        || checked_bin(prefix, false).is_err()
        || !path.canonicalize().is_ok_and(|real| {
            real.starts_with(prefix)
                && Some(real.as_path()) == inst.real_path.as_deref().map(Path::new)
        })
    {
        return false;
    }
    if let Channel::Official(official) = &recipe.channel {
        return (official.validate)(prefix).is_ok() && (official.owns)(prefix, &path);
    }
    if matches!(recipe.channel, Channel::ExistingNative { .. }) {
        return existing_native::owns(recipe.app, prefix, &path);
    }
    if let Channel::TarBundle(bundle) = &recipe.channel {
        return inst.version.as_deref().is_some_and(|observed| {
            tar_bundle::owned_version(recipe.app, bundle, prefix, &path) == Some(observed)
        });
    }
    recipe.channel.archives().is_some_and(|archives| {
        archives.iter().any(|archive| {
            inst.version.as_deref().is_some_and(|observed| {
                archive_version(&recipe.channel, observed) == archive.version
            }) && owns_archive(recipe, archive, prefix, &path)
        })
    })
}

const BUNDLE_PREFIX: &str = ".native-cli-bundle-";
const BUNDLE_PAYLOAD: &str = "payload";

fn owns_archive(recipe: &Recipe, archive: &Archive, prefix: &Path, entry: &Path) -> bool {
    if matches!(recipe.channel, Channel::Archive(_)) {
        return digest(entry).is_ok_and(|actual| actual == archive.executable_sha256);
    }
    if !entry.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
        return false;
    }
    let Some(launcher) = entry.canonicalize().ok() else { return false };
    let Some(root) = launcher.parent() else { return false };
    if root.parent() != Some(prefix)
        || !root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(BUNDLE_PREFIX))
        || launcher != root.join(recipe.executable)
    {
        return false;
    }
    match &recipe.channel {
        Channel::MacosBundle(bundle) => {
            launcher
                .symlink_metadata()
                .is_ok_and(|meta| meta.is_file() && meta.len() == bundle.launcher.len() as u64)
                && fs::read(&launcher).is_ok_and(|actual| actual == bundle.launcher)
                && verify_bundle(archive, bundle, &root.join(BUNDLE_PAYLOAD)).is_ok()
        }
        Channel::ArchiveWithNotices { notices, .. } => {
            let directory = root.join("licenses");
            directory.symlink_metadata().is_ok_and(|meta| meta.is_dir())
                && notices.iter().all(|member| {
                    Path::new(member).file_name().is_some_and(|name| {
                        directory
                            .join(name)
                            .symlink_metadata()
                            .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
                    })
                })
                && digest(&launcher).is_ok_and(|actual| actual == archive.executable_sha256)
        }
        _ => false,
    }
}

pub(super) fn status(
    recipe: &Recipe,
    prefix: &Path,
    installations: Vec<AppInstallation>,
) -> (Option<AppInstallation>, bool, bool) {
    let known =
        installations.into_iter().find(|inst| owns(recipe, prefix, inst)).map(|mut inst| {
            inst.source = match &recipe.channel {
                Channel::Official(official) => official.source,
                Channel::ExistingNative { .. } => existing_native::source(recipe.app),
                _ => AppInstallationSource::Native,
            };
            inst
        });
    let empty = checked_bin(prefix, false).is_ok() && absent(&bin_path(recipe, prefix));
    let observed = known
        .as_ref()
        .filter(|inst| inst.runtime_status == AppInstallationRuntimeStatus::Runnable)
        .and_then(|inst| inst.version.as_deref());
    let current = observed.and_then(stable_version);
    let (install, update) = if let Some(archives) = recipe.channel.archives() {
        (
            empty && !archives.is_empty(),
            observed.is_some_and(|version| {
                archives
                    .iter()
                    .any(|archive| archive_is_newer(&recipe.channel, archive.version, version))
            }),
        )
    } else if let Channel::ExistingNative { releases } = &recipe.channel
        && existing_native::validate(recipe.app, prefix).is_ok()
    {
        (
            empty,
            current.is_some_and(|version| {
                releases.is_empty()
                    || releases
                        .iter()
                        .filter_map(|release| stable_version(release))
                        .any(|candidate| candidate > version)
            }),
        )
    } else if let Channel::Official(official) = &recipe.channel
        && (official.validate)(prefix).is_ok()
    {
        (empty, recipe.app != AppId::ShiJu && current.is_some() && official.update.is_some())
    } else {
        (false, false)
    };
    (known, install, update)
}

fn stable_version(raw: &str) -> Option<impl Ord + use<>> {
    NpmReleaseSource { package: "", minimum_major: 0 }.version(raw)
}

// An archive's byte identity pins the build independently of its release version.
fn archive_version<'a>(channel: &Channel, observed: &'a str) -> &'a str {
    if matches!(channel, Channel::TarBundle(_)) {
        observed
    } else {
        observed.split_once('+').map_or(observed, |(release, _)| release)
    }
}

fn archive_is_newer(channel: &Channel, candidate: &str, installed: &str) -> bool {
    if let Channel::TarBundle(bundle) = channel {
        // Cursor and Amp both ship hashes in public versions. Only the
        // reviewed newest-first list defines their upgrade order.
        let position =
            |version| bundle.releases.iter().position(|release| release.version == version);
        return matches!((position(candidate), position(installed)), (Some(a), Some(b)) if a < b);
    }
    matches!(
        (stable_version(candidate), stable_version(archive_version(channel, installed))),
        (Some(candidate), Some(installed)) if candidate > installed
    )
}

pub(super) fn preview(
    recipe: &Recipe,
    request: &AppActionPreviewRequest,
    prefix: &Path,
    installations: Vec<AppInstallation>,
) -> Result<Plan, String> {
    let (known, can_install, can_update) = status(recipe, prefix, installations);
    let (version, id, source) = match (&recipe.channel, &request.target) {
        (
            Channel::ExistingNative { releases },
            AppActionTarget::NativeCliVersion { version, installation_id },
        ) => {
            let selected = stable_version(version)
                .filter(|_| releases.contains(&version.as_str()))
                .ok_or("requested release is not reviewed")?;
            if known
                .as_ref()
                .and_then(|inst| inst.version.as_deref())
                .and_then(stable_version)
                .is_some_and(|previous| previous >= selected)
            {
                return Err("select a newer native CLI version".into());
            }
            (Some(version.clone()), installation_id.as_ref(), existing_native::source(recipe.app))
        }
        (channel, AppActionTarget::NativeCliVersion { version, installation_id }) => {
            let archives = channel.archives().ok_or("incompatible reviewed native CLI target")?;
            if !archives.iter().any(|archive| archive.version == version)
                || (!matches!(channel, Channel::TarBundle(_)) && stable_version(version).is_none())
            {
                return Err("requested release has no reviewed archive".into());
            }
            if known
                .as_ref()
                .and_then(|inst| inst.version.as_deref())
                .is_some_and(|previous| !archive_is_newer(channel, version, previous))
            {
                return Err("select a newer native CLI version".into());
            }
            (Some(version.clone()), installation_id.as_ref(), AppInstallationSource::Native)
        }
        (Channel::ExistingNative { .. }, AppActionTarget::Environment { environment })
            if environment == &local_environment() =>
        {
            (None, None, existing_native::source(recipe.app))
        }
        (Channel::ExistingNative { .. }, AppActionTarget::Installation { installation_id }) => {
            (None, Some(installation_id), existing_native::source(recipe.app))
        }
        (Channel::Official(official), AppActionTarget::Environment { environment })
            if environment == &local_environment() =>
        {
            (None, None, official.source)
        }
        (Channel::Official(official), AppActionTarget::Installation { installation_id }) => {
            (None, Some(installation_id), official.source)
        }
        _ => return Err("incompatible reviewed native CLI target".into()),
    };
    let previous = match (request.action, id) {
        (AppLifecycleAction::Install, None) if can_install => None,
        (AppLifecycleAction::Update, Some(id)) if can_update => Some(
            known
                .filter(|inst| &inst.id == id)
                .ok_or("managed native CLI installation not found")?,
        ),
        _ => return Err("reviewed native CLI action unavailable".into()),
    };
    Ok(Plan { source, previous, version })
}

pub(super) fn run(
    plan: &Plan,
    request: &AppActionPreviewRequest,
    write: &WriteEnvironment,
) -> Result<(), String> {
    let recipe = HostPlatform::current()
        .and_then(|platform| native_cli::registered(request.app_id, platform))
        .ok_or("reviewed native CLI recipe unavailable")?;
    checked_bin(&write.prefix, true)?;
    match &recipe.channel {
        Channel::Archive(archives)
        | Channel::ArchiveWithNotices { releases: archives, .. }
        | Channel::MacosBundle(MacosBundle { releases: archives, .. })
        | Channel::TarBundle(TarBundle { releases: archives, .. }) => {
            let archive = archives
                .iter()
                .find(|release| Some(release.version) == plan.version.as_deref())
                .ok_or("requested release has no reviewed archive")?;
            let timeout =
                if matches!(recipe.channel, Channel::MacosBundle(_) | Channel::TarBundle(_)) {
                    300
                } else {
                    120
                };
            install_archive(recipe, archive, plan, write, |archive, path| {
                download(archive, path, Duration::from_secs(timeout))
            })
        }
        Channel::Official(official) => run_official(recipe, official, plan, write),
        Channel::ExistingNative { .. } => existing_native::run(recipe, plan, write),
        Channel::Npm { .. } => Err("npm requires a fixed version plan".into()),
        Channel::HostRelease => Err(super::employee::OFFICIAL_UPDATER_REQUIRED.into()),
    }
}

fn observed_version(path: &Path, write: &WriteEnvironment) -> Result<String, String> {
    // A freshly written Intel executable may have to be translated before it starts.
    let timeout = if cfg!(all(target_os = "macos", target_arch = "x86_64")) { 20 } else { 5 };
    let paths =
        std::env::join_paths(tool_paths(&write.prefix, write)).map_err(|_| "invalid probe PATH")?;
    observed_version_with_timeout(path, write, Duration::from_secs(timeout), &paths)
}

fn observed_version_with_timeout(
    path: &Path,
    write: &WriteEnvironment,
    timeout: Duration,
    paths: &std::ffi::OsStr,
) -> Result<String, String> {
    let probe = version::probe_host_version(path, timeout, &write.prefix, paths)
        .map_err(|error| format!("managed native CLI version probe failed ({:?})", error.kind()))?;
    probe.version.ok_or_else(|| {
        format!("managed native CLI version unavailable ({:?})", probe.runtime_status)
    })
}

fn run_official(
    recipe: &Recipe,
    official: &Official,
    plan: &Plan,
    write: &WriteEnvironment,
) -> Result<(), String> {
    let entry = bin_path(recipe, &write.prefix);
    let spec = if plan.previous.is_some() {
        let update = official
            .update
            .filter(|_| recipe.app != AppId::ShiJu)
            .ok_or("official update requires an external confirmation")?;
        update(&write.prefix, &entry)?
    } else {
        (official.install)(&write.prefix)?
    };
    let home = (official.prepare_home)(&write.prefix)?;
    if !home.starts_with(&write.prefix) || !home.canonicalize().is_ok_and(|real| real == home) {
        return Err("invalid official installer home directory".into());
    }
    let program = spec
        .program
        .to_str()
        .filter(|_| spec.program.is_absolute())
        .ok_or("absolute managed program required")?;
    let mut command = process::command(program, &spec.args, &[], None)?;
    let _config = process::WriteProcessEnvironment::new(
        home.clone(),
        write.prefix.clone(),
        write.npm.parent().ok_or("npm parent missing")?.into(),
    )
    .apply(&mut command)?;
    command.env("TMPDIR", home).envs(spec.env);
    process::run_command(command)?;
    let observed = observed_version(&entry, write)?;
    if stable_version(&observed).is_none()
        || !entry.canonicalize().is_ok_and(|real| real.starts_with(&write.prefix))
        || plan
            .previous
            .as_ref()
            .and_then(|old| old.version.as_deref())
            .is_some_and(|old| stable_version(old) >= stable_version(&observed))
    {
        return Err("official installer did not produce a newer managed native CLI".into());
    }
    (official.record)(&write.prefix, &entry)?;
    if !(official.owns)(&write.prefix, &entry) {
        return Err("official installation ownership was not verified".into());
    }
    Ok(())
}

const ARCHIVE_LIMIT: u64 = 512 * 1024 * 1024;

pub(super) fn digest(path: &Path) -> Result<[u8; 32], String> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| "reviewed artifact unavailable")?;
    if !file.metadata().is_ok_and(|meta| meta.is_file() && meta.len() <= ARCHIVE_LIMIT) {
        return Err("invalid reviewed artifact file".into());
    }
    let mut hash = Sha256::new();
    let mut file = file.take(ARCHIVE_LIMIT + 1);
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| "reviewed artifact read failed")?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    if file.limit() == 0 {
        return Err("reviewed artifact exceeds size limit".into());
    }
    Ok(hash.finalize().into())
}

fn download(archive: &Archive, path: &Path, timeout: Duration) -> Result<(), String> {
    let url = reqwest::Url::parse(archive.url).map_err(|_| "invalid reviewed release URL")?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err("reviewed releases require an HTTPS artifact URL".into());
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "archive download runtime unavailable")?
        .block_on(async {
            let client = reqwest::Client::builder()
                .https_only(true)
                .timeout(timeout)
                .build()
                .map_err(|_| "archive download transport unavailable")?;
            let mut response = client
                .get(url)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|_| "reviewed release download failed")?;
            let mut file = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path)
                .map_err(|_| "reviewed release staging unavailable")?;
            let mut bytes = 0;
            while let Some(chunk) =
                response.chunk().await.map_err(|_| "reviewed release read failed")?
            {
                check_cancellation()?;
                bytes += chunk.len() as u64;
                if bytes > ARCHIVE_LIMIT {
                    return Err("reviewed release exceeds size limit".into());
                }
                file.write_all(&chunk).map_err(|_| "reviewed release write failed")?;
            }
            Ok(())
        })
}

fn extract_member(path: &Path, member: &str, output: &Path, mode: u32) -> Result<(), String> {
    if member.starts_with('-')
        || member.is_empty()
        || Path::new(member).components().any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("invalid reviewed archive member".into());
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(output)
        .map_err(|_| "reviewed archive member staging unavailable")?;
    // Stream one reviewed member to a gateway-owned file. No archive path is extracted.
    let mut child = std::process::Command::new("/usr/bin/tar")
        .env_clear()
        .arg("-xOf")
        .arg(path)
        .arg("--")
        .arg(member)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "reviewed archive reader unavailable")?;
    let mut stdout = child.stdout.take().expect("piped archive member");
    let copied = std::io::copy(&mut (&mut stdout).take(ARCHIVE_LIMIT + 1), &mut file);
    if !copied.is_ok_and(|bytes| (1..=ARCHIVE_LIMIT).contains(&bytes)) {
        let _ = child.kill();
        let _ = child.wait();
        return Err("reviewed archive member too large or unreadable".into());
    }
    if !child.wait().is_ok_and(|status| status.success()) {
        return Err("reviewed archive member extraction failed".into());
    }
    Ok(())
}

fn extract_executable(archive: &Archive, path: &Path, executable: &Path) -> Result<(), String> {
    if digest(path)? != archive.sha256 {
        return Err("reviewed archive identity could not be verified".into());
    }
    extract_member(path, archive.member, executable, 0o700)?;
    if digest(executable)? != archive.executable_sha256 {
        return Err("reviewed executable digest did not match".into());
    }
    Ok(())
}

fn verify_bundle(archive: &Archive, bundle: &MacosBundle, root: &Path) -> Result<(), String> {
    let app = root.join(bundle.path);
    let executable = root.join(archive.member);
    if !app.canonicalize().is_ok_and(|actual| actual == app)
        || !executable.starts_with(&app)
        || !executable.canonicalize().is_ok_and(|actual| actual == executable)
        || digest(&executable)? != archive.executable_sha256
    {
        return Err("reviewed bundle identity could not be verified".into());
    }
    let mut command = std::process::Command::new("/usr/bin/codesign");
    command
        .env_clear()
        .args(["--verify", "--deep", "--strict", "-R"])
        .arg(format!("={}", bundle.signing_requirement))
        .arg(app);
    process::run_command(command).map_err(|_| "reviewed bundle signature did not match")?;
    Ok(())
}

fn extract_bundle(
    archive: &Archive,
    bundle: &MacosBundle,
    path: &Path,
    launcher: &Path,
    root: &Path,
) -> Result<(), String> {
    if digest(path)? != archive.sha256 {
        return Err("reviewed archive identity could not be verified".into());
    }
    let payload = root.join(BUNDLE_PAYLOAD);
    // A notarized macOS app needs its original file permissions, symlinks and seal.
    let mut command = std::process::Command::new("/usr/bin/ditto");
    command.env_clear().args(["-x", "-k"]).arg(path).arg(&payload);
    process::run_command(command).map_err(|_| "reviewed bundle extraction failed")?;
    verify_bundle(archive, bundle, &payload)?;
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o700)
        .open(launcher)
        .and_then(|mut file| file.write_all(bundle.launcher))
        .map_err(|_| "reviewed bundle launcher staging failed".into())
}

fn install_archive(
    recipe: &Recipe,
    archive: &Archive,
    plan: &Plan,
    write: &WriteEnvironment,
    fetch: impl FnOnce(&Archive, &Path) -> Result<(), String>,
) -> Result<(), String> {
    let bundle =
        if let Channel::MacosBundle(bundle) = &recipe.channel { Some(bundle) } else { None };
    let notices = if let Channel::ArchiveWithNotices { notices, .. } = &recipe.channel {
        Some(*notices)
    } else {
        None
    };
    let persistent =
        bundle.is_some() || notices.is_some() || matches!(recipe.channel, Channel::TarBundle(_));
    let stage = tempfile::Builder::new()
        .prefix(if persistent { BUNDLE_PREFIX } else { ".tmp" })
        .tempdir_in(&write.prefix)
        .map_err(|_| "reviewed release staging unavailable")?;
    let data = stage.path().join("artifact");
    let mut binary = stage.path().join(recipe.executable);
    fetch(archive, &data)?;
    if let Some(bundle) = bundle {
        extract_bundle(archive, bundle, &data, &binary, stage.path())?;
    } else if let Channel::TarBundle(bundle) = &recipe.channel {
        binary = tar_bundle::extract(
            recipe.app,
            archive,
            bundle,
            &data,
            &stage.path().join(BUNDLE_PAYLOAD),
        )?;
    } else {
        extract_executable(archive, &data, &binary)?;
        if let Some(notices) = notices {
            let directory = stage.path().join("licenses");
            fs::create_dir(&directory).map_err(|_| "reviewed license staging unavailable")?;
            for member in notices {
                let name = Path::new(member).file_name().ok_or("invalid reviewed license path")?;
                extract_member(&data, member, &directory.join(name), 0o600)?;
            }
        }
    }
    if persistent {
        fs::remove_file(&data).map_err(|_| "reviewed archive download cleanup failed")?;
    }
    let probe = |path: &Path| {
        if recipe.app == AppId::CorustAgent {
            let paths = read::native_cli_probe_path(recipe.app, &tool_paths(&write.prefix, write))
                .map_err(|_| "invalid probe PATH")?;
            return probe_adapter(recipe, path, &paths)
                .map_err(|_| "Corust initialization failed")?
                .version
                .ok_or_else(|| "Corust release identity unavailable".to_owned());
        }
        let timeout = match recipe.app {
            AppId::Cursor => read::cursor_probe_timeout(),
            AppId::CortexCode | AppId::Amp | AppId::MiMoCode => {
                read::vendor_probe_timeout(recipe.app)
            }
            AppId::Harn if cfg!(all(target_os = "macos", target_arch = "x86_64")) => {
                Some(read::HARN_INTEL_PROBE_TIMEOUT)
            }
            _ => None,
        };
        match timeout {
            Some(timeout) => {
                let paths =
                    read::native_cli_probe_path(recipe.app, &tool_paths(&write.prefix, write))
                        .map_err(|_| "invalid probe PATH")?;
                observed_version_with_timeout(path, write, timeout, &paths)
            }
            None => observed_version(path, write),
        }
    };
    if archive_version(&recipe.channel, &probe(&binary)?) != archive.version {
        return Err("reviewed executable version did not match".into());
    }
    if let Channel::TarBundle(bundle) = &recipe.channel {
        tar_bundle::verify(
            recipe.app,
            archive,
            bundle,
            &stage.path().join(BUNDLE_PAYLOAD),
            &binary,
        )?;
    }
    check_cancellation()?;
    checked_bin(&write.prefix, false)?;
    let entry = bin_path(recipe, &write.prefix);
    let backup = stage.path().join("previous-entry");
    if let Some(previous) = &plan.previous {
        if !owns(recipe, &write.prefix, previous) {
            return Err("managed native CLI changed during download".into());
        }
        if persistent {
            let previous_target =
                fs::read_link(&entry).map_err(|_| "managed bundle entry unavailable")?;
            symlink(previous_target, &backup).map_err(|_| "managed native CLI backup failed")?;
            let next = stage.path().join("next-entry");
            symlink(&binary, &next)
                .and_then(|()| fs::rename(next, &entry))
                .map_err(|_| "reviewed bundle activation failed")?;
        } else {
            fs::hard_link(&entry, &backup).map_err(|_| "managed native CLI backup failed")?;
            fs::rename(&binary, &entry).map_err(|_| "reviewed executable activation failed")?;
        }
    } else if persistent {
        symlink(&binary, &entry).map_err(|_| "reviewed bundle activation failed")?;
    } else {
        fs::hard_link(&binary, &entry).map_err(|_| "reviewed executable activation failed")?;
    }
    if probe(&entry).as_deref().map(|observed| archive_version(&recipe.channel, observed))
        != Ok(archive.version)
    {
        let restored = if plan.previous.is_some() {
            fs::rename(&backup, &entry)
        } else {
            fs::remove_file(&entry)
        };
        if restored.is_err() {
            let _preserved = stage.keep();
            return Err("native CLI rollback failed; backup retained in managed prefix".into());
        }
        return Err("activated executable version did not match".into());
    }
    if persistent {
        // A running executable may still use files in its previous generation.
        let _installed = stage.keep();
        let _ = fs::remove_file(backup);
    }
    Ok(())
}

#[cfg(test)]
pub(in crate::local) fn apply_archive_fixture(
    recipe: &Recipe,
    archive: &Archive,
    path: &Path,
    request: &AppActionPreviewRequest,
    write: &WriteEnvironment,
    installations: Vec<AppInstallation>,
) -> Result<(), String> {
    let plan = preview(recipe, request, &write.prefix, installations)?;
    assert_eq!(plan.version.as_deref(), Some(archive.version));
    install_archive(recipe, archive, &plan, write, |_, target| {
        fs::copy(path, target).map(|_| ()).map_err(|_| "fixture archive unavailable".into())
    })
}

#[cfg(test)]
#[path = "local_native_cli_channels_tests.rs"]
mod tests;
