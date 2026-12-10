//! Prepare official releases in a private directory before changing the authorized entry.
use super::*;
use app_discovery::{local_agy as agy_receipt, local_omp as omp_receipt};
use native_cli::existing_native::HERMES_CHECKOUT;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

const HERMES_DIR: &str = ".shiju-hermes";
const HERMES_RELEASE: &str = "release-";
const HERMES_LAUNCHER: &str = ".hermes/bin/hermes";

pub(super) fn source(app: AppId) -> AppInstallationSource {
    if app == AppId::Hermes { AppInstallationSource::Native } else { AppInstallationSource::System }
}

pub(super) fn validate(app: AppId, prefix: &Path) -> Result<(), String> {
    match app {
        // Their existing receipt homes require bin to exist. The shared channel
        // checks that an existing bin is a real directory.
        AppId::Agy if !absent(&prefix.join("bin")) => crate::local_agy::validate(prefix),
        AppId::Omp if !absent(&prefix.join("bin")) => crate::local_omp::validate(prefix),
        AppId::Agy => validate_private(&agy_receipt::private_directory(prefix)?),
        AppId::Omp => validate_private(&omp_receipt::private_directory(prefix)?),
        AppId::Hermes => validate_private(&prefix.join(HERMES_DIR)),
        _ => Err("unsupported existing native CLI".into()),
    }
}

fn validate_private(path: &Path) -> Result<(), String> {
    if absent(path) || agy_receipt::private(path, true) {
        Ok(())
    } else {
        Err("private native CLI directory required".into())
    }
}

pub(super) fn owns(app: AppId, prefix: &Path, entry: &Path) -> bool {
    validate(app, prefix).is_ok()
        && match app {
            AppId::Agy => agy_receipt::owns(entry),
            AppId::Omp => omp_receipt::owns(entry),
            AppId::Hermes => owns_hermes(prefix, entry),
            _ => false,
        }
}

fn hermes_target(generation: &Path) -> Result<PathBuf, String> {
    let checkout = generation.join(HERMES_CHECKOUT);
    let target = checkout.join(HERMES_LAUNCHER);
    for directory in [
        generation.join("data"),
        checkout.clone(),
        checkout.join(".hermes"),
        checkout.join(".hermes/bin"),
    ] {
        if !directory.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            return Err("official Hermes checkout required".into());
        }
    }
    let real = target.canonicalize().map_err(|_| "official Hermes executable missing")?;
    if !real.starts_with(&checkout) {
        return Err("official Hermes executable escaped its checkout".into());
    }
    Ok(real)
}

