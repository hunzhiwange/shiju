//! Local execution-host version probes, never client command execution.
use std::{
    ffi::OsStr,
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use vw_api_app_identity::{
    AppInstallationProbeFailure as Failure, AppInstallationRuntimeStatus as Status,
};

const OUTPUT_LIMIT: usize = 16 * 1024;

#[derive(Debug)]
pub struct VersionProbe {
    pub installed: bool,
    pub version: Option<String>,
    pub runtime_status: Status,
}

impl VersionProbe {
    fn failed(installed: bool, reason: Failure) -> Self {
        Self { installed, version: None, runtime_status: Status::ProbeFailed { reason } }
    }
}

struct ProbeChild(Child);
impl Drop for ProbeChild {
    fn drop(&mut self) {
        // SAFETY: this child owns the fresh process group created below.
        unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
        let _ = self.0.wait();
    }
}

/// Runs fixed `--version` on an authorized host's discovered absolute path.
/// This is a blocking POSIX host operation; call outside an async runtime worker.
/// Stderr is discarded, since diagnostic payloads can contain secrets.
/// Windows and WSL execution must use their own authorized host adapters.
pub fn probe_local_version(path: &Path, timeout: Duration) -> io::Result<VersionProbe> {
    probe_version(path, timeout, |_| {})
}

/// Use only the authenticated host's explicit probe environment.
pub fn probe_host_version(
    path: &Path,
    timeout: Duration,
    home: &Path,
    search_path: &OsStr,
) -> io::Result<VersionProbe> {
    probe_version(path, timeout, |command| {
        command.env_clear().env("HOME", home).env("PATH", search_path).current_dir(home);
    })
}

pub(super) fn probe_junie_version(
    path: &Path,
    timeout: Duration,
    home: &Path,
    search_path: &OsStr,
) -> io::Result<VersionProbe> {
    use std::os::unix::fs::OpenOptionsExt;

    let mut header = [0; 256];
    let read = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .and_then(|mut file| file.read(&mut header));
    let shim = b"# JUNIE_MANAGED_SHIM";
    let managed_shim =
        read.is_ok_and(|len| header[..len].windows(shim.len()).any(|part| part == shim));
    let executable = if managed_shim {
        // The vendor shim applies pending updates even for --version.
        let current = home.canonicalize().ok().and_then(|home| {
            let data = home.join(".local/share/junie");
            let versions = data.join("versions").canonicalize().ok()?;
            let current = data.join("current").canonicalize().ok()?;
            (versions.starts_with(&home) && current.parent() == Some(versions.as_path()))
                .then_some(current)
        });
        let Some(active) = current.and_then(|current| {
            ["Applications/junie.app/Contents/MacOS/junie", "junie/bin/junie", "junie"]
                .iter()
                .find_map(|member| {
                    current
                        .join(member)
                        .canonicalize()
                        .ok()
                        .filter(|exe| exe.starts_with(&current) && exe.is_file())
                })
        }) else {
            return Ok(VersionProbe::failed(true, Failure::DamagedInstallation));
        };
        active
    } else {
        path.to_owned()
    };
    let scratch = tempfile::tempdir()?;
    probe_version(&executable, timeout, |command| {
        command
            .env_clear()
            .env("HOME", home)
            .env("PATH", search_path)
            .env("JUNIE_HOME", scratch.path())
            .env("JUNIE_DATA", scratch.path())
            .env("JUNIE_SKIP_UPDATE_CHECK", "true")
            .current_dir(home);
    })
}

/// Probe the executable supplied by the authenticated Employee ACP host resolver.
/// Help is handled before config loading and does not need employee credentials.
pub fn probe_employee_host_version(
    path: &Path,
    timeout: Duration,
    home: &Path,
) -> io::Result<VersionProbe> {
    let configure = |command: &mut Command| {
        command.env_clear().env("HOME", home).env("PATH", "/usr/bin:/bin").current_dir(home);
    };
    let mut version = probe_output(
        path,
        timeout,
        &["--version"],
        |output| parse_version(output.trim().strip_prefix("shiju ")?),
        configure,
    )?;
    // Earlier releases printed the CLI schema crate version in the banner.
    // Their status command reports the product version but normally loads config.
    if version.version.as_deref() == Some("0.7.10") {
        let scratch = tempfile::tempdir()?;
        version = probe_output(
            path,
            timeout,
            &["status"],
            |output| output.lines().find_map(|line| parse_version(line.strip_prefix("Version:")?)),
            |command| {
                command
                    .env_clear()
                    .env("HOME", scratch.path())
                    .env("VIBEWINDOW_CONFIG_DIR", scratch.path())
                    .env("PATH", "/usr/bin:/bin")
                    .current_dir(scratch.path());
            },
        )?;
    }
    if let Some(version_number) = version.version.as_ref() {
        version.runtime_status = probe_output(
            path,
            timeout,
            &["employee-acp", "--help"],
            |output| {
                output
                    .lines()
                    .any(|line| line.starts_with("Usage: shiju employee-acp "))
                    .then(|| version_number.clone())
            },
            configure,
        )?
        .runtime_status;
    }
    Ok(version)
}

pub fn employee_host_has_official_updater(path: &Path, timeout: Duration, home: &Path) -> bool {
    probe_output(
        path,
        timeout,
        &["update", "--help"],
        |output| {
            output.lines().any(|line| line.trim_start().starts_with("--apply")).then(String::new)
        },
        |command| {
            command.env_clear().env("HOME", home).env("PATH", "/usr/bin:/bin").current_dir(home);
        },
    )
    .is_ok_and(|probe| probe.runtime_status == Status::Runnable)
}

fn probe_version(
    path: &Path,
    timeout: Duration,
    configure: impl FnOnce(&mut Command),
) -> io::Result<VersionProbe> {
    probe_output(path, timeout, &["--version"], parse_version, configure)
}

fn probe_output(
    path: &Path,
    timeout: Duration,
    args: &[&str],
    parse_output: impl FnOnce(&str) -> Option<String>,
    configure: impl FnOnce(&mut Command),
) -> io::Result<VersionProbe> {
    probe_with_input(path, timeout, args, None, parse_output, configure)
}

/// Send exactly one ACP v1 initialization request. Never open a session or
/// expose the user's environment, configuration directory or working tree.
pub fn probe_acp_initialize(
    path: &Path,
    search_path: &OsStr,
    parse_output: impl FnOnce(&str) -> Option<String>,
) -> io::Result<VersionProbe> {
    let scratch = tempfile::tempdir()?;
    let request = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{}}}
