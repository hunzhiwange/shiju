//! Fixed native login process and private state; no session/model credentials enter this path.
use super::{AuthErrorCode, Owner, Phase, Snapshot};
use acp_host_io::windows_job::WindowsJob;
use config_runtime_paths::windows_private_dir::{
    DirectoryGuard, create_or_verify, verify_credential_file,
};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    sync::oneshot,
};
use vw_api_app_auth::AuthRegion;

const LOGIN_TIMEOUT: Duration = Duration::from_secs(600);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);
const OUTPUT_LIMIT: usize = 16 * 1024;

// Keep both file contents and directory identities fixed through process cleanup.
struct Image {
    file: File,
    _directory: DirectoryGuard,
}

pub(super) struct Prepared {
    command: Command,
    _images: Vec<Image>,
    _home: DirectoryGuard,
    _lock: File,
}

fn unavailable<T>(_: T) -> AuthErrorCode {
    AuthErrorCode::ExecutionHostUnavailable
}

fn lock_image(path: &Path) -> Result<Image, AuthErrorCode> {
    if !path.is_absolute() {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    let directory = DirectoryGuard::open(path.parent().ok_or(AuthErrorCode::InvalidInput)?)
        .map_err(unavailable)?;
    // FILE_SHARE_READ only: no concurrent writer, rename, replacement or deletion.
    let file = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(0x0020_0000)
        .open(path)
        .map_err(unavailable)?;
    let metadata = file.metadata().map_err(unavailable)?;
    if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    Ok(Image { file, _directory: directory })
}

fn verify_bash(file: &mut File, digest: &str, arch: &str) -> Result<(), AuthErrorCode> {
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    let expected = match arch {
        "x86_64" => 0x8664u16,
        "aarch64" => 0xaa64u16,
        _ => return Err(AuthErrorCode::Unsupported),
    };
    let mut dos = [0; 64];
    file.read_exact(&mut dos).map_err(unavailable)?;
    if &dos[..2] != b"MZ" {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    let offset = u32::from_le_bytes(dos[60..64].try_into().map_err(unavailable)?);
    if offset < 64 {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    file.seek(SeekFrom::Start(offset.into())).map_err(unavailable)?;
    let mut pe = [0; 26];
    file.read_exact(&mut pe).map_err(unavailable)?;
    let flags = u16::from_le_bytes([pe[22], pe[23]]);
    if &pe[..4] != b"PE\0\0"
        || u16::from_le_bytes([pe[4], pe[5]]) != expected
        || flags & 0x2002 != 2
        || pe[24..26] != [0x0b, 0x02]
    {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    file.rewind().map_err(unavailable)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(unavailable)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    if !hex::encode(hash.finalize()).eq_ignore_ascii_case(digest) {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    Ok(())
}

fn region_name(region: AuthRegion) -> &'static str {
    match region {
        AuthRegion::MainlandCn => "mainland-cn",
        AuthRegion::Global => "global",
    }
}

fn login_lock(home: &Path) -> Result<File, AuthErrorCode> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(0x0020_0000)
        .open(home.join(".login-lock"))
        .map_err(|error| {
            if error.raw_os_error() == Some(32) {
                AuthErrorCode::Conflict
            } else {
                unavailable(error)
            }
        })?;
    verify_credential_file(&file).map_err(unavailable)?;
    Ok(file)
}

fn state_id(owner: &Owner, region: AuthRegion) -> Result<String, AuthErrorCode> {
    let identity = serde_json::to_vec(&serde_json::json!({
        "tenant": owner.tenant, "principal": owner.principal,
        "host": owner.host, "region": region_name(region),
    }))
    .map_err(unavailable)?;
    Ok(hex::encode(Sha256::digest(identity)))
}

fn command(
    executable: &Path,
    bash: &Path,
    home: &Path,
    system: &Path,
    region: AuthRegion,
) -> Result<Command, AuthErrorCode> {
    if ![executable, bash, home, system].into_iter().all(Path::is_absolute) {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    let mut env = BTreeMap::new();
    env.insert("SystemRoot", system.to_path_buf());
    env.insert("WINDIR", system.to_path_buf());
    env.insert("COMSPEC", system.join("System32/cmd.exe"));
    env.insert("PATH", system.join("System32"));
    env.insert("HOME", home.to_path_buf());
    env.insert("USERPROFILE", home.to_path_buf());
    env.insert("APPDATA", home.join("roaming"));
    env.insert("LOCALAPPDATA", home.join("local"));
    env.insert("TMP", home.join("tmp"));
    env.insert("TEMP", home.join("tmp"));
    env.insert("TMPDIR", home.join("tmp"));
    env.insert("KIMI_CODE_HOME", home.join("kimi"));
    env.insert("KIMI_SHELL_PATH", bash.to_path_buf());
    let mut command = Command::new(executable);
    command
        .env_clear()
        .envs(env)
        .env("KIMI_CODE_NO_AUTO_UPDATE", "1")
        .env("KIMI_DISABLE_TELEMETRY", "1")
        .args(["acp", "--login", "--region", region_name(region)])
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(command)
}

pub(super) fn prepare(
    owner: &Owner,
    root: &Path,
    region: AuthRegion,
) -> Result<Prepared, AuthErrorCode> {
    let (executable, args) = acp_agent_registry::reviewed_agent_command("kimi")
        .map_err(unavailable)?
        .ok_or(AuthErrorCode::ExecutionHostUnavailable)?;
    if args != ["acp"] {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    let executable = PathBuf::from(executable);
    let exe_image = lock_image(&executable)?;
    // Recheck the whole installed contract while the image and its parents are locked.
    acp_agent_registry::verify_windows_acp_installation(
        "kimi",
        executable.to_str().ok_or(AuthErrorCode::ExecutionHostUnavailable)?,
        &args,
    )
    .map_err(unavailable)?;

    // These are execution-host settings, never accepted in an HTTP request or an
    // agent's terminal-auth advertisement. The operator pins an independently
    // reviewed Git for Windows bash.exe; a bare PATH hit is insufficient.
    let bash = std::env::var_os("KIMI_SHELL_PATH")
        .map(PathBuf::from)
        .ok_or(AuthErrorCode::ExecutionHostUnavailable)?;
    if !bash.file_name().is_some_and(|name| name.eq_ignore_ascii_case("bash.exe")) {
        return Err(AuthErrorCode::ExecutionHostUnavailable);
    }
    let digest = std::env::var("SHIJU_KIMI_GIT_BASH_SHA256").map_err(unavailable)?;
    let mut bash_image = lock_image(&bash)?;
    verify_bash(&mut bash_image.file, &digest, std::env::consts::ARCH)?;
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or(AuthErrorCode::ExecutionHostUnavailable)?;
    let _root = DirectoryGuard::open(root).map_err(unavailable)?;
    let namespace = root.join("kimi-acp-login");
    create_or_verify(&namespace).map_err(unavailable)?;
    let _namespace = DirectoryGuard::open_private(&namespace, false).map_err(unavailable)?;
    let home = namespace.join(state_id(owner, region)?);
    create_or_verify(&home).map_err(unavailable)?;
    let home_guard = DirectoryGuard::open_private(&home, false).map_err(unavailable)?;
    let lock = login_lock(&home)?;
    for name in ["kimi", "roaming", "local", "tmp"] {
        create_or_verify(&home.join(name)).map_err(unavailable)?;
    }
    Ok(Prepared {
        command: command(&executable, &bash, &home, &system, region)?,
        _images: vec![exe_image, bash_image],
        _home: home_guard,
        _lock: lock,
    })
}

fn append(state: &mut Snapshot, bytes: &[u8]) {
    if state.hide_output {
        return;
    }
    let text = String::from_utf8_lossy(bytes);
    state.output.push_str(&text);
    if state.output.len() > OUTPUT_LIMIT {
        let mut start = state.output.len() - OUTPUT_LIMIT;
        while !state.output.is_char_boundary(start) {
            start += 1;
        }
        state.output.drain(..start);
        state.truncated = true;
    }
}

async fn capture(mut output: impl AsyncRead + Unpin, state: Arc<Mutex<Snapshot>>) {
    let mut buffer = [0; 2048];
    let mut pending = Vec::new();
    loop {
        match output.read(&mut buffer).await {
            Ok(0) | Err(_) => {
                append(&mut state.lock(), &pending);
                break;
            }
            Ok(count) => pending.extend_from_slice(&buffer[..count]),
        }
        loop {
            match std::str::from_utf8(&pending) {
                Ok(_) => {
                    append(&mut state.lock(), &pending);
                    pending.clear();
                    break;
                }
                Err(error) => {
                    let prefix = error.valid_up_to();
                    let consumed = prefix + error.error_len().unwrap_or(0);
                    append(&mut state.lock(), &pending[..consumed]);
                    pending.drain(..consumed);
                    if error.error_len().is_none() {
                        break;
                    }
                }
            }
        }
    }
}

pub(super) fn spawn(
    prepared: Prepared,
    state: Arc<Mutex<Snapshot>>,
    cancelled: oneshot::Receiver<()>,
) -> Result<(), AuthErrorCode> {
    spawn_with_timeout(prepared, state, cancelled, LOGIN_TIMEOUT)
}

fn spawn_with_timeout(
    mut prepared: Prepared,
    state: Arc<Mutex<Snapshot>>,
    mut cancelled: oneshot::Receiver<()>,
    timeout: Duration,
) -> Result<(), AuthErrorCode> {
    let job = WindowsJob::new().map_err(unavailable)?;
    let mut child = job.spawn(&mut prepared.command).map_err(unavailable)?;
    let stdout = child.stdout.take().ok_or(AuthErrorCode::ExecutionHostUnavailable)?;
    let stderr = child.stderr.take().ok_or(AuthErrorCode::ExecutionHostUnavailable)?;
    tokio::spawn(async move {
        // Owners outlive both child and descendant cleanup, including cancellation.
        let _prepared = prepared;
        let stdout = tokio::spawn(capture(stdout, state.clone()));
        let stderr = tokio::spawn(capture(stderr, state.clone()));
        let (mut phase, exit_code) = tokio::select! {
            status = child.wait() => match status {
                Ok(status) => (if status.success() { Phase::Completed } else { Phase::Failed }, status.code()),
                Err(_) => (Phase::Failed, None),
            },
            _ = &mut cancelled => (Phase::Cancelled, None),
            _ = tokio::time::sleep(timeout) => (Phase::TimedOut, None),
        };
        state.lock().clear_challenge();
        let tree_clean = job.shutdown(CLEANUP_TIMEOUT).await.is_ok();
        let child_clean = tokio::time::timeout(CLEANUP_TIMEOUT, child.wait())
            .await
            .is_ok_and(|result| result.is_ok());
        if !tree_clean || !child_clean {
            phase = Phase::CleanupFailed;
        }
        // Bound pipe draining even if an external process inherited a pipe.
        for mut task in [stdout, stderr] {
            if tokio::time::timeout(CLEANUP_TIMEOUT, &mut task).await.is_err() {
                task.abort();
                let _ = task.await;
            }
        }
        drop(_prepared);
        let mut state = state.lock();
        state.phase = phase;
        state.exit_code = exit_code;
        state.finished = Some(Instant::now());
    });
    Ok(())
}

#[cfg(test)]
mod tests;