fn verify_hermes_origin(stage: &Path) -> Result<(), String> {
    let checkout = stage.join(HERMES_CHECKOUT);
    let git = checkout.join(".git");
    if !git.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Err("official Hermes git directory required".into());
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    let mut git = if native_cli::existing_native::running_under_rosetta() {
        // The system Git launcher needs the native Command Line Tools.
        let mut command = std::process::Command::new("/usr/bin/arch");
        command.args(["-arm64", "/usr/bin/git"]);
        command
    } else {
        std::process::Command::new("/usr/bin/git")
    };
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    let mut git = std::process::Command::new("/usr/bin/git");
    let origin = git
        .env_clear()
        .current_dir(&checkout)
        .args(["config", "--local", "--no-includes", "--get", "remote.origin.url"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "could not inspect the Hermes installation source")?;
    if !origin.status.success()
        || origin.stdout != b"https://github.com/NousResearch/hermes-agent.git\n"
    {
        return Err("unexpected Hermes installation source".into());
    }
    Ok(())
}

fn hermes_generation(prefix: &Path, entry: &Path) -> Option<PathBuf> {
    let home = prefix.join(HERMES_DIR);
    if entry != prefix.join("bin/hermes")
        || checked_bin(prefix, false).is_err()
        || !agy_receipt::private(&home, true)
    {
        return None;
    }
    let target = fs::read_link(entry).ok()?;
    let generation = target.ancestors().nth(4)?;
    if generation.parent() != Some(home.as_path())
        || !generation.file_name()?.to_str()?.starts_with(HERMES_RELEASE)
        || !agy_receipt::private(generation, true)
        || target != generation.join(HERMES_CHECKOUT).join(HERMES_LAUNCHER)
    {
        return None;
    }
    let real = hermes_target(generation).ok()?;
    let receipt_path = generation.join("receipt");
    if !agy_receipt::private(&receipt_path, false) {
        return None;
    }
    let receipt = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(receipt_path)
        .ok()?;
    let mut expected = [0; 32];
    let mut receipt = receipt.take(33);
    receipt.read_exact(&mut expected).ok()?;
    if receipt.read(&mut [0]).ok()? != 0 || digest(&real).ok()? != expected {
        return None;
    }
    Some(generation.into())
}

pub(in crate::local) fn owns_hermes(prefix: &Path, entry: &Path) -> bool {
    hermes_generation(prefix, entry).is_some()
}

pub(super) fn run(recipe: &Recipe, plan: &Plan, write: &WriteEnvironment) -> Result<(), String> {
    let prefix = &write.prefix;
    let entry = bin_path(recipe, prefix);
    validate(recipe.app, prefix)?;
    let home = match recipe.app {
        AppId::Agy => crate::local_agy::home(prefix)?,
        AppId::Omp => crate::local_omp::home(prefix)?,
        AppId::Hermes => {
            let home = prefix.join(HERMES_DIR);
            if absent(&home) {
                fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&home)
                    .map_err(|_| "private Hermes directory unavailable")?;
            }
            home
        }
        _ => return Err("unsupported existing native CLI".into()),
    };
    let stage = tempfile::Builder::new()
        .prefix(HERMES_RELEASE)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(home)
        .map_err(|_| "private native CLI staging directory unavailable")?;
    fs::create_dir(stage.path().join("bin")).map_err(|_| "native CLI staging bin unavailable")?;
    let spec =
        native_cli::existing_native::install(recipe.app, stage.path(), plan.version.as_deref())?;
    let mut command =
        process::command(spec.program.to_str().ok_or("invalid installer")?, &spec.args, &[], None)?;
    let _config = process::WriteProcessEnvironment::new(
        stage.path().into(),
        stage.path().into(),
        write.npm.parent().ok_or("npm parent missing")?.into(),
    )
    .apply(&mut command)?;
    command.env("TMPDIR", stage.path()).envs(spec.env);
    process::run_command(command)?;

    let candidate = if recipe.app == AppId::Hermes {
        hermes_target(stage.path())?;
        verify_hermes_origin(stage.path())?;
        stage.path().join(HERMES_CHECKOUT).join(HERMES_LAUNCHER)
    } else {
        let path = stage.path().join("bin").join(recipe.executable);
        if path.canonicalize().ok().as_ref() != Some(&path)
            || !app_discovery::native::is_native_executable(&path)
        {
            return Err("official installer did not produce a native executable".into());
        }
        path
    };
    let observed = observed_version(&candidate, write)
        .map_err(|error| format!("staged native CLI probe failed: {error}"))?;
    let version = stable_version(&observed).ok_or("invalid official native CLI version")?;
    if plan.version.as_ref().is_some_and(|expected| expected != &observed) {
        return Err("official installer produced an unexpected version".into());
    }
    check_cancellation()?;
    if let Some(previous) = &plan.previous {
        let previous = previous
            .version
            .as_deref()
            .and_then(stable_version)
            .ok_or("previous native CLI version unavailable")?;
        if version < previous {
            return Err("official installer would downgrade the managed native CLI".into());
        }
        if version == previous {
            return Ok(());
        }
    }
    checked_bin(prefix, false)?;
    if plan.previous.is_some() {
        if !owns(recipe.app, prefix, &entry) {
            return Err("managed native CLI changed during installation".into());
        }
    } else if !absent(&entry) {
        return Err("managed native CLI entry is already occupied".into());
    }

    let backup = stage.path().join("previous");
    let previous_hermes = if recipe.app == AppId::Hermes {
        let real = hermes_target(stage.path())?;
        let mut receipt = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(stage.path().join("receipt"))
            .map_err(|_| "Hermes receipt unavailable")?;
        receipt.write_all(&digest(&real)?).map_err(|_| "Hermes receipt write failed")?;
        receipt.sync_all().map_err(|_| "Hermes receipt sync failed")?;
        let previous = hermes_generation(prefix, &entry);
        if let Some(previous) = &previous {
            let link = stage.path().join("activation");
            symlink(previous.join(HERMES_CHECKOUT).join(HERMES_LAUNCHER), &backup)
                .and_then(|()| symlink(&candidate, &link))
                .and_then(|()| fs::rename(link, &entry))
        } else {
            symlink(&candidate, &entry)
        }
        .map_err(|_| "Hermes entry activation failed")?;
        previous
    } else {
        if plan.previous.is_some() {
            fs::hard_link(&entry, &backup).and_then(|()| fs::rename(&candidate, &entry))
        } else {
            fs::hard_link(&candidate, &entry)
        }
        .map_err(|_| "native CLI entry activation failed")?;
        None
    };

    let verified = observed_version(&entry, write)
        .map_err(|error| format!("activated native CLI probe failed: {error}"))
        .and_then(|active| {
            if active != observed {
                return Err("activated CLI version differs from the staged version".into());
            }
            match recipe.app {
                AppId::Agy => crate::local_agy::record(prefix),
                AppId::Omp => crate::local_omp::record(prefix),
                AppId::Hermes if owns_hermes(prefix, &entry) => Ok(()),
                _ => Err("native CLI receipt did not match the active installation".into()),
            }
        });
    if let Err(error) = verified {
        let restored = if plan.previous.is_some() {
            fs::rename(&backup, &entry)
        } else {
            fs::remove_file(&entry)
        };
        if restored.is_err() {
            let _preserved = stage.keep();
            return Err("native CLI rollback failed; staging directory retained".into());
        }
        return Err(error);
    }
    if recipe.app == AppId::Hermes {
        let _active = stage.keep();
        if let Some(previous) = previous_hermes {
            let _ = fs::remove_dir_all(previous);
        }
    }
    Ok(())
}