"#;
    probe_with_input(path, Duration::from_secs(5), &[], Some(request), parse_output, |command| {
        command
            .env_clear()
            .env("HOME", scratch.path())
            .env("PATH", search_path)
            .current_dir(scratch.path());
    })
}

fn probe_with_input(
    path: &Path,
    timeout: Duration,
    args: &[&str],
    input: Option<&[u8]>,
    parse_output: impl FnOnce(&str) -> Option<String>,
    configure: impl FnOnce(&mut Command),
) -> io::Result<VersionProbe> {
    if !path.is_absolute() || timeout.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "absolute host path and nonzero timeout required",
        ));
    }
    let started = Instant::now();
    let installed = match path.symlink_metadata() {
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(VersionProbe::failed(false, Failure::Missing));
        }
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            return Ok(VersionProbe::failed(true, Failure::PermissionDenied));
        }
        Err(error) => return Err(error),
    };
    let mut command = Command::new(path);
    configure(&mut command);
    let child = command
        .args(args)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    let mut child = match child {
        Ok(child) => ProbeChild(child),
        Err(error) => {
            let reason = match error.kind() {
                io::ErrorKind::PermissionDenied => Failure::PermissionDenied,
                io::ErrorKind::NotFound => Failure::DamagedInstallation,
                _ if error.raw_os_error() == Some(libc::ENOEXEC) => Failure::DamagedInstallation,
                _ => Failure::SpawnFailed,
            };
            return Ok(VersionProbe::failed(installed, reason));
        }
    };
    if let Some(input) = input {
        // The fixed request fits in one empty POSIX pipe. Corust can cancel
        // its response writer on EOF, so keep stdin open until the reply.
        if child.0.stdin.as_mut().expect("piped stdin").write_all(input).is_err() {
            return Ok(VersionProbe::failed(installed, Failure::InvalidVersionOutput));
        }
    }
    let mut stdout = child.0.stdout.take().expect("piped stdout");
    // SAFETY: stdout owns this live descriptor; only O_NONBLOCK is added.
    let flags = unsafe { libc::fcntl(stdout.as_raw_fd(), libc::F_GETFL) };
    if flags < 0
        || unsafe { libc::fcntl(stdout.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut bytes = Vec::new();
    let mut exited = None;
    loop {
        if started.elapsed() >= timeout {
            return Ok(VersionProbe::failed(installed, Failure::TimedOut));
        }
        let mut buffer = [0; 4096];
        let eof = match stdout.read(&mut buffer) {
            Ok(0) => true,
            Ok(count) => {
                bytes.extend_from_slice(&buffer[..count]);
                if bytes.len() > OUTPUT_LIMIT {
                    return Ok(VersionProbe::failed(installed, Failure::OutputTooLarge));
                }
                if input.is_some() && buffer[..count].contains(&b'\n') {
                    drop(child.0.stdin.take());
                }
                false
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if exited.is_none() {
            exited = child.0.try_wait()?;
        }
        if let Some(status) = exited {
            if !status.success() {
                return Ok(match status.code() {
                    Some(exit_code) => VersionProbe {
                        installed,
                        version: None,
                        runtime_status: Status::ExitedWithError { exit_code },
                    },
                    None => VersionProbe::failed(installed, Failure::DamagedInstallation),
                });
            }
            if eof {
                let version = std::str::from_utf8(&bytes).ok().and_then(parse_output);
                return Ok(match version {
                    Some(version) => VersionProbe {
                        installed,
                        version: Some(version),
                        runtime_status: Status::Runnable,
                    },
                    None => VersionProbe::failed(installed, Failure::InvalidVersionOutput),
                });
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn parse_version(output: &str) -> Option<String> {
    output.split_whitespace().find_map(|word| {
        let word = word.trim_matches(|c: char| matches!(c, '(' | ')' | ','));
        let word = word.strip_prefix("omp/").unwrap_or(word);
        // Some CLI banners end the sentence with a period after the version.
        let word = word.strip_suffix('.').unwrap_or(word);
        let version = word.strip_prefix('v').unwrap_or(word);
        let core = version.split(['-', '+']).next()?;
        let parts: Vec<_> = core.split('.').collect();
        (parts.len() >= 2
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            && version.bytes().all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b)))
        .then(|| version.to_owned())
    })
}
