use super::*;
use app_lifecycle::native_cli::{Archive, Official, Recipe};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    process::Stdio,
};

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
    match &recipe.channel {
        Channel::Archive(archives) => digest(&path)
            .is_ok_and(|actual| archives.iter().any(|archive| actual == archive.executable_sha256)),
        Channel::Official(official) => {
            (official.validate)(prefix).is_ok() && (official.owns)(prefix, &path)
        }
        Channel::Npm { .. } => false,
    }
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
    match &recipe.channel {
        Channel::Archive(archives) => archives.iter().any(|archive| {
            inst.version.as_deref() == Some(archive.version)
                && digest(&path).is_ok_and(|actual| actual == archive.executable_sha256)
        }),
        Channel::Official(official) => {
            (official.validate)(prefix).is_ok() && (official.owns)(prefix, &path)
        }
        Channel::Npm { .. } => false,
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
                _ => AppInstallationSource::Native,
            };
            inst
        });
    let empty = checked_bin(prefix, false).is_ok() && absent(&bin_path(recipe, prefix));
    let current = known
        .as_ref()
        .filter(|inst| inst.runtime_status == AppInstallationRuntimeStatus::Runnable)
        .and_then(|inst| inst.version.as_deref())
        .and_then(stable_version);
    let (install, update) = match &recipe.channel {
        Channel::Archive(archives) => (
            empty && !archives.is_empty(),
            current.is_some_and(|version| {
                archives
                    .iter()
                    .filter_map(|archive| stable_version(archive.version))
                    .any(|candidate| candidate > version)
            }),
        ),
        Channel::Official(official) if (official.validate)(prefix).is_ok() => {
            (empty, recipe.app != AppId::ShiJu && current.is_some() && official.update.is_some())
        }
        _ => (false, false),
    };
    (known, install, update)
}

fn stable_version(raw: &str) -> Option<impl Ord + use<>> {
    NpmReleaseSource { package: "", minimum_major: 0 }.version(raw)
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
            Channel::Archive(archives),
            AppActionTarget::NativeCliVersion { version, installation_id },
        ) => {
            let selected = stable_version(version)
                .filter(|_| archives.iter().any(|archive| archive.version == version))
                .ok_or("requested release has no reviewed archive")?;
            if let Some(previous) =
                known.as_ref().and_then(|inst| inst.version.as_deref()).and_then(stable_version)
                && previous >= selected
            {
                return Err("select a newer native CLI version".into());
            }
            (Some(version.clone()), installation_id.as_ref(), AppInstallationSource::Native)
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
        Channel::Archive(archives) => {
            let archive = archives
                .iter()
                .find(|release| Some(release.version) == plan.version.as_deref())
                .ok_or("requested release has no reviewed archive")?;
            install_archive(recipe, archive, plan, write)
        }
        Channel::Official(official) => run_official(recipe, official, plan, write),
        Channel::Npm { .. } => Err("npm requires a fixed version plan".into()),
    }
}

fn observed_version(path: &Path, write: &WriteEnvironment) -> Result<String, String> {
    let paths =
        std::env::join_paths(tool_paths(&write.prefix, write)).map_err(|_| "invalid probe PATH")?;
    version::probe_host_version(path, Duration::from_secs(5), &write.prefix, &paths)
        .ok()
        .and_then(|probe| probe.version)
        .filter(|version| stable_version(version).is_some())
        .ok_or("managed native CLI version unavailable".into())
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
    if !entry.canonicalize().is_ok_and(|real| real.starts_with(&write.prefix))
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

fn digest(path: &Path) -> Result<[u8; 32], String> {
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

fn download(archive: &Archive, path: &Path) -> Result<(), String> {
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
                .timeout(Duration::from_secs(120))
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

fn extract_executable(archive: &Archive, path: &Path, executable: &Path) -> Result<(), String> {
    if archive.member.starts_with('-')
        || archive.member.is_empty()
        || Path::new(archive.member).components().any(|part| !matches!(part, Component::Normal(_)))
        || digest(path)? != archive.sha256
    {
        return Err("reviewed archive identity could not be verified".into());
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o700)
        .open(executable)
        .map_err(|_| "native executable staging unavailable")?;
    // Stream one reviewed member to a gateway-owned file. No archive path is extracted.
    let mut child = std::process::Command::new("/usr/bin/tar")
        .env_clear()
        .arg("-xOf")
        .arg(path)
        .arg("--")
        .arg(archive.member)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "reviewed archive reader unavailable")?;
    let mut stdout = child.stdout.take().expect("piped archive member");
    let copied = std::io::copy(&mut (&mut stdout).take(ARCHIVE_LIMIT + 1), &mut file);
    if !copied.is_ok_and(|bytes| bytes <= ARCHIVE_LIMIT) {
        let _ = child.kill();
        let _ = child.wait();
        return Err("reviewed archive member too large or unreadable".into());
    }
    if !child.wait().is_ok_and(|status| status.success())
        || digest(executable)? != archive.executable_sha256
    {
        return Err("reviewed executable digest did not match".into());
    }
    Ok(())
}

fn install_archive(
    recipe: &Recipe,
    archive: &Archive,
    plan: &Plan,
    write: &WriteEnvironment,
) -> Result<(), String> {
    let stage =
        tempfile::tempdir_in(&write.prefix).map_err(|_| "reviewed release staging unavailable")?;
    let data = stage.path().join("artifact");
    let binary = stage.path().join(recipe.executable);
    download(archive, &data)?;
    extract_executable(archive, &data, &binary)?;
    if observed_version(&binary, write)? != archive.version {
        return Err("reviewed executable version did not match".into());
    }
    check_cancellation()?;
    let entry = bin_path(recipe, &write.prefix);
    let backup = stage.path().join("previous-entry");
    if let Some(previous) = &plan.previous {
        if !owns(recipe, &write.prefix, previous) {
            return Err("managed native CLI changed during download".into());
        }
        fs::hard_link(&entry, &backup).map_err(|_| "managed native CLI backup failed")?;
        fs::rename(&binary, &entry).map_err(|_| "reviewed executable activation failed")?;
    } else {
        fs::hard_link(&binary, &entry).map_err(|_| "reviewed executable activation failed")?;
    }
    if observed_version(&entry, write).as_deref() != Ok(archive.version) {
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
    Ok(())
}

#[cfg(test)]
#[path = "local_native_cli_channels_tests.rs"]
mod tests;
